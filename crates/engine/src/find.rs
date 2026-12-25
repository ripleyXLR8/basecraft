//! Find, sort and found-set operations, on the clean-room `fmfind`
//! (FND-01 finds, FND-03 related criteria, FND-04 sorts, FND-05 omit and
//! show all / omitted): an adapter from the database's tables and
//! occurrences to fmfind's [`fmfind::Table`] and [`fmfind::FindContext`].
//!
//! fmfind sees a record by its index in its table and a field by its id
//! written in decimal (`"to::field"` for a related one). Criteria are
//! typed in the active locale's formats (LOC-01 §2.4.1), and values are
//! given to fmfind in them.

use std::collections::HashMap;

use fmfind::sort::{FoundSet, SortKey, SortSpec};
use fmfind::{FieldType, FindError, Language, RecordId};
use fmp12::schema::DataType;

use calc::Value;

use crate::{Database, Order};

#[derive(Debug, Clone, Default)]
pub struct Request {
    /// (field id or [`related_key`], criterion text as typed in Find mode)
    pub criteria: Vec<(u32, String)>,
    pub omit: bool,
}

/// Criterion key of a field of another table occurrence `to` (packed as
/// [`crate::rep_key`] packs repetitions: find criteria are on repetition 1).
pub fn related_key(to: u32, field: u32) -> u32 {
    field | to << 16
}

/// What the requests of a find apply to (FND-01 §2.7).
#[derive(Debug, Clone, Copy)]
pub enum Scope<'a> {
    /// A new find on the whole table.
    New,
    /// Constrain Found Set: the records of this found set that match.
    Constrain(&'a [usize]),
    /// Extend Found Set: this found set plus the matching records.
    Extend(&'a [usize]),
}

/// A base table as fmfind sees it.
pub(crate) struct Tbl<'a> {
    pub(crate) db: &'a Database,
    pub(crate) table: u32,
}

impl Tbl<'_> {
    fn def(&self, name: &str) -> Option<&crate::Field> {
        self.db.table(self.table)?.field(name.parse().ok()?)
    }
}

impl fmfind::Table for Tbl<'_> {
    fn records(&self) -> Vec<RecordId> {
        let n = self.db.table(self.table).map_or(0, |t| t.records.len());
        (0..n as RecordId).collect()
    }
    fn field(&self, name: &str) -> Option<(FieldType, Language)> {
        let f = self.def(name)?;
        let ty = match f.data_type {
            DataType::Number => FieldType::Number,
            DataType::Date => FieldType::Date,
            DataType::Time => FieldType::Time,
            DataType::Timestamp => FieldType::Timestamp,
            _ => FieldType::Text,
        };
        // The field's index language is its W3 code; none (0) is English.
        let lang = u16::try_from(f.def.language())
            .ok()
            .and_then(Language::from_w3)
            .unwrap_or(Language::English);
        Some((ty, lang))
    }
    fn value(&self, record: RecordId, field: &str) -> String {
        let Ok(f) = field.parse() else {
            return String::new();
        };
        // Nothing for a hidden record, a calculation of it included.
        if self.db.hides(self.table, record as usize, f) {
            return String::new();
        }
        // In the locale criteria are typed in.
        let v = self.db.value(self.table, record as usize, f);
        let el = self.locale();
        match v {
            Value::Date(_) | Value::Time(_) | Value::Timestamp(_) => {
                calc::value::to_cal(&v).to_text(el)
            }
            Value::Number(_) if el.decimal_sep != '.' => {
                v.to_text().replace('.', &el.decimal_sep.to_string())
            }
            _ => v.to_text(),
        }
    }
    /// The active locale (LOC-01 §2.4.1): criteria are typed in its
    /// formats, as everything the user types.
    fn locale(&self) -> &'static fmlocale::LocaleElements {
        self.db.active_locale()
    }
    fn global(&self, name: &str) -> bool {
        self.def(name).is_some_and(|f| f.def.global())
    }
}

/// The index language of field `field` of `table` when it is a text
/// field (the language its values sort and group in); `None` otherwise.
pub(crate) fn text_language(db: &Database, table: u32, field: u32) -> Option<Language> {
    use fmfind::Table;
    match (Tbl { db, table }).field(&field.to_string())? {
        (FieldType::Text, lang) => Some(lang),
        _ => None,
    }
}

/// Related criteria and related sort keys, followed from occurrence
/// `from` (FND-03, FND-04 §2.5).
struct Related<'a> {
    db: &'a Database,
    from: u32,
    /// By occurrence id in decimal.
    occurrences: HashMap<String, Tbl<'a>>,
}

impl fmfind::FindContext for Related<'_> {
    fn occurrence(&self, occurrence: &str) -> Option<&dyn fmfind::Table> {
        self.occurrences
            .get(occurrence)
            .map(|t| t as &dyn fmfind::Table)
    }
    fn related(&self, record: RecordId, occurrence: &str) -> Vec<RecordId> {
        occurrence.parse().map_or_else(
            |_| Vec::new(),
            |to| ids(&self.db.related(self.from, record as usize, to)),
        )
    }
}

/// Related sort keys (FND-04 §2.5): the field of the first related
/// record, in the relationship's order. Summary regroups are not used.
impl fmfind::sort::SortContext for Related<'_> {
    fn related_field(&self, occurrence: &str, field: &str) -> Option<(FieldType, Language)> {
        use fmfind::Table;
        self.occurrences.get(occurrence)?.field(field)
    }
    fn related_value(&self, record: RecordId, occurrence: &str, field: &str) -> Option<String> {
        let to: u32 = occurrence.parse().ok()?;
        let t = self.db.table_of(to)?.id;
        let first = *self.db.related(self.from, record as usize, to).first()?;
        Some(self.db.value(t, first, field.parse().ok()?).to_text())
    }
}

/// What a find of `table` gives: only records the account may view,
/// whatever the requests (an omit request, or an extended found set, would
/// give the others).
fn viewable(db: &Database, table: u32, found: Result<Vec<RecordId>, FindError>) -> Found {
    let mut records = indexes(&found?);
    // Through a layout that shows no record, not even that some match.
    if db.blind() {
        return Err(FindError::NoRecords);
    }
    db.retain_viewable(table, &mut records);
    match records.is_empty() {
        true => Err(FindError::NoRecords),
        false => Ok(records),
    }
}

pub(crate) fn ids(records: &[usize]) -> Vec<RecordId> {
    records.iter().map(|&r| r as RecordId).collect()
}

fn indexes(ids: &[RecordId]) -> Vec<usize> {
    ids.iter().map(|&r| r as usize).collect()
}

/// What a find gives: the found set, or why there is none (FND-02 §2.1:
/// [`FindError::code`] is `Get ( LastError )`, 400 when a criterion was
/// refused and the previous found set stays, 401 when nothing matches).
pub type Found = Result<Vec<usize>, FindError>;

/// Runs `requests` over every record of `table`.
/// Related criteria are followed from the table's first occurrence.
pub fn find(db: &Database, table: u32, requests: &[Request]) -> Found {
    let from = db.occurrences.iter().find(|o| o.base_table == table);
    run(db, table, from.map_or(0, |o| o.id), requests, Scope::New)
}

/// Runs `requests` over every record of the table of occurrence `from`
/// (a layout's), related criteria followed from `from`.
pub fn find_from(db: &Database, from: u32, requests: &[Request]) -> Found {
    find_in(db, from, requests, Scope::New)
}

/// [`find_from`] on the whole table, or constraining or extending a found
/// set. The found set comes back in creation order. No request with a
/// criterion is error 400 ([`FindError::EmptyRequest`]).
pub fn find_in(db: &Database, from: u32, requests: &[Request], scope: Scope<'_>) -> Found {
    match db.table_of(from) {
        Some(t) => run(db, t.id, from, requests, scope),
        None => Err(FindError::NoRecords),
    }
}

fn run(db: &Database, table: u32, from: u32, requests: &[Request], scope: Scope<'_>) -> Found {
    let mut ctx = Related {
        db,
        from,
        occurrences: HashMap::new(),
    };
    // Requests without criteria are skipped (all of them empty is
    // FileMaker's error 400, for the caller).
    let reqs: Vec<fmfind::Request> = requests
        .iter()
        .filter(|q| q.criteria.iter().any(|(_, c)| !c.trim().is_empty()))
        .map(|q| fmfind::Request {
            omit: q.omit,
            criteria: q
                .criteria
                .iter()
                .map(|(k, crit)| {
                    let (to, f) = (k >> 16, k & 0xFFFF);
                    if to == 0 {
                        return (f.to_string(), crit.clone());
                    }
                    if let Some(t) = db.table_of(to) {
                        let t = Tbl { db, table: t.id };
                        ctx.occurrences.insert(to.to_string(), t);
                    }
                    (format!("{to}::{f}"), crit.clone())
                })
                .collect(),
        })
        .collect();
    // FileMaker 26: 401 in a table with no view right, 400 on a field the
    // account may not view.
    if db.unseen_table(table) {
        return Err(FindError::NoRecords);
    }
    let denied = |k: u32| {
        let t = match k >> 16 {
            0 => Some(table),
            to => db.table_of(to).map(|t| t.id),
        };
        t.is_some_and(|t| !db.opens(t, k & 0xFFFF))
    };
    let mut keys = requests.iter().flat_map(|q| &q.criteria);
    if reqs.is_empty() || keys.any(|(k, c)| !c.trim().is_empty() && denied(*k)) {
        return Err(FindError::EmptyRequest);
    }
    let cur;
    let scope = match scope {
        Scope::New => fmfind::Scope::New,
        Scope::Constrain(f) => {
            cur = ids(f);
            fmfind::Scope::Constrain(&cur)
        }
        Scope::Extend(f) => {
            cur = ids(f);
            fmfind::Scope::Extend(&cur)
        }
    };
    let t = Tbl { db, table };
    viewable(
        db,
        table,
        fmfind::find_related(&t, &ctx, &reqs, scope, today()),
    )
}

/// The current date as a day serial (partial dates in criteria).
fn today() -> i64 {
    match calc::functions::builtin_get("CurrentDate") {
        Some(calc::Value::Date(d)) => d,
        _ => 0,
    }
}

/// FND-07 Quick Find of `text` over the whole table of `layout`, through
/// its field objects left in Quick Find (`fmstore`'s field 8.1 bit
/// [`fmstore::runtime::quickfind::QF_EXCLUDED`]); fields of other
/// occurrences are followed as related fields from the layout's
/// occurrence. The setting « Activer la recherche rapide » is not read:
/// a layout with Quick Find off still searches (§2.5). Empty text is 400,
/// no match 401; both keep the found set.
pub fn quick_find(db: &Database, layout: &fmp12::layouts::Layout, text: &str) -> Found {
    use fmstore::runtime::quickfind::QF_EXCLUDED;
    let from = (layout.table_occurrence & 0xFFF) as u32;
    let Some(table) = db.table_of(from).map(|t| t.id) else {
        return Err(FindError::NoRecords);
    };
    let mut ctx = Related {
        db,
        from,
        occurrences: HashMap::new(),
    };
    let mut fields = Vec::new();
    for o in &layout.objects {
        let Some((to, f, _)) = o.field.filter(|_| o.field_flags & QF_EXCLUDED == 0) else {
            continue;
        };
        let to = (to & 0xFFF) as u32;
        let name = if to == from {
            f.to_string()
        } else {
            let Some(t) = db.table_of(to) else { continue };
            ctx.occurrences
                .insert(to.to_string(), Tbl { db, table: t.id });
            format!("{to}::{f}")
        };
        if !fields.contains(&name) {
            fields.push(name);
        }
    }
    let names: Vec<&str> = fields.iter().map(String::as_str).collect();
    let t = Tbl { db, table };
    viewable(
        db,
        table,
        fmfind::quick_find(&t, &ctx, &names, text, today()),
    )
}

/// Sorts a found set (record indexes) by fields of `table`.
pub fn sort(db: &Database, table: u32, found: &mut [usize], keys: &[(u32, Order)]) {
    let keys: Vec<_> = keys
        .iter()
        .map(|&(f, o)| {
            let o = match o {
                Order::Ascending => fmfind::sort::Order::Ascending,
                Order::Descending => fmfind::sort::Order::Descending,
            };
            (f, o)
        })
        .collect();
    let from = db.occurrences.iter().find(|o| o.base_table == table);
    sort_in(db, table, from.map_or(0, |o| o.id), found, &keys, false);
}

/// Sorts a found set of the table of occurrence `from` (a layout's) by
/// its fields, or by related fields ([`related_key`]) followed from
/// `from` (FND-04 §2.5), value-list orders included: a stable sort of the
/// records in creation order. `blanks_last`: empty values come last in
/// ascending order too (§2.2). Unchanged when a field is unknown.
pub fn sort_from(
    db: &Database,
    from: u32,
    found: &mut [usize],
    keys: &[(u32, fmfind::sort::Order)],
    blanks_last: bool,
) {
    if let Some(t) = db.table_of(from) {
        sort_in(db, t.id, from, found, keys, blanks_last);
    }
}

fn sort_in(
    db: &Database,
    table: u32,
    from: u32,
    found: &mut [usize],
    keys: &[(u32, fmfind::sort::Order)],
    blanks_last: bool,
) {
    let mut ctx = Related {
        db,
        from,
        occurrences: HashMap::new(),
    };
    let mut spec = SortSpec::new(
        keys.iter()
            .map(|(k, o)| {
                let (to, f) = (k >> 16, k & 0xFFFF);
                if to == 0 {
                    return SortKey::new(&f.to_string(), o.clone());
                }
                if let Some(t) = db.table_of(to) {
                    ctx.occurrences
                        .insert(to.to_string(), Tbl { db, table: t.id });
                }
                SortKey::new(&format!("{to}::{f}"), o.clone())
            })
            .collect(),
    );
    spec.blanks_last = blanks_last;
    if let Ok(sorted) = fmfind::sort::sort(&Tbl { db, table }, &ctx, &ids(found), &spec) {
        for (r, s) in found.iter_mut().zip(sorted) {
            *r = s as usize;
        }
        // FileMaker 26: the records the account may not view come last
        // (🔸 in descending order too).
        if keys.is_empty() || !db.limits_view(table) {
            return;
        }
        found.sort_by_cached_key(|&r| !db.can(crate::Action::View, table, Some(r)));
    }
}

/// Omit Multiple Records (FND-05 §2.2): omits `n` records of `found` from
/// `current`, which is then the next remaining record, or the last one.
/// `Err(max)`, nothing omitted, when n is 0 or more than the `max`
/// records from `current` on.
pub fn omit(found: &mut Vec<usize>, current: &mut usize, n: usize) -> Result<(), usize> {
    let mut fs = FoundSet::new(ids(found));
    fs.current = *current;
    fs.omit_multiple(n).map_err(|e| match e {
        fmfind::sort::OmitError::OutOfRange { max } => max,
    })?;
    *found = indexes(&fs.records);
    *current = fs.current;
    Ok(())
}

/// Show Omitted Only (FND-05 §2.3): the other records of `table`, in
/// creation order.
pub fn show_omitted(db: &Database, table: u32, found: &[usize]) -> Vec<usize> {
    let mut fs = FoundSet::new(ids(found));
    fs.show_omitted(&Tbl { db, table });
    indexes(&fs.records)
}

/// Show All Records (FND-05 §2.4): every record of `table` in creation
/// order, and the index in it of the current record `found[current]` (0
/// when there was none).
pub fn show_all(db: &Database, table: u32, found: &[usize], current: usize) -> (Vec<usize>, usize) {
    let mut fs = FoundSet::new(ids(found));
    fs.current = current;
    fs.show_all(&Tbl { db, table });
    (indexes(&fs.records), fs.current)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{AMOUNT, BORN, CITY, PETS, T, sample};

    fn crit(f: u32, c: &str) -> Vec<Request> {
        vec![Request {
            criteria: vec![(f, c.into())],
            omit: false,
        }]
    }

    #[test]
    fn finds_and_sorts_through_fmfind() {
        let db = sample();
        assert_eq!(find(&db, T, &crit(CITY, "rome")), Ok(vec![0, 2, 4]));
        assert_eq!(find(&db, T, &crit(AMOUNT, ">25")), Ok(vec![2, 3]));
        let none = find(&db, T, &crit(CITY, "nowhere")).unwrap_err();
        assert_eq!((none.code(), none.keeps_found_set()), (401, false));
        // Requests without criteria are skipped; none left is 400.
        let empty = find(&db, T, &[Request::default()]).unwrap_err();
        assert_eq!((empty.code(), empty.keeps_found_set()), (400, true));
        // A refused criterion is 400 too (FND-02 §2.1).
        let bad = find(&db, T, &crit(BORN, "2/30/2021")).unwrap_err();
        assert_eq!((bad.code(), bad.keeps_found_set()), (400, true));
        let dog = crit(related_key(PETS, 2), "dog");
        assert_eq!(find_from(&db, T, &dog), Ok(vec![0]));
        let rome = crit(CITY, "rome");
        assert_eq!(
            find_in(&db, T, &rome, Scope::Constrain(&[0, 1, 2])),
            Ok(vec![0, 2])
        );
        assert_eq!(
            find_in(&db, T, &rome, Scope::Extend(&[3])),
            Ok(vec![0, 2, 3, 4])
        );
        let mut all: Vec<usize> = (0..5).collect();
        sort(&db, T, &mut all, &[(CITY, Order::Ascending)]);
        assert_eq!(all, [3, 1, 0, 2, 4]);
    }

    #[test]
    fn sorts_by_related_fields() {
        // FND-04 §2.5: the first related pet (Ada: Cat, Cy: Fish); people
        // without pets sort as empty.
        let db = sample();
        let pet = related_key(PETS, 2);
        let mut all: Vec<usize> = (0..5).collect();
        sort_from(
            &db,
            T,
            &mut all,
            &[(pet, fmfind::sort::Order::Ascending)],
            false,
        );
        assert_eq!(all, [1, 3, 4, 0, 2]);
        sort_from(
            &db,
            T,
            &mut all,
            &[(pet, fmfind::sort::Order::Descending)],
            false,
        );
        assert_eq!(all, [2, 0, 1, 3, 4]);
        // §2.2: without a pet, last in ascending order too.
        let up = fmfind::sort::Order::Ascending;
        sort_from(&db, T, &mut all, &[(pet, up)], true);
        assert_eq!(all, [0, 2, 1, 3, 4]);
    }

    #[test]
    fn omit_and_show() {
        let db = sample();
        let (mut found, mut cur) = (vec![0, 1, 2, 3], 1);
        omit(&mut found, &mut cur, 2).unwrap();
        assert_eq!((found.clone(), cur), (vec![0, 3], 1));
        assert_eq!(omit(&mut found, &mut cur, 2), Err(1));
        let n = db.table(T).unwrap().records.len();
        let rest = show_omitted(&db, T, &found);
        assert_eq!(rest.len() + found.len(), n);
        assert_eq!(show_all(&db, T, &found, 1), ((0..n).collect(), 3));
    }
}
