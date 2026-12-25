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

/// An account that may do anything but delete records.
fn no_delete(h: &mut TestHost) {
    use fmp12::security::{Account, Level, RecordAccess, Security};
    let f = fmp12::File::from_bytes(fmp12::schema_edit::new_file("x").unwrap()).unwrap();
    let mut s = Security::load(&f).unwrap();
    let mut set = s.sets[1].clone();
    set.name = "Clerks".into();
    set.records = Some(RecordAccess {
        delete: Level::No,
        ..RecordAccess::ALL
    });
    set.tables.clear();
    let id = s.add_set(set);
    s.add_account(Account::new("clerk", "test123", id));
    h.db.access.session = Some(s.login("clerk", "test123").unwrap());
    assert!(!h.db.can(engine::Action::Delete, T, Some(0)));
}

/// Revert Record takes a new record out: no record related to what was
/// typed goes with it, and the delete privilege is not asked.
#[test]
fn reverting_a_new_record_deletes_nothing_else() {
    for clerk in [false, true] {
        let mut h = with_pets(&["Ann", "Bob"]);
        if clerk {
            no_delete(&mut h);
        }
        let mut e = Engine::new(vec![]);
        for s in [
            plain(id::NEW_RECORD),
            set_field(NAME, "\"Ann\""),
            plain(id::REVERT_RECORD),
        ] {
            assert_eq!(e.run_step(&mut h, &s).last_error, 0, "{clerk}");
        }
        assert_eq!(names(&h, 0), ["Ann", "Bob", "Cid", "Dee"], "{clerk}");
        assert_eq!(names(&h, 1), ["Ann", "Bob"], "{clerk}");
        assert!(e.open.is_empty());
    }
}

/// Truncate Table empties its table alone, asked or not.
#[test]
fn truncate_table_keeps_the_related_records() {
    for options in [0, 0x80] {
        let mut h = with_pets(&["Ann", "Bob"]);
        let mut e = Engine::new(vec![]);
        let mut s = rawp(sid::TRUNCATE_TABLE, &[], options, 1);
        s.raw[6..10].copy_from_slice(&[3, 2, 0x80, (T - 128) as u8]);
        let mut run = e.start_step(&mut h, &s);
        let mut st = run.resume(&mut e, &mut h, Answer::Start);
        assert_eq!(matches!(st, Status::Suspended(_)), options == 0);
        if options == 0 {
            let yes = Answer::Dialog(DialogAnswer {
                button: 1,
                inputs: Vec::new(),
            });
            st = run.resume(&mut e, &mut h, yes);
        }
        assert!(matches!(st, Status::Finished(_)));
        assert!(names(&h, 0).is_empty());
        assert_eq!(names(&h, 1), ["Ann", "Bob"]);
    }
}

/// People whose City names a parent; deleting one deletes its children.
fn family() -> TestHost {
    let people = [
        ("c1", "", "p"),
        ("c2", "", "p"),
        ("p", "", ""),
        ("n1", "", ""),
        ("n2", "", ""),
        ("n3", "", ""),
    ];
    let mut h = TestHost::new(&people);
    h.db.occurrences.push(fmp12::graph::TableOccurrence {
        id: PETS,
        name: "Children".into(),
        base_table: T,
        ..Default::default()
    });
    h.db.relationships.push(fmp12::graph::Relationship {
        left: T,
        right: PETS,
        predicates: vec![fmp12::graph::Predicate {
            op: fmp12::graph::JoinOp::Equal,
            left_field: NAME,
            right_field: CITY,
        }],
        raw: vec![fmp12::graph::RIGHT_DELETE],
        ..Default::default()
    });
    h
}

/// A cascade that takes records before the current one: the next record
/// is current, or the same one when it stays.
#[test]
fn a_cascade_in_the_layouts_table_keeps_the_place() {
    let mut h = family();
    h.win.current = 2;
    let mut e = Engine::new(vec![]);
    assert_eq!(e.run_step(&mut h, &delete(id::DELETE_RECORD)).last_error, 0);
    assert_eq!(names(&h, 0), ["n1", "n2", "n3"]);
    assert_eq!((h.win.found.len(), h.win.current), (3, 0));
}

/// Delete Portal Row and the Data API move the rows under a record being
/// edited: it stays the open one, and Revert puts back its own values, with
/// the portal's records (FileMaker 26).
#[test]
fn a_deletion_keeps_the_record_being_edited() {
    for api in [false, true] {
        let mut h = family();
        h.win.current = 4;
        let layout = h.win.layout;
        let l = h.db.layouts.iter_mut().find(|l| l.id == layout).unwrap();
        l.objects.push(fmp12::layouts::LayoutObject {
            id: 900,
            portal: Some((u64::from(T), 6, 1)),
            ..Default::default()
        });
        let lname = l.name.clone();
        let mut e = Engine::new(vec![]);
        let edit = set_field(AGE, "7");
        assert_eq!(e.run_step(&mut h, &edit).last_error, 0);
        let s = if api {
            let req = format!(
                "\"{{\\\"action\\\":\\\"delete\\\",\\\"layouts\\\":\\\"{lname}\\\",\\\"recordId\\\":\\\"3\\\"}}\""
            );
            super::datafiles::st(
                crate::net::DATA_API,
                0x1000,
                0,
                None,
                Some("$$out"),
                &[&req],
            )
        } else {
            h.win.portal_row = 3;
            h.win.portal_record = Some(PortalRecord {
                to: T,
                record: 3,
                portal: 900,
                layout,
                parent: 4,
            });
            h.win.field = None;
            rawp(sid::DELETE_PORTAL_ROW, &[], 0x80, 0)
        };
        assert_eq!(e.run_step(&mut h, &s).last_error, 0, "{api}");
        assert_eq!(names(&h, 0), ["n1", "n2", "n3"], "{api}");
        assert_eq!(h.win.current, 1, "{api}");
        assert_eq!(e.open.first().map(|o| o.1), Some(1), "{api}");
        assert_eq!(e.locks.holder(T, 4), None);
        let r = e.run_step(&mut h, &plain(id::REVERT_RECORD));
        assert_eq!(r.last_error, 0);
        let back: &[&str] = if api { &[] } else { &["c1", "c2", "p"] };
        assert_eq!(names(&h, 0), [back, &["n1", "n2", "n3"]].concat(), "{api}");
        assert_eq!(h.win.current, back.len() + 1, "{api}");
        assert_eq!(h.db.tables[0].records[back.len() + 1].values[&AGE], "");
        // Refused, it says so and the record stays.
        if api {
            no_delete(&mut h);
            let req = format!(
                "\"{{\\\"action\\\":\\\"delete\\\",\\\"layouts\\\":\\\"{lname}\\\",\\\"recordId\\\":\\\"4\\\"}}\""
            );
            let s = super::datafiles::st(s.id, 0x1000, 0, None, Some("$$out"), &[&req]);
            assert_eq!(e.run_step(&mut h, &s).last_error, 200);
            assert_eq!(names(&h, 0).len(), 3);
        }
    }
}
