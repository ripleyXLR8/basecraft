//! Portal rows, the creation row, reverts and open records as FileMaker
//! Pro 26 was observed to do them (2026-12-25).

use super::steps::calc;
use super::*;

/// [`staff_host`] whose Tasks are created and deleted through the
/// relationship, in a portal of 5 rows. With Tasks' occurrence and Title,
/// and Staff's occurrence and Name.
fn host() -> (TestHost, Engine, [u32; 2], [u32; 2], [u32; 2]) {
    use fmp12::graph::{LEFT_CREATE, LEFT_DELETE, RIGHT_CREATE, RIGHT_DELETE};
    let (mut h, _, tto, [_, sto, name], tasks) = staff_host();
    for r in &mut h.db.relationships {
        if let Some(flags) = r.raw.last_mut() {
            match (r.left == tto, r.right == tto) {
                (_, true) => *flags |= RIGHT_CREATE | RIGHT_DELETE,
                (true, _) => *flags |= LEFT_CREATE | LEFT_DELETE,
                _ => {}
            }
        }
    }
    let layout = h.win.layout;
    let l = h.db.layouts.iter_mut().find(|l| l.id == layout).unwrap();
    l.objects[0].portal = Some((tto as u64, 5, 1));
    (h, Engine::new(vec![]), [tto, tasks[1]], [sto, name], tasks)
}

fn at_row(h: &TestHost, n: &str) -> Step {
    let mut s = super::steps::rawp(id::GO_TO_PORTAL_ROW, &[calc(h, n)], 0, 5);
    s.params = StepParams::default();
    s
}

fn to_field([to, field]: [u32; 2]) -> Step {
    let field = Some(FieldRef {
        to,
        field,
        repetition: 1,
    });
    let select = false;
    step(id::GO_TO_FIELD, StepParams::GoToField { field, select })
}

fn to_record(n: usize) -> Step {
    let dest = match n {
        1 => RecordDest::First,
        _ => RecordDest::Last,
    };
    let params = StepParams::GoToRecord {
        dest,
        exit_after_last: false,
        dialog: false,
    };
    step(id::GO_TO_RECORD, params)
}

/// Runs `s`, then gives `error row open state/open count name title titles`.
fn log(e: &mut Engine, h: &mut TestHost, s: Step) -> String {
    let err = e.run_step(h, &s).last_error;
    let what = "Get ( ActivePortalRowNumber ) & \" \" & Get ( RecordOpenState ) & \"/\" \
                & Get ( RecordOpenCount ) & \" \" & Staff::Name & \" \" & Tasks::Title & \" \" \
                & Substitute ( List ( Tasks::Title ) ; \"¶\" ; \",\" )";
    let what = calc(h, what);
    format!("{err} {}", e.evaluate(h, &what).unwrap().to_text())
}

/// The creation row follows the related records: Last, Next and a number
/// reach it, one further is 101 and stays; Set Field there creates a
/// record and leaves the others alone.
#[test]
fn creation_row() {
    let (mut h, mut e, title, _, tasks) = host();
    let set = |v: &str| set_to(title[0], title[1], v);
    let mut go = |h: &mut TestHost, s: Step| log(&mut e, h, s);
    assert_eq!(go(&mut h, to_field(title)), "0 1 0/0 Ann a a,b,c");
    assert_eq!(go(&mut h, go_row(2)), "0 4 0/0 Ann  a,b,c");
    assert_eq!(go(&mut h, go_row(4)), "101 4 0/0 Ann  a,b,c");
    assert_eq!(go(&mut h, set("\"new\"")), "0 4 0/1 Ann new a,b,c,new");
    // The row is the new record's: the next Set Field edits it.
    assert_eq!(go(&mut h, set("\"n2\"")), "0 4 0/1 Ann n2 a,b,c,n2");
    assert_eq!(go(&mut h, plain(id::REVERT_RECORD)), "0 0 0/0 Ann a a,b,c");
    assert_eq!(column(&h, tasks), ["a", "b", "c"]);
    // By number and with no field active.
    let mut go = |h: &mut TestHost, s: Step| log(&mut e, h, s);
    assert_eq!(go(&mut h, plain(id::COMMIT)), "0 0 0/0 Ann a a,b,c");
    for (n, want) in [
        ("3", "0 3 0/0 Ann c a,b,c"),
        ("4", "0 4 0/0 Ann  a,b,c"),
        ("5", "101 4 0/0 Ann  a,b,c"),
        ("0", "101 4 0/0 Ann  a,b,c"),
    ] {
        let s = at_row(&h, n);
        assert_eq!(go(&mut h, s), want, "{n}");
    }
    assert_eq!(go(&mut h, delete_row()), "101 4 0/0 Ann  a,b,c");
    assert_eq!(go(&mut h, set("\"new\"")), "0 4 0/1 Ann new a,b,c,new");
    assert_eq!(go(&mut h, plain(id::COMMIT)), "0 0 0/0 Ann a a,b,c,new");
    // A record without tasks: its first row.
    assert_eq!(go(&mut h, to_record(2)), "0 0 0/0 Bob  ");
    assert_eq!(go(&mut h, go_row(2)), "0 1 0/0 Bob  ");
    assert_eq!(go(&mut h, set("\"b\"")), "0 1 0/1 Bob b b");
}

/// Go to Portal Row commits nothing: Revert Record still undoes the
/// parent's edit.
#[test]
fn portal_row_keeps_the_parent_open() {
    let (mut h, mut e, title, name, _) = host();
    let mut go = |s: Step| log(&mut e, &mut h, s);
    go(set_to(name[0], name[1], "\"Zoe\""));
    assert_eq!(go(go_row(1)), "0 1 2/1 Zoe a a,b,c");
    go(set_to(title[0], title[1], "\"x\""));
    assert_eq!(go(go_row(4)), "0 2 2/2 Zoe b x,b,c");
    assert_eq!(go(plain(id::REVERT_RECORD)), "0 0 0/0 Ann a a,b,c");
}

/// No creation row where the relationship creates nothing, nor for an
/// account that may not create: nothing is written.
#[test]
fn creation_row_refused() {
    let (mut h, _, tto, _, tasks) = staff_host();
    let mut e = Engine::new(vec![]);
    assert_eq!(e.run_step(&mut h, &go_row(2)).last_error, 0);
    assert_eq!(e.run_step(&mut h, &go_row(4)).last_error, 101);
    let (mut h, mut e, title, ..) = host();
    assert_eq!(e.run_step(&mut h, &go_row(2)).last_error, 0);
    // Set 3: [Read-Only Access].
    let k = fmp12::security::Account::new("k", "test123", 3);
    h.db.access.security.as_mut().unwrap().add_account(k);
    h.db.relogin("k", "test123").unwrap();
    let set = set_to(tto, title[1], "\"x\"");
    assert_ne!(e.run_step(&mut h, &set).last_error, 0);
    assert_eq!(column(&h, tasks), ["a", "b", "c"]);
}

/// Set Field on a related field with no related record creates it, also
/// under a new parent not committed yet; the next one edits that record.
/// Revert Record takes both away.
#[test]
fn set_field_creates_the_first_related_record() {
    let (mut h, mut e, title, name, tasks) = host();
    let set = |v: &str| set_to(title[0], title[1], v);
    let mut go = |h: &mut TestHost, s: Step| log(&mut e, h, s);
    go(&mut h, to_record(2));
    assert_eq!(go(&mut h, set("\"b\"")), "0 0 0/1 Bob b b");
    assert_eq!(go(&mut h, set("\"b2\"")), "0 0 0/1 Bob b2 b2");
    assert_eq!(go(&mut h, plain(id::COMMIT)), "0 0 0/0 Bob b2 b2");
    // A new parent, its key given by hand (no auto-enter here).
    let id = h.db.table_of(name[0]).unwrap().field_by_name("Id").unwrap();
    let id = id.id;
    let who = h.db.table(tasks[0]).unwrap().field_by_name("Who").unwrap();
    let who = who.id;
    for end in [id::REVERT_RECORD, id::COMMIT] {
        go(&mut h, plain(id::NEW_RECORD));
        go(&mut h, set_to(name[0], name[1], "\"New\""));
        // No match value yet: nothing to relate the record to.
        assert_eq!(e_err(&go(&mut h, set("\"c\""))), "101");
        go(&mut h, set_to(name[0], id, "7"));
        go(&mut h, set("\"c1\""));
        assert!(go(&mut h, set("\"c2\"")).ends_with(" New c2 c2"));
        assert_eq!(column(&h, tasks), ["a", "b", "c", "b2", "c2"]);
        go(&mut h, plain(end));
    }
    assert_eq!(column(&h, tasks), ["a", "b", "c", "b2", "c2"]);
    assert_eq!(h.db.value(tasks[0], 4, who).to_text(), "7");
    assert_eq!(h.db.table_of(name[0]).unwrap().records.len(), 3);
}

/// The error at the start of a [`log`].
fn e_err(s: &str) -> &str {
    s.split(' ').next().unwrap()
}

/// Notes, copied from Tasks: « a », « a », « b », deleted with the task of
/// that Title.
fn add_notes(h: &mut TestHost, tto: u32, [t, title]: [u32; 2]) -> [u32; 2] {
    let mut notes = h.db.table(t).unwrap().clone();
    (notes.id, notes.name) = (900, "Notes".into());
    for (r, v) in notes.records.iter_mut().zip(["a", "a", "b"]) {
        r.values.insert(title, v.into());
    }
    h.db.tables.push(notes);
    let mut o =
        h.db.occurrences
            .iter()
            .find(|o| o.id == tto)
            .unwrap()
            .clone();
    (o.id, o.base_table, o.name) = (900, 900, "Notes".into());
    h.db.occurrences.push(o);
    let mut rel = h.db.relationships[0].clone();
    (rel.id, rel.left, rel.right) = (900, tto, 900);
    rel.predicates.truncate(1);
    (rel.predicates[0].left_field, rel.predicates[0].right_field) = (title, title);
    *rel.raw.last_mut().unwrap() = fmp12::graph::RIGHT_DELETE;
    h.db.relationships.push(rel);
    [900, title]
}

/// Delete Portal Row leaves the parent open: Revert Record undoes its edit
/// and brings the row back, with the records deleted with it, each as it
/// was; after Commit Records it stays deleted.
#[test]
fn revert_brings_a_deleted_portal_row_back() {
    for (end, left) in [
        (id::REVERT_RECORD, ["a", "b", "c"].as_slice()),
        (id::COMMIT, &["b", "c"]),
    ] {
        let (mut h, mut e, title, name, tasks) = host();
        let notes = add_notes(&mut h, title[0], tasks);
        for s in [set_to(name[0], name[1], "\"Zoe\""), go_row(1), delete_row()] {
            assert_eq!(e.run_step(&mut h, &s).last_error, 0);
        }
        assert_eq!(column(&h, tasks), ["b", "c"]);
        assert_eq!(column(&h, notes), ["b"]);
        assert!(log(&mut e, &mut h, plain(id::COMMENT)).contains(" 2/"));
        assert_eq!(e.run_step(&mut h, &plain(end)).last_error, 0);
        assert_eq!(column(&h, tasks), left);
        let back = end == id::REVERT_RECORD;
        assert_eq!(column(&h, notes).len(), if back { 3 } else { 1 });
        let names = column(&h, [h.db.table_of(name[0]).unwrap().id, name[1]]);
        assert_eq!(names[0], if back { "Ann" } else { "Zoe" });
        // Nothing is left for a later Revert Record.
        e.run_step(&mut h, &plain(id::REVERT_RECORD));
        assert_eq!(column(&h, tasks), left);
    }
}

/// A row whose cascade reaches a record the account may not delete stays:
/// 200, not a success that deleted nothing.
#[test]
fn delete_portal_row_needs_every_records_privilege() {
    use fmp12::security::{Level, RecordAccess, TableAccess};
    let (mut h, mut e, title, _, tasks) = host();
    let notes = add_notes(&mut h, title[0], tasks);
    h.db.access = super::privileges::access(|x| {
        x.records = Some(RecordAccess::ALL);
        let mut keep = TableAccess {
            access: RecordAccess::ALL,
            ..Default::default()
        };
        keep.access.delete = Level::No;
        x.tables.insert(notes[0], keep);
    });
    let n = column(&h, notes).len();
    assert_eq!(e.run_step(&mut h, &go_row(1)).last_error, 0);
    assert_eq!(e.run_step(&mut h, &delete_row()).last_error, 200);
    assert_eq!(column(&h, tasks), ["a", "b", "c"]);
    assert_eq!(column(&h, notes).len(), n);
}

/// The dialog's Delete is undone too; a row created in the same edit does
/// not come back.
#[test]
fn revert_after_deleting_by_dialog_and_a_new_row() {
    let (mut h, mut e, title, _, tasks) = host();
    let mut ask = delete_row();
    ask.options = 0;
    h.answers.push_back(DialogAnswer {
        button: 1,
        inputs: vec![],
    });
    let set = set_to(title[0], title[1], "\"new\"");
    for s in [go_row(1), ask, go_row(2), set, delete_row()] {
        assert_eq!(e.run_step(&mut h, &s).last_error, 0);
    }
    assert_eq!(column(&h, tasks), ["b", "c"]);
    e.run_step(&mut h, &plain(id::REVERT_RECORD));
    assert_eq!(column(&h, tasks), ["a", "b", "c"]);
}

/// Runs `steps` in a transaction started on record `from` of the four
/// people and reverted: `state found total number name` before the revert,
/// then after it; and the found set and names left.
fn reverted(from: &str, steps: Vec<Step>) -> (String, Vec<usize>, Vec<String>) {
    use crate::steps::sid;
    let mut h = TestHost::new(PEOPLE);
    let state = "Get ( FoundCount ) & \" \" & Get ( TotalRecordCount ) & \" \" & \
                 Get ( RecordNumber ) & \" \" & People::Name";
    let raw = |id| super::steps::rawp(id, &[], 0, 0);
    let mut all = vec![
        super::foundsets::to_record(&h, from),
        raw(sid::OPEN_TRANSACTION),
    ];
    all.extend(steps);
    all.extend([
        super::steps::var_c(&h, "$a", state),
        raw(sid::REVERT_TRANSACTION),
        raw(sid::COMMIT_TRANSACTION),
        super::steps::exit_c(&h, &format!("$a & \" / \" & {state}")),
    ]);
    let (_, o) = super::steps::go(&mut h, all);
    let names = column(&h, [h.db.tables[0].id, NAME]);
    (o.result.to_text(), h.win.found.to_vec(), names)
}

/// Revert Transaction gives the values and the records back, and keeps the
/// found set the script made: only one that was every record is so again.
#[test]
fn revert_transaction_keeps_the_scripts_found_set() {
    let all = ["Ann", "Bob", "Cid", "Dee"];
    let set = |v: &str| set_field(NAME, v);
    let new = || plain(id::NEW_RECORD);
    let (log, found, names) = reverted("1", vec![new(), set("\"X\""), new(), set("\"Y\"")]);
    assert_eq!(log, "6 6 6 Y / 4 4 4 Dee");
    assert_eq!(
        (found, names),
        (vec![0, 1, 2, 3], all.map(String::from).to_vec())
    );
    let delete = super::foundsets::delete(id::DELETE_RECORD);
    let (log, found, names) = reverted("1", vec![delete.clone()]);
    assert_eq!(log, "3 3 1 Bob / 4 4 2 Bob");
    assert_eq!(
        (found, names),
        (vec![0, 1, 2, 3], all.map(String::from).to_vec())
    );
    let steps = vec![delete, to_record(1), set("\"X\""), plain(id::OMIT_RECORD)];
    let (log, found, names) = reverted("4", steps);
    assert_eq!(log, "2 3 1 Bob / 2 4 1 Bob");
    assert_eq!((found, names), (vec![1, 2], all.map(String::from).to_vec()));
    let find = find_step(id::PERFORM_FIND, vec![request(false, &[(NAME, "Cid")])]);
    let (log, found, names) = reverted("1", vec![find, set("\"X\"")]);
    assert_eq!(log, "1 4 1 X / 1 4 1 Cid");
    assert_eq!((found, names), (vec![2], all.map(String::from).to_vec()));
}

/// Revert Record on a new record: the last one of the found set is current.
#[test]
fn revert_a_new_record_shows_the_last_one() {
    let mut h = TestHost::new(PEOPLE);
    let steps = vec![
        super::foundsets::to_record(&h, "2"),
        plain(id::NEW_RECORD),
        plain(id::REVERT_RECORD),
    ];
    super::steps::go(&mut h, steps);
    assert_eq!((h.win.found.len(), h.win.current), (4, 3));
}

/// Duplicate Record with a portal row active copies the related record,
/// also when the insertion point came with another record; Revert Record
/// takes the copy out.
#[test]
fn duplicate_copies_the_portal_rows_record() {
    let (mut h, mut e, title, name, tasks) = host();
    let staff = h.db.table_of(name[0]).unwrap().id;
    let mut go = |h: &mut TestHost, s: Step| log(&mut e, h, s);
    go(&mut h, go_row(1));
    go(&mut h, go_row(4));
    let dup = || plain(id::DUPLICATE_RECORD);
    assert_eq!(go(&mut h, dup()), "0 4 0/1 Ann b a,b,c,b");
    assert_eq!(go(&mut h, plain(id::REVERT_RECORD)), "0 0 0/0 Ann a a,b,c");
    // Bob's task, reached by Go to Record from Ann's portal.
    go(&mut h, to_record(2));
    go(&mut h, set_to(title[0], title[1], "\"d\""));
    go(&mut h, to_record(1));
    go(&mut h, go_row(1));
    assert_eq!(go(&mut h, to_record(2)), "0 1 0/0 Bob d d");
    assert_eq!(go(&mut h, dup()), "0 2 0/1 Bob d d,d");
    assert_eq!(column(&h, [staff, name[1]]), ["Ann", "Bob"]);
    // No row active: the layout's record.
    go(&mut h, plain(id::COMMIT));
    go(&mut h, dup());
    assert_eq!(column(&h, [staff, name[1]]), ["Ann", "Bob", "Bob"]);
    assert_eq!(column(&h, tasks), ["a", "b", "c", "d", "d"]);
}

/// Get ( RecordOpenCount ) counts the records deleted with a portal row
/// and, in a transaction, those worked on since it opened.
#[test]
fn open_records_are_all_counted() {
    use crate::steps::sid;
    let (mut h, mut e, title, _, tasks) = host();
    add_notes(&mut h, title[0], tasks);
    e.run_step(&mut h, &go_row(1));
    // « a » and its two notes.
    let after = log(&mut e, &mut h, delete_row());
    assert_eq!(after, "0 0 0/3 Ann b b,c");
    let mut h = TestHost::new(PEOPLE);
    let raw = |id| super::steps::rawp(id, &[], 0, 0);
    let state = "Get ( RecordOpenState ) & \"/\" & Get ( RecordOpenCount )";
    let var = |h: &TestHost, n: &str| super::steps::var_c(h, n, state);
    let delete = super::foundsets::delete(id::DELETE_RECORD);
    let steps = vec![
        raw(sid::OPEN_TRANSACTION),
        plain(id::NEW_RECORD),
        plain(id::NEW_RECORD),
        var(&h, "$a"),
        raw(sid::REVERT_TRANSACTION),
        raw(sid::COMMIT_TRANSACTION),
        var(&h, "$b"),
        raw(sid::OPEN_TRANSACTION),
        delete,
        to_record(1),
        set_field(NAME, "\"X\""),
        plain(id::OMIT_RECORD),
        var(&h, "$c"),
        raw(sid::COMMIT_TRANSACTION),
        super::steps::exit_c(
            &h,
            &format!("$a & \" \" & $b & \" \" & $c & \" \" & {state}"),
        ),
    ];
    let (_, o) = super::steps::go(&mut h, steps);
    assert_eq!(o.result.to_text(), "1/2 0/0 0/2 0/0");
}
