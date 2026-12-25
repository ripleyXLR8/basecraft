//! Summary fields: Total, Average, Count, Minimum, Maximum, Standard
//! Deviation, Fraction of Total and List, over a found set or over the
//! groups a sorted found set forms on a break field. Computed by the
//! clean-room `fmfind::summary` (FND-06); this module maps the database's
//! summary fields and found sets to it.

use std::cell::{OnceCell, RefCell};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use calc::Value;
use calc::num;
use fmfind::sort::{Order as FindOrder, SortKey};
use fmfind::summary::{self as fs, Operation, Summary};
use fmfind::{FieldType, Language, RecordId};
use fmp12::schema::{DataType, SummaryOp};

use crate::Database;
use crate::find::{Tbl, ids};

/// The table as `fmfind` summarises it: a date, time or timestamp field
/// summarised (out of FND-06's scope, 🔸 §5) reads as its serial number,
/// so Total, Average, Minimum and Maximum work on days or seconds.
struct Src<'a> {
    tbl: Tbl<'a>,
    /// The summarised field and its type, when it is a date or time.
    serial: Option<(u32, DataType)>,
}

impl fmfind::Table for Src<'_> {
    fn records(&self) -> Vec<RecordId> {
        self.tbl.records()
    }
    fn field(&self, name: &str) -> Option<(FieldType, Language)> {
        match self.serial {
            Some((f, _)) if name == f.to_string() => Some((FieldType::Number, Language::English)),
            _ => self.tbl.field(name),
        }
    }
    fn value(&self, record: RecordId, field: &str) -> String {
        match self.serial {
            Some((f, _))
                if field == f.to_string()
                    && self.tbl.db.hides(self.tbl.table, record as usize, f) =>
            {
                String::new()
            }
            Some((f, _)) if field == f.to_string() => self
                .tbl
                .db
                .value(self.tbl.table, record as usize, f)
                .to_num()
                .map(|n| num::format(&n))
                .unwrap_or_default(),
            _ => self.tbl.value(record, field),
        }
    }
    fn locale(&self) -> &'static fmlocale::LocaleElements {
        self.tbl.locale()
    }
    fn global(&self, name: &str) -> bool {
        self.tbl.global(name)
    }
}

impl Src<'_> {
    /// An `fmfind` result as a calculation value (the first one: the
    /// adapter summarises repetitions together). The minimum or maximum
    /// of a date or time is one again.
    fn value(&self, s: &Summary, v: Vec<fs::Value>) -> Value {
        let pick = matches!(s.operation, Operation::Minimum | Operation::Maximum);
        match (v.into_iter().next(), self.serial) {
            (Some(fs::Value::Number(n)), Some((_, ty))) if pick => match ty {
                DataType::Date => n.to_i64().map_or_else(Value::empty, Value::Date),
                DataType::Time => Value::Time(n),
                _ => Value::Timestamp(n),
            },
            (Some(fs::Value::Number(n)), _) => Value::Number(n),
            (Some(fs::Value::Text(t)), _) => Value::text(t),
            (Some(fs::Value::Error), _) => Value::text("?"),
            _ => Value::empty(),
        }
    }
}

/// Summary field `field` of `table` as `fmfind` defines it (FND-06 §2.1),
/// fields named by their id in decimal, and the table to summarise it
/// in. `None`: not a summary field.
fn def(db: &Database, table: u32, field: u32) -> Option<(Summary, Src<'_>)> {
    let t = db.table(table)?;
    let f = t.field(field)?;
    let s = f.def.summary().filter(|s| s.field != field)?;
    let options = f.def.summary_raw.get(1).copied().unwrap_or(0);
    let ty = t.field(s.field).map(|f| f.data_type);
    let serial = ty
        .filter(|ty| matches!(ty, DataType::Date | DataType::Time | DataType::Timestamp))
        .map(|ty| (s.field, ty));
    let src = Src {
        tbl: Tbl { db, table },
        serial,
    };
    Some((
        Summary {
            operation: match s.op {
                SummaryOp::Total => Operation::Total,
                SummaryOp::Average => Operation::Average,
                SummaryOp::Count => Operation::Count,
                SummaryOp::Minimum => Operation::Minimum,
                SummaryOp::Maximum => Operation::Maximum,
                SummaryOp::StandardDeviation => Operation::StdDev,
                SummaryOp::FractionOfTotal => Operation::Fraction,
                SummaryOp::List => Operation::List,
            },
            field: s.field.to_string(),
            running: f.def.summary_running(),
            restart: f.def.summary_restart(),
            variant: options & 0x01 != 0,
            // ponytail: the adapter has one value per field, so repetitions
            // are not summarised (FND-06 §2.3 `rp`); give `Tbl`
            // Table::repetitions when repeating summaries are needed.
            individual: false,
            second: f.def.summary_second().map(|b| b.to_string()),
        },
        src,
    ))
}

/// A running Total or Count (FND-06 §2.4).
fn running(s: &Summary) -> bool {
    s.running && matches!(s.operation, Operation::Total | Operation::Count)
}

/// Sort keys of the field ids `sort`, as `fmfind` groups by them (the
/// order does not change the groups).
fn keys(sort: &[u32]) -> Vec<SortKey> {
    sort.iter()
        .map(|f| SortKey::new(&f.to_string(), FindOrder::Ascending))
        .collect()
}

/// Value of summary field `field` of `table` over the records `group`.
/// `found` is the whole found set, which Fraction of Total divides by.
/// Not a summary field: empty.
pub fn summarize(db: &Database, table: u32, field: u32, group: &[usize], found: &[usize]) -> Value {
    summarize_sorted(db, table, field, group, found, &[])
}

/// Like [`summarize`], for a found set sorted by the fields `sort` (in
/// order): a running summary restarts, and a fraction of total is
/// subtotaled, only when the found set is sorted by its second field. A
/// running summary over a group shows its value at the group's last
/// record, as in a sub-summary part.
pub fn summarize_sorted(
    db: &Database,
    table: u32,
    field: u32,
    group: &[usize],
    found: &[usize],
    sort: &[u32],
) -> Value {
    let Some((s, t)) = def(db, table, field) else {
        return Value::empty();
    };
    if running(&s)
        && let Some(pos) = group.last().and_then(|l| found.iter().position(|r| r == l))
    {
        let mut per = fs::per_record(&t, &s, &ids(found), &keys(sort));
        return t.value(&s, per.swap_remove(pos));
    }
    if s.operation == Operation::Fraction && group.len() < found.len() {
        return t.value(&s, fraction(&t, &s, group, found, sort));
    }
    t.value(&s, fs::over(&t, &s, &ids(group)))
}

/// Fraction of Total over `group`, a part of `found` that `fmfind`
/// divides itself: a sort group of `found` (by one of the fields `sort`)
/// or a single record. Empty for any other part.
// ponytail: other parts (not a sort group) have no fmfind entry point and
// read as empty; nothing passes one today.
fn fraction(
    t: &Src,
    s: &Summary,
    group: &[usize],
    found: &[usize],
    sort: &[u32],
) -> Vec<fs::Value> {
    let Some(start) = group
        .first()
        .and_then(|g| found.iter().position(|r| r == g))
        .filter(|&p| found.get(p..p + group.len()) == Some(group))
    else {
        return Vec::new();
    };
    let (records, keys) = (ids(found), keys(sort));
    let part = start..start + group.len();
    sort.iter()
        .filter_map(|by| fs::sub_summaries(t, s, &records, &keys, &by.to_string()))
        .flatten()
        .find(|(g, _)| *g == part)
        .map(|(_, v)| v)
        .or_else(|| {
            (group.len() == 1).then(|| fs::per_record(t, s, &records, &keys).swap_remove(start))
        })
        .unwrap_or_default()
}

/// What summary field `field` shows on the body of record `record` of a
/// found set sorted by `sort`: the running value up to the record, the
/// record's fraction of the total, or the summary of the found set.
pub fn summary_at(
    db: &Database,
    table: u32,
    field: u32,
    record: usize,
    found: &[usize],
    sort: &[u32],
) -> Value {
    let Some((s, t)) = def(db, table, field) else {
        return Value::empty();
    };
    let own = running(&s) || s.operation == Operation::Fraction;
    match found.iter().position(|r| *r == record) {
        Some(pos) if own => t.value(
            &s,
            fs::per_record(&t, &s, &ids(found), &keys(sort)).swap_remove(pos),
        ),
        _ => t.value(&s, fs::over(&t, &s, &ids(found))),
    }
}

/// The value of each sort group, by its range in the found set.
type GroupValues = HashMap<Range<usize>, Value>;

/// Summary values of one found set in one sort, each summary field worked
/// out once: what shows them record after record (an export, a print, a
/// list on screen) asks here instead of [`summary_at`] and
/// [`summarize_sorted`], which go through the whole found set each time.
/// The caller starts a new one when the data, the found set or its sort
/// changes.
#[derive(Default)]
pub struct Summaries {
    /// Position of each record in the found set.
    at: OnceCell<HashMap<usize, usize>>,
    /// Per field: the value on each record, or one for all of them.
    each: RefCell<HashMap<u32, Rc<Vec<Value>>>>,
    /// Per fraction field: the value of each sort group, by its range.
    parts: RefCell<HashMap<u32, Rc<GroupValues>>>,
}

impl Summaries {
    fn position(&self, record: usize, found: &[usize]) -> Option<usize> {
        let at = self.at.get_or_init(|| {
            let mut at = HashMap::with_capacity(found.len());
            for (i, r) in found.iter().enumerate() {
                at.entry(*r).or_insert(i);
            }
            at
        });
        at.get(&record).copied()
    }

    /// [`summary_at`].
    pub fn at(
        &self,
        db: &Database,
        (table, field): (u32, u32),
        record: usize,
        found: &[usize],
        sort: &[u32],
    ) -> Value {
        let known = self.each.borrow().get(&field).cloned();
        let each = known.unwrap_or_else(|| {
            let v = Rc::new(match def(db, table, field) {
                None => Vec::new(),
                Some((s, t)) if running(&s) || s.operation == Operation::Fraction => {
                    fs::per_record(&t, &s, &ids(found), &keys(sort))
                        .into_iter()
                        .map(|v| t.value(&s, v))
                        .collect()
                }
                Some((s, t)) => vec![t.value(&s, fs::over(&t, &s, &ids(found)))],
            });
            self.each.borrow_mut().insert(field, v.clone());
            v
        });
        if let [one] = each.as_slice() {
            return one.clone();
        }
        match self.position(record, found) {
            Some(i) => each.get(i).cloned().unwrap_or_else(Value::empty),
            None => summary_at(db, table, field, record, found, sort),
        }
    }

    /// [`summarize_sorted`].
    pub fn over(
        &self,
        db: &Database,
        (table, field): (u32, u32),
        group: &[usize],
        found: &[usize],
        sort: &[u32],
    ) -> Value {
        let Some((s, t)) = def(db, table, field) else {
            return Value::empty();
        };
        if running(&s)
            && let Some(last) = group.last()
            && self.position(*last, found).is_some()
        {
            return self.at(db, (table, field), *last, found, sort);
        }
        if s.operation == Operation::Fraction
            && group.len() < found.len()
            && let Some(start) = group.first().and_then(|g| self.position(*g, found))
        {
            let known = self.parts.borrow().get(&field).cloned();
            let parts = known.unwrap_or_else(|| {
                let (records, keys) = (ids(found), keys(sort));
                let mut parts = HashMap::new();
                for (g, v) in sort
                    .iter()
                    .filter_map(|by| fs::sub_summaries(&t, &s, &records, &keys, &by.to_string()))
                    .flatten()
                {
                    parts.entry(g).or_insert_with(|| t.value(&s, v));
                }
                let parts = Rc::new(parts);
                self.parts.borrow_mut().insert(field, parts.clone());
                parts
            });
            let part = start..start + group.len();
            if found.get(part.clone()) == Some(group)
                && let Some(v) = parts.get(&part)
            {
                return v.clone();
            }
        }
        summarize_sorted(db, table, field, group, found, sort)
    }
}

/// Runs of consecutive records of a sorted found set with the same values
/// of `fields` (a break field and the sort fields before it), as index
/// ranges into `found`, by `fmfind`'s group equality (FND-06 §2.5: text
/// in its index language, case ignored and accents counted).
pub fn groups(db: &Database, table: u32, found: &[usize], fields: &[u32]) -> Vec<Range<usize>> {
    let Some(by) = fields.last() else {
        return std::iter::once(0..found.len())
            .filter(|g| !g.is_empty())
            .collect();
    };
    fs::groups(
        &Tbl { db, table },
        &ids(found),
        &keys(fields),
        &by.to_string(),
    )
    .unwrap_or_default()
}

/// PRN-01: `found` (records of `table`, sorted by the keys `sort`: field
/// ids in decimal; a name that is no field is the same for every record)
/// split into pages by the clean-room `fmstore::paginate`; `lines` gives
/// the text lines of a placed part (`fmstore::paginate::paginate_lines`).
pub fn paginate(
    db: &Database,
    table: u32,
    found: &[usize],
    sort: &[String],
    parts: &[fmstore::paginate::ReportPart],
    setup: &fmstore::paginate::PageSetup,
    lines: &dyn Fn(&fmstore::paginate::Placed) -> Vec<(f64, f64)>,
) -> Vec<fmstore::paginate::Page> {
    let mut set = fmfind::sort::FoundSet::new(ids(found));
    if !sort.is_empty() {
        set.state = fmfind::sort::SortState::Sorted;
        let keys = sort
            .iter()
            .map(|f| SortKey::new(f, FindOrder::Ascending))
            .collect();
        set.spec = Some(fmfind::sort::SortSpec::new(keys));
    }
    fmstore::paginate::paginate_lines(parts, &Tbl { db, table }, &set, setup, lines)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{AMOUNT, CITY, T, sample, summary_field};

    #[test]
    fn summary_operations() {
        // Amounts 10, 20, 30, 40, empty; cities Rome, Paris, Rome, Oslo, Rome.
        let cases = [
            (SummaryOp::Total, "100"),
            (SummaryOp::Count, "4"),
            (SummaryOp::Average, "25"),
            (SummaryOp::Minimum, "10"),
            (SummaryOp::Maximum, "40"),
            (SummaryOp::StandardDeviation, "12.9099444873580563"),
            (SummaryOp::FractionOfTotal, "1"),
            (SummaryOp::List, "10\r20\r30\r40"),
        ];
        for (op, want) in cases {
            let mut db = sample();
            let f = summary_field(&mut db, op, AMOUNT);
            let all: Vec<usize> = (0..5).collect();
            let got = summarize(&db, T, f, &all, &all).to_text();
            assert_eq!(got, want, "{op:?}");
        }
        let mut db = sample();
        let f = summary_field(&mut db, SummaryOp::FractionOfTotal, AMOUNT);
        let all: Vec<usize> = (0..5).collect();
        assert_eq!(summarize(&db, T, f, &[1], &all).to_text(), ".2"); // FileMaker shows no leading zero
    }

    #[test]
    fn date_summaries_use_day_numbers() {
        // Out of FND-06's scope (🔸 §5): a date reads as its day number,
        // and its minimum or maximum is a date again.
        let mut db = sample();
        let d = 99;
        db.tables[0].fields.push(crate::tests::field(d, "D", 1, 3));
        for (r, v) in [(0, "1/2/2024"), (1, "3/4/2024"), (2, "2/3/2024")] {
            db.tables[0].records[r].values.insert(d, v.into());
        }
        let all: Vec<usize> = (0..5).collect();
        let max = summary_field(&mut db, SummaryOp::Maximum, d);
        assert_eq!(summarize(&db, T, max, &all, &all).to_text(), "3/4/2024");
        let cnt = summary_field(&mut db, SummaryOp::Count, d);
        assert_eq!(summarize(&db, T, cnt, &all, &all).to_text(), "3");
    }

    #[test]
    fn groups_follow_break_values() {
        let db = sample();
        let mut found: Vec<usize> = (0..5).collect();
        crate::sort(&db, T, &mut found, &[(CITY, crate::Order::Ascending)]);
        let g = groups(&db, T, &found, &[CITY]);
        assert_eq!(g, vec![0..1, 1..2, 2..5]);
    }

    #[test]
    fn groups_ignore_case_not_accents() {
        // FND-04 §2.7 (S40): `Rome` and `ROME` form one group, `Róme`
        // another, after them.
        let mut db = sample();
        db.tables[0].records[4].values.insert(CITY, "ROME".into());
        db.tables[0].records[2].values.insert(CITY, "Róme".into());
        let mut found: Vec<usize> = (0..5).collect();
        crate::sort(&db, T, &mut found, &[(CITY, crate::Order::Ascending)]);
        assert_eq!(found, [3, 1, 0, 4, 2]);
        let g = groups(&db, T, &found, &[CITY]);
        assert_eq!(g, vec![0..1, 1..2, 2..4, 4..5]);
    }

    /// Summary field of `op` over `field` with option byte `flags` and
    /// second field `by`, encoded as FileMaker stores them (FORMAT.md §5).
    fn option_summary(
        db: &mut Database,
        name: &str,
        op: u8,
        field: u32,
        flags: u8,
        by: u32,
    ) -> u32 {
        let t = &mut db.tables[0];
        let id = t.fields.iter().map(|f| f.id).max().unwrap_or(0) + 1;
        let mut f = crate::tests::field(id, name, 3, 2);
        let mut raw = vec![
            op,
            flags,
            2,
            1,
            0,
            0,
            0,
            0,
            2,
            1,
            field as u8,
            0,
            0,
            0,
            0,
            1,
        ];
        raw.extend([2, 1, 0, 0, 0, 0x7F, 2, 1, by as u8, 0, 0, 0, 0, 1]);
        f.def.summary_raw = raw;
        t.fields.push(f);
        id
    }

    /// The file of `tools/oracle/summary_demo.sh`, and the values FileMaker
    /// Pro 26 showed in its Table view (unsorted, then sorted by Region),
    /// The FileMaker 26 run of tools/oracle/validation_check.ps1 (records
    /// x 1, x 2, y (no amount), "" 5; Total and Count of the amount):
    /// unsorted GetSummary by G is empty; sorted by G, the empty group's is
    /// 5, x's 3, y's empty total and 0 count; GetNthRecord follows the sort.
    #[test]
    fn get_summary_matches_filemaker() {
        use crate::tests::{field, summary_field};
        use fmp12::schema::SummaryOp;
        let (g, a) = (1, 2);
        let mut db = sample();
        let mut t = crate::Table::new(T, "Tasks", vec![field(g, "G", 1, 1), field(a, "A", 1, 2)]);
        for (gv, av) in [("x", "1"), ("x", "2"), ("y", ""), ("", "5")] {
            let r = t.new_record();
            t.records[r].values = [(g, gv), (a, av)]
                .into_iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| (k, v.to_string()))
                .collect();
        }
        db.tables[0] = t;
        summary_field(&mut db, SummaryOp::Total, a);
        summary_field(&mut db, SummaryOp::Count, a);
        db.tables[0].fields[2].name = "T".into();
        db.tables[0].fields[3].name = "CNT".into();
        let ev = |found: &[usize], sort: &[u32], r: usize, src: &str| {
            let scope = crate::Scope {
                found: Some(crate::FoundSet {
                    table: T,
                    records: found,
                    sort,
                }),
                self_value: None,
            };
            db.eval_source_in(src, T, T, Some(r), &scope)
                .map_or_else(|e| format!("error {}", e.code), |v| v.to_text())
        };
        let all = [0, 1, 2, 3];
        let u1 =
            "GetSummary ( T ; G ) & \"/\" & GetSummary ( T ; T ) & \"/\" & Get ( RecordNumber )";
        assert_eq!(ev(&all, &[], 3, u1), "/8/4");
        let mut sorted = all.to_vec();
        crate::sort(&db, T, &mut sorted, &[(g, crate::Order::Ascending)]);
        assert_eq!(sorted, [3, 0, 1, 2]);
        let s1 = "GetSummary ( T ; G ) & \"/\" & GetSummary ( CNT ; G ) & \"/\" & G & \"/\" & GetNthRecord ( A ; 2 )";
        assert_eq!(ev(&sorted, &[g], 3, s1), "5/1//1");
        let s2 = "GetSummary ( T ; G ) & \"/\" & T & \"/\" & Get ( RecordNumber )";
        assert_eq!(ev(&sorted, &[g], 0, s2), "3/8/2");
        let s3 = "GetSummary ( T ; G ) & \"/\" & GetSummary ( CNT ; G ) & \"/\" & G";
        assert_eq!(ev(&sorted, &[g], 2, s3), "/0/y");
    }

    /// GetSummary by Region giving the sub-summary values.
    #[test]
    fn summary_options_match_filemaker() {
        use crate::tests::field;
        let (region, amount, weight) = (1, 2, 3);
        let mut db = sample();
        let mut t = crate::Table::new(
            T,
            "Sales",
            vec![
                field(region, "Region", 1, 1),
                field(amount, "Amount", 1, 2),
                field(weight, "Weight", 1, 2),
            ],
        );
        let rows = [
            ("A", "10", "1"),
            ("B", "5", "4"),
            ("A", "30", "2"),
            ("C", "40", "2"),
            ("B", "15", "1"),
            ("C", "", "1"),
            ("A", "20", "3"),
        ];
        for (g, a, w) in rows {
            let r = t.new_record();
            t.records[r].values = [(region, g), (amount, a), (weight, w)]
                .into_iter()
                .filter(|(_, v)| !v.is_empty())
                .map(|(k, v)| (k, v.to_string()))
                .collect();
        }
        db.tables[0] = t;
        let run_tot = option_summary(&mut db, "RunTot", 1, amount, 0x04, 0);
        let run_tot_r = option_summary(&mut db, "RunTotR", 1, amount, 0x15, region);
        let run_cnt = option_summary(&mut db, "RunCnt", 3, amount, 0x04, 0);
        let run_cnt_r = option_summary(&mut db, "RunCntR", 3, amount, 0x15, region);
        let w_avg = option_summary(&mut db, "WAvg", 2, amount, 0x01, weight);
        let frac = option_summary(&mut db, "Frac", 7, amount, 0, 0);
        let frac_sub = option_summary(&mut db, "FracSub", 7, amount, 0x01, region);
        let sd = option_summary(&mut db, "SD", 6, amount, 0, 0);
        let sdp = option_summary(&mut db, "SDP", 6, amount, 0x01, 0);
        let num = |v: Value| v.to_num().map(|n| n.to_f64());
        let check = |got: Value, want: Option<f64>, what: &str| match (num(got.clone()), want) {
            (Some(g), Some(w)) => assert!((g - w).abs() < 1e-7, "{what}: {g} ≠ {w}"),
            (None, None) => {}
            _ => panic!("{what}: {} ≠ {want:?}", got.to_text()),
        };
        // Unsorted: no restart, no subtotal.
        let all: Vec<usize> = (0..7).collect();
        for (r, (tot, frac_v)) in [10.0, 15.0, 45.0, 85.0, 100.0, 100.0, 120.0]
            .iter()
            .zip([
                Some(10.0 / 120.0),
                Some(5.0 / 120.0),
                Some(0.25),
                Some(1.0 / 3.0),
                Some(0.125),
                None,
                Some(1.0 / 6.0),
            ])
            .enumerate()
        {
            check(
                summary_at(&db, T, run_tot, r, &all, &[]),
                Some(*tot),
                "RunTot",
            );
            check(
                summary_at(&db, T, run_tot_r, r, &all, &[]),
                Some(*tot),
                "RunTotR",
            );
            check(summary_at(&db, T, frac, r, &all, &[]), frac_v, "Frac");
            check(summary_at(&db, T, frac_sub, r, &all, &[]), None, "FracSub");
            check(
                summary_at(&db, T, w_avg, r, &all, &[]),
                Some(245.0 / 13.0),
                "WAvg",
            );
            check(
                summary_at(&db, T, sd, r, &all, &[]),
                Some(13.0384048104),
                "SD",
            );
            check(
                summary_at(&db, T, sdp, r, &all, &[]),
                Some(11.9023807142),
                "SDP",
            );
        }
        // Sorted by Region: A10 A30 A20 B5 B15 C40 C(empty).
        let mut found = all.clone();
        crate::sort(&db, T, &mut found, &[(region, crate::Order::Ascending)]);
        assert_eq!(found, vec![0, 2, 6, 1, 4, 3, 5]);
        let sort = [region];
        let body = [
            (10.0, 10.0, 1.0, 1.0, Some(1.0 / 6.0)),
            (40.0, 40.0, 2.0, 2.0, Some(0.5)),
            (60.0, 60.0, 3.0, 3.0, Some(1.0 / 3.0)),
            (65.0, 5.0, 4.0, 1.0, Some(0.25)),
            (80.0, 20.0, 5.0, 2.0, Some(0.75)),
            (120.0, 40.0, 6.0, 1.0, Some(1.0)),
            (120.0, 40.0, 6.0, 1.0, None),
        ];
        for (&r, (tot, tot_r, cnt, cnt_r, sub)) in found.iter().zip(body) {
            check(
                summary_at(&db, T, run_tot, r, &found, &sort),
                Some(tot),
                "RunTot",
            );
            check(
                summary_at(&db, T, run_tot_r, r, &found, &sort),
                Some(tot_r),
                "RunTotR",
            );
            check(
                summary_at(&db, T, run_cnt, r, &found, &sort),
                Some(cnt),
                "RunCnt",
            );
            check(
                summary_at(&db, T, run_cnt_r, r, &found, &sort),
                Some(cnt_r),
                "RunCntR",
            );
            check(
                summary_at(&db, T, frac_sub, r, &found, &sort),
                sub,
                "FracSub",
            );
        }
        // Sub-summaries by Region (GetSummary): A, B, C.
        let sub = [
            (0..3, 60.0, 60.0, 3.0, 130.0 / 6.0, 0.5, 8.16496581),
            (3..5, 80.0, 20.0, 2.0, 7.0, 1.0 / 6.0, 5.0),
            (5..7, 120.0, 40.0, 1.0, 40.0, 1.0 / 3.0, 0.0),
        ];
        for (g, tot, tot_r, cnt_r, wa, fr, sp) in sub {
            let group = &found[g];
            let s = |f: u32| summarize_sorted(&db, T, f, group, &found, &sort);
            check(s(run_tot), Some(tot), "GetSummary RunTot");
            check(s(run_tot_r), Some(tot_r), "GetSummary RunTotR");
            check(s(run_cnt_r), Some(cnt_r), "GetSummary RunCntR");
            check(s(w_avg), Some(wa), "GetSummary WAvg");
            check(s(frac), Some(fr), "GetSummary Frac");
            check(s(frac_sub), Some(1.0), "GetSummary FracSub");
            check(s(sdp), Some(sp), "GetSummary SDP");
        }
        // Worked out once for all of them, each is the same.
        let sums = Summaries::default();
        let fields = [
            run_tot, run_tot_r, run_cnt, run_cnt_r, w_avg, frac, frac_sub, sdp,
        ];
        for f in fields {
            for &r in &found {
                let one = summary_at(&db, T, f, r, &found, &sort);
                assert_eq!(sums.at(&db, (T, f), r, &found, &sort), one);
            }
            for g in [0..3, 3..5, 5..7, 0..7, 1..2] {
                let group = &found[g];
                let one = summarize_sorted(&db, T, f, group, &found, &sort);
                assert_eq!(sums.over(&db, (T, f), group, &found, &sort), one);
            }
        }
        // In a calculation: over the window's found set, by the break
        // field only when sorted by it (empty otherwise, as in FileMaker).
        let v = db.eval_source("GetSummary ( RunTotR ; Region )", T, T, Some(4));
        check(v, None, "GetSummary unsorted");
        let scope = crate::Scope {
            found: Some(crate::FoundSet {
                table: T,
                records: &found,
                sort: &sort,
            }),
            self_value: None,
        };
        let ev = |src: &str, r: usize| {
            db.eval_source_in(src, T, T, Some(r), &scope)
                .unwrap_or_else(|e| Value::text(format!("error {}", e.code)))
        };
        check(
            ev("GetSummary ( RunTotR ; Region )", 4),
            Some(20.0),
            "by Region",
        );
        check(
            ev("GetSummary ( RunTot ; RunTot )", 4),
            Some(120.0),
            "grand",
        );
        // Record 4 (B15) is the 5th of the sorted found set.
        check(ev("Get ( RecordNumber )", 4), Some(5.0), "RecordNumber");
        check(ev("RunTot", 4), Some(80.0), "running total");
        check(
            ev("GetNthRecord ( Amount ; 2 )", 4),
            Some(30.0),
            "GetNthRecord",
        );
        let few = [6, 0];
        let scope = crate::Scope {
            found: Some(crate::FoundSet {
                table: T,
                records: &few,
                sort: &[],
            }),
            self_value: None,
        };
        let ev = |src: &str| db.eval_source_in(src, T, T, Some(0), &scope);
        assert_eq!(ev("Get ( FoundCount )").unwrap().to_text(), "2");
        assert_eq!(ev("Get ( TotalRecordCount )").unwrap().to_text(), "7");
        assert_eq!(
            ev("GetSummary ( RunTot ; RunTot )").unwrap().to_text(),
            "30"
        );
        assert_eq!(
            ev("GetRecordIDsFromFoundSet ( 0 )").unwrap().to_text(),
            "7\r1"
        );
    }
}
