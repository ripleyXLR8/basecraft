//! Large tables: the work grows with the records, not with their square
//! (counted in field values read, [`crate::work`]), and gives what the
//! record by record way gives.

use calc::Value;
use fmp12::graph::Predicate;

use crate::import::{Mode, Options, import};
use crate::tests::{AMOUNT, CITY, NAME, PETS, T, sample, summary_field};
use crate::{Database, Order, Request, related_key, work};

/// `n` people `p0`…, `m` pets each owned by one of them.
fn large(n: usize, m: usize) -> Database {
    let mut db = sample();
    let t = &mut db.tables[0];
    t.records.clear();
    for i in 0..n {
        let r = t.new_record();
        t.records[r].values = [
            (NAME, format!("p{i}")),
            (AMOUNT, format!("{}", i % 7)),
            (CITY, format!("c{}", i % 10)),
        ]
        .into();
    }
    let t = &mut db.tables[1];
    t.records.clear();
    for i in 0..m {
        let r = t.new_record();
        t.records[r].values = [(1, format!("P{}", i * 3 % n)), (2, format!("pet{i}"))].into();
    }
    db
}

#[test]
fn relationships_through_the_index_match_the_scan() {
    let keys = [
        "",
        "Ada",
        "ADA",
        "ada ",
        "Straße",
        "STRASSE",
        "éa",
        "EA",
        "7",
        "07",
        "7.0",
        "7,0",
        "-0",
        "0",
        ".5",
        "0.50",
        "x7",
        "Ada\r7",
        "7\rBob\r\rAda",
        "\r",
        "1e3",
        "1000",
        "1/2/2024",
        "1/02/2024",
        "a7b0",
        "12345678901234567890",
        "12345678901234567891",
    ];
    // Text, number, date, time, timestamp on each side.
    for left in 1..=5 {
        for right in 1..=5 {
            let mut db = sample();
            for (t, f, ty) in [(0, NAME, left), (1, 1, right)] {
                let i = db.tables[t].fields.iter().position(|x| x.id == f).unwrap();
                db.tables[t].fields[i] = crate::tests::field(f, "Key", 1, ty);
                db.tables[t].records.clear();
                for k in keys {
                    let r = db.tables[t].new_record();
                    db.tables[t].records[r].values.insert(f, k.into());
                }
            }
            for (r, key) in keys.iter().enumerate() {
                // A copy has no index: its first lookup reads every record.
                let scan = db.clone().related(T, r, PETS);
                db.related(T, r, PETS);
                let (_, indexed) = work::reads(|| db.related(T, r, PETS));
                assert_eq!(indexed, scan, "{left}/{right}: {key:?}");
            }
        }
    }
}

#[test]
fn a_find_and_a_sort_on_a_related_field_read_each_record_a_few_times() {
    let (n, m) = (2000, 1000);
    let db = large(n, m);
    let req = Request {
        criteria: vec![(related_key(PETS, 2), "pet7".into())],
        omit: false,
    };
    let (reads, found) = work::reads(|| crate::find(&db, T, &[req]).unwrap());
    assert!(found.contains(&21) && found.len() < 1000, "{found:?}");
    assert!(reads < 12 * (n + m) as u64, "{reads} values read");

    let mut found: Vec<usize> = (0..n).collect();
    let key = [(related_key(PETS, 2), fmfind::sort::Order::Ascending)];
    let (reads, ()) = work::reads(|| crate::sort_from(&db, T, &mut found, &key, false));
    assert!(reads < 12 * (n + m) as u64, "{reads} values read");
    // A record written: the next lookups see it.
    let mut db = db;
    assert!(db.related(T, 2, PETS).is_empty());
    db.tables[1].records[0].values.insert(1, "p2".into());
    assert_eq!(db.related(T, 2, PETS), [0]);
    assert_eq!(db.related(T, 2, PETS), [0]);
    assert!(db.related(T, 0, PETS).is_empty());
}

/// Another predicate next to the `=`, and one without any.
#[test]
fn other_predicates_are_still_checked() {
    use fmp12::graph::JoinOp;
    let mut db = large(20, 60);
    let more = |op| Predicate {
        op,
        left_field: CITY,
        right_field: 2,
    };
    for ops in [vec![JoinOp::Less], vec![JoinOp::Cartesian]] {
        db.relationships[0].predicates.truncate(1);
        db.relationships[0]
            .predicates
            .extend(ops.into_iter().map(more));
        db.joins = Default::default();
        for r in 0..20 {
            let scan = db.clone().related(T, r, PETS);
            assert!(!scan.is_empty());
            assert_eq!(db.related(T, r, PETS), scan);
        }
    }
    db.relationships[0].predicates.remove(0);
    assert_eq!(db.related(T, 0, PETS).len(), 60);
}

#[test]
fn an_export_works_a_summary_out_once() {
    let n = 1500;
    let mut db = large(n, 1);
    let total = summary_field(&mut db, fmp12::schema::SummaryOp::Total, AMOUNT);
    let part = summary_field(&mut db, fmp12::schema::SummaryOp::FractionOfTotal, AMOUNT);
    db.tables[0].fields.iter_mut().for_each(|f| {
        if f.id == total {
            f.name = "Sum".into();
        } else if f.id == part {
            f.name = "Part".into();
        }
    });
    let found: Vec<usize> = (0..n).collect();
    let opts = crate::export::Options {
        format: crate::export::Format::Csv,
        fields: vec!["Name".into(), "Sum".into(), "Part".into()],
        ..Default::default()
    };
    let (reads, out) =
        work::reads(|| crate::export::export(&db, T, &found, None, "", &opts).unwrap());
    assert!(reads < 10 * n as u64, "{reads} values read");
    let out = String::from_utf8(out).unwrap();
    let at = |r: usize, f| crate::summary_at(&db, T, f, r, &found, &[]).to_text();
    let line = format!("\"p5\",\"{}\",\"{}\"", at(5, total), at(5, part));
    assert_eq!(out.lines().nth(5).unwrap().replace("\",.", "\",\"."), line);
}

#[test]
fn deleting_many_records_is_deleting_each() {
    let mut db = large(600, 900);
    db.relationships[0].raw = vec![fmp12::graph::RIGHT_DELETE];
    // The pets' other half goes with them: a chain back to other people.
    let mut back = db.relationships[0].clone();
    back.predicates[0].left_field = CITY;
    back.predicates[0].right_field = 2;
    back.raw = vec![fmp12::graph::LEFT_DELETE];
    db.occurrences
        .extend(db.occurrences.clone().into_iter().map(|mut o| {
            o.id += 100;
            o
        }));
    (back.left, back.right) = (T + 100, PETS + 100);
    db.relationships.push(back);
    db.tables[1].records[4].values.insert(2, "c3".into());
    let gone: Vec<usize> = (0..600).filter(|i| i % 2 == 0).collect();
    let left = |db: &Database| -> Vec<Vec<u32>> {
        let ids = |t: &crate::Table| t.records.iter().map(|r| r.id).collect();
        db.tables.iter().map(ids).collect()
    };
    let mut one = db.clone();
    for r in &gone {
        let id = db.tables[0].records[*r].id;
        if let Some(i) = one.tables[0].records.iter().position(|x| x.id == id) {
            one.delete_record(T, i);
        }
    }
    let (reads, out) = work::reads(|| db.delete_records(T, &gone));
    assert_eq!(left(&db), left(&one));
    assert_eq!(out.len(), 1500 - left(&db).concat().len());
    // `c3` people went through the chain, odd ones included (pet 4 is p12's).
    assert!(db.tables[0].records.iter().all(|r| r.values[&CITY] != "c3"));
    assert!(reads < 12 * 1500, "{reads} values read");
}

/// Rows of an import: each finds its record, and is validated, without
/// reading the table again.
#[test]
fn an_import_reads_the_table_once() {
    let n = 1499;
    let mut db = large(n, n);
    let r = db.tables[1].new_record();
    db.tables[1].records[r].values.insert(1, "added".into());
    db.value_lists.push(fmp12::valuelists::ValueList {
        id: 1,
        name: "Owners".into(),
        source: fmp12::valuelists::Source::Field {
            to: PETS,
            field: 1,
            second: None,
            second_only: false,
            sort_by_second: false,
            related_from: None,
            resort: None,
        },
        raw: Vec::new(),
    });
    // Name: unique, and one of the pets' owners (a value list).
    let o = &mut db.tables[0].fields[0].def;
    o.options.resize(26, 0);
    o.options[14] |= 1 | 1 << 2;
    o.options[15] |= 1 << 4;
    o.value_list_raw = vec![2, 1, 1];
    assert_eq!(o.validation_value_list(), Some(1));
    assert!(o.validation().unique && o.validation().always);
    let rows: Vec<Vec<String>> = std::iter::once(vec!["Name".into(), "City".into()])
        .chain((0..n).map(|i| vec![format!("P{i}"), format!("new{i}")]))
        .chain([
            vec!["".into(), "none".into()],
            vec!["added".into(), "x".into()],
            vec!["ADDED".into(), "twice".into()],
        ])
        .collect();
    let opts = Options {
        first_row_names: true,
        mode: Mode::Update {
            match_fields: vec!["Name".into()],
            add_remaining: true,
        },
        ..Default::default()
    };
    let found: Vec<usize> = (0..n).rev().collect();
    let (reads, rep) = work::reads(|| import(&mut db, T, &found, rows, &opts).unwrap());
    assert!(reads < 20 * n as u64, "{reads} values read");
    assert_eq!(rep.updated.len(), n);
    // The empty key adds; `added` too, then `ADDED` is no longer unique.
    assert_eq!(rep.added.len(), 2);
    assert_eq!((rep.errors.len(), rep.skipped), (1, 1));
    assert_eq!(rep.errors[0].rule, crate::Rule::Unique);
    let t = &db.tables[0];
    assert_eq!(t.records[9].values[&NAME], "P9");
    assert_eq!(t.records[9].values[&CITY], "new9");
    assert_eq!(t.records.len(), n + 2);
}

/// Two records with the same match value are both updated, in the found
/// set's order; one outside the found set is not.
#[test]
fn an_import_updates_every_match_of_the_found_set() {
    let mut db = large(6, 1);
    for (r, v) in [(0, "k"), (2, "K"), (4, "k"), (5, "k")] {
        db.tables[0].records[r].values.insert(NAME, v.into());
    }
    let rows = vec![vec!["k".into(), "9".into()], vec!["q".into(), "1".into()]];
    let opts = Options {
        mapping: crate::import::Mapping::ByOrder(vec!["Name".into(), "Amount".into()]),
        mode: Mode::Update {
            match_fields: vec!["Name".into()],
            add_remaining: false,
        },
        ..Default::default()
    };
    let rep = import(&mut db, T, &[4, 2, 1, 0], rows, &opts).unwrap();
    assert_eq!(
        (rep.updated, rep.skipped),
        ([4, 2, 0].map(|r| db.tables[0].records[r].id).to_vec(), 1)
    );
    assert_eq!(db.value(T, 5, AMOUNT), Value::int(5));
    let mut found = vec![0, 1, 2];
    crate::sort(&db, T, &mut found, &[(AMOUNT, Order::Ascending)]);
    assert_eq!(found, [1, 0, 2]);
}
