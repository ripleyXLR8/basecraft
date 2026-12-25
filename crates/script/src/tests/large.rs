//! Scripts on large tables: what a step must not copy, and Delete steps
//! with the relationships' deletions.

use super::steps::rawp;
use super::*;
use crate::steps::sid;

const PETS: u32 = 131;

/// People, and pets each owned (by name) by one of them; deleting a
/// person deletes their pets.
fn with_pets(owners: &[&str]) -> TestHost {
    let mut h = TestHost::new(PEOPLE);
    let mut f = h.db.tables[0].fields[0].clone();
    f.name = "Owner".into();
    let mut pets = engine::Table::new(PETS, "Pets", vec![f]);
    for o in owners {
        let r = pets.new_record();
        pets.records[r].values.insert(NAME, (*o).into());
    }
    h.db.tables.push(pets);
    h.db.occurrences.push(fmp12::graph::TableOccurrence {
        id: PETS,
        name: "Pets".into(),
        base_table: PETS,
        ..Default::default()
    });
    h.db.relationships.push(fmp12::graph::Relationship {
        left: T,
        right: PETS,
        predicates: vec![fmp12::graph::Predicate {
            op: fmp12::graph::JoinOp::Equal,
            left_field: NAME,
            right_field: NAME,
        }],
        raw: vec![fmp12::graph::RIGHT_DELETE],
        ..Default::default()
    });
    h
}

fn names(h: &TestHost, table: usize) -> Vec<&str> {
    let t = &h.db.tables[table];
    t.records.iter().map(|r| r.values[&NAME].as_str()).collect()
}

fn delete(id: u16) -> Step {
    let (dialog, count) = (false, None);
    step(id, StepParams::Records { dialog, count })
}

/// SCH-04, cascade delete: Delete Record and Delete All Records take the
/// related records with them, as Records › Delete does.
#[test]
fn delete_steps_delete_the_related_records() {
    let mut h = with_pets(&["Ann", "Cid", "Bob", "Ann", "x"]);
    let mut e = Engine::new(vec![]);
    assert_eq!(e.run_step(&mut h, &delete(id::DELETE_RECORD)).last_error, 0);
    assert_eq!(names(&h, 0), ["Bob", "Cid", "Dee"]);
    assert_eq!(names(&h, 1), ["Cid", "Bob", "x"]);
    assert_eq!(*h.win.found, [0, 1, 2]);
    // The found set only (Dee, Bob); the window keeps the others' indexes.
    h.win.found = vec![2, 0].into();
    let all = delete(id::DELETE_ALL_RECORDS);
    assert_eq!(e.run_step(&mut h, &all).last_error, 0);
    assert_eq!(names(&h, 0), ["Cid"]);
    assert_eq!(names(&h, 1), ["Cid", "x"]);
    assert!(h.win.found.is_empty());
}

/// Opening a transaction shares the records: a table is copied when it is
/// first written, the others never; a revert puts them back.
#[test]
fn a_transaction_copies_only_the_tables_written() {
    let mut h = with_pets(&["Ann", "Bob"]);
    let at = |h: &TestHost, t: usize| h.db.tables[t].records.as_ptr();
    let (people, pets) = (at(&h, 0), at(&h, 1));
    let mut e = Engine::new(vec![]);
    let open = rawp(sid::OPEN_TRANSACTION, &[], 0, 0);
    let mut run = e.start_step(&mut h, &open);
    run.resume(&mut e, &mut h, Answer::Start);
    let kept = h.db.clone();
    assert_eq!((at(&h, 0), at(&h, 1)), (people, pets));
    h.db.set_values(T, 0, &[(NAME, "Zoe".into())]);
    assert_ne!(at(&h, 0), people);
    assert_eq!(at(&h, 1), pets);
    h.db.tables[0].records = kept.tables[0].records.clone();
    assert_eq!((at(&h, 0), names(&h, 0)[0]), (people, "Ann"));
    // A calculation's copy of the window shares the found set.
    let w = h.win.clone();
    assert_eq!(w.found.as_ptr(), h.win.found.as_ptr());
}
