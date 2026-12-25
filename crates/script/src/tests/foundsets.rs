//! What a script's deletes, layout changes, sorts and reverts leave of
//! the found sets, the open records and the related records.

use super::steps::{calc, exit_c, go, rawp, var_c};
use super::*;
use crate::steps::sid;

pub(super) fn delete(id: u16) -> Step {
    step(
        id,
        StepParams::Records {
            dialog: false,
            count: None,
        },
    )
}

fn to_layout(l: u32) -> Step {
    step(
        id::GO_TO_LAYOUT,
        StepParams::GoToLayout {
            dest: LayoutDest::Layout(l),
            animation: Default::default(),
        },
    )
}

pub(super) fn to_record(h: &TestHost, n: &str) -> Step {
    step(
        id::GO_TO_RECORD,
        StepParams::GoToRecord {
            dest: RecordDest::ByCalc(calc(h, n)),
            exit_after_last: false,
            dialog: false,
        },
    )
}

fn find(city: &str) -> Step {
    find_step(id::PERFORM_FIND, vec![request(false, &[(CITY, city)])])
}

fn set(to: u32, f: u32, v: &str) -> Step {
    step(
        id::SET_FIELD,
        StepParams::SetField {
            field: Some(FieldRef {
                to,
                field: f,
                repetition: 1,
            }),
            value: Some(c(v)),
            repetition: None,
        },
    )
}

/// [`lookup_host`] on its Clients layout, the relationship deleting the
/// invoices; a portal of the invoices on that layout. With the Clients and
/// Invoices layouts and occurrences.
fn cascade_host() -> (TestHost, [u32; 4]) {
    let (mut h, [inv, ito, ..]) = lookup_host();
    let r = h.db.relationships.last_mut().unwrap();
    *r.raw.last_mut().unwrap() |= fmp12::graph::RIGHT_DELETE;
    let named = |n: &str| h.db.layouts.iter().position(|l| l.name == n).unwrap();
    let (c, i) = (named("Clients"), named("Invoices"));
    let (cl, il) = (h.db.layouts[c].id, h.db.layouts[i].id);
    h.db.layouts[c].objects = vec![fmp12::layouts::LayoutObject {
        portal: Some((ito as u64, 1, 5)),
        ..Default::default()
    }];
    h.win = Window::new(&h.db, cl);
    (h, [inv, ito, cl, il])
}

fn count(h: &TestHost, table: u32) -> usize {
    h.db.table(table).unwrap().records.len()
}

/// SCH-04 « Cascade delete »: a script's deletes take the related records
/// too, and the found sets kept for their layout forget them.
#[test]
fn script_deletes_cascade() {
    for s in [delete(id::DELETE_RECORD), delete(id::DELETE_ALL_RECORDS)] {
        let (mut h, [inv, _, cl, il]) = cascade_host();
        let steps = vec![to_layout(il), to_layout(cl), s, to_layout(il)];
        let (_, o) = go(&mut h, steps);
        assert_eq!(o.last_error, 0);
        // Both invoices were client 1's.
        assert_eq!(count(&h, inv), 0);
        assert!(h.win.found.is_empty());
    }
    // Reverting a new record deletes nothing else.
    let (mut h, [inv, ..]) = cascade_host();
    let (ct, cto) = {
        let (to, t) = layout_table(&h.db, h.win.layout).unwrap();
        (t.id, to)
    };
    let key = h.db.relationships.last().unwrap().predicates[0].left_field;
    let steps = vec![
        plain(id::NEW_RECORD),
        set(cto, key, "1"),
        plain(id::REVERT_RECORD),
    ];
    go(&mut h, steps);
    assert_eq!((count(&h, ct), count(&h, inv)), (2, 2));
}

/// SEC-02 §2.4: an account that may not delete gets 200 from every
/// deleting step, and nothing goes.
#[test]
fn deletes_need_the_privilege() {
    use fmp12::security::{Account, Security, save};
    let f = include_bytes!("../../../fmp12/assets/blank.fmp12").to_vec();
    let f = fmp12::File::from_bytes(f).unwrap();
    let s = Security::load(&f).unwrap();
    let admin = s.login("Admin", "").unwrap();
    let mut new = s.clone();
    new.add_account(Account::new("ro", "test123", 3));
    let f = fmp12::File::from_bytes(save(&f, &admin, &new).unwrap()).unwrap();
    let mut db = Database::load_as(&f, "ro", "test123").unwrap();
    let t = db.tables[0].id;
    db.tables[0].new_record();
    db.tables[0].new_record();
    let layout = db.layouts.iter().find(|l| l.is_layout()).unwrap().id;
    let mut h = TestHost::new(&[]);
    h.win = Window::new(&db, layout);
    h.db = db;
    let mut truncate = rawp(sid::TRUNCATE_TABLE, &[], 0x80, 1);
    truncate.raw[6..8].copy_from_slice(&[3, 2]);
    truncate.raw[8..10].copy_from_slice(&fmp12::save::path_elem(t));
    let mut ask = delete(id::DELETE_ALL_RECORDS);
    ask.params = StepParams::Records {
        dialog: true,
        count: None,
    };
    for s in [
        delete(id::DELETE_RECORD),
        delete(id::DELETE_ALL_RECORDS),
        ask,
        truncate,
    ] {
        let (_, o) = go(&mut h, vec![s.clone()]);
        // Truncate Table has its own code (FileMaker 26).
        let code = match s.id {
            sid::TRUNCATE_TABLE => engine::PRIVILEGES,
            _ => engine::RECORD_DENIED,
        };
        assert_eq!(o.last_error, code, "{}", s.id);
        assert_eq!((count(&h, t), h.win.found.len()), (2, 2), "{}", s.id);
    }
}

/// SCR-11 §2.1: coming back to a layout shows its found set, sort and
/// current record as they were left; layouts of one occurrence share them.
#[test]
fn layouts_keep_their_found_set() {
    let (mut h, [inv, _, cl, il]) = cascade_host();
    h.db.layouts.iter_mut().for_each(|l| l.objects.clear());
    let cid = h.db.relationships.last().unwrap().predicates[0].right_field;
    let r = h.db.new_record(inv).unwrap();
    h.db.set_values(inv, r, &[(cid, "2".into())]);
    h.win = Window::new(&h.db, il);
    let steps = vec![
        plain(id::OMIT_RECORD),
        to_record(&h, "2"),
        to_layout(cl),
        var_c(
            &h,
            "$a",
            "Get ( FoundCount ) & \"/\" & Get ( RecordNumber )",
        ),
        to_layout(il),
        exit_c(
            &h,
            "$a & \"|\" & Get ( FoundCount ) & \"/\" & Get ( RecordNumber )",
        ),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "2/1|2/2");
    assert_eq!(*h.win.found, [1, 2]);
    // The People list shows what the People form found.
    let mut h = TestHost::new(PEOPLE);
    go(
        &mut h,
        vec![to_layout(2), to_layout(1), find("Paris"), to_layout(2)],
    );
    assert_eq!(h.names(), ["Ann", "Dee"]);
}

/// A delete leaves every window's found set, not only the front one's.
#[test]
fn deletes_reach_every_window() {
    let mut h = TestHost::new(PEOPLE);
    let steps = vec![
        to_record(&h, "3"),
        rawp(sid::NEW_WINDOW, &[calc(&h, "\"W2\"")], 0x4002, 1),
        to_record(&h, "1"),
        delete(id::DELETE_RECORD),
        rawp(sid::CLOSE_WINDOW, &[], 0, 0),
        set_field(AGE, "99"),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.last_error, 0);
    assert_eq!(h.names(), ["Bob", "Cid", "Dee"]);
    // Cid is still the first window's current record.
    assert_eq!(h.db.tables[0].records[1].values[&AGE], "99");
}

/// A revert gives the layout the block was opened on its records back, not
/// the layout now shown; the record current after the deletion stays so.
#[test]
fn revert_on_another_layout() {
    let (mut h, [inv, _, cl, il]) = cascade_host();
    h.win = Window::new(&h.db, il);
    h.db.new_record(inv).unwrap();
    h.win.found = vec![0, 1, 2].into();
    h.win.current = 2;
    let steps = vec![
        rawp(sid::OPEN_TRANSACTION, &[], 0, 0),
        delete(id::DELETE_RECORD),
        to_layout(cl),
        to_record(&h, "2"),
        rawp(sid::REVERT_TRANSACTION, &[], 0, 0),
        rawp(sid::COMMIT_TRANSACTION, &[], 0, 0),
        var_c(
            &h,
            "$a",
            "Get ( FoundCount ) & \"/\" & Get ( RecordNumber )",
        ),
        to_layout(il),
        exit_c(
            &h,
            "$a & \"|\" & Get ( FoundCount ) & \"/\" & Get ( RecordNumber )",
        ),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "2/2|3/2");
    assert_eq!(count(&h, inv), 3);
}

/// Set Field on a related record keeps the record it is reached from open:
/// both are checked and counted at the commit, both go back on Revert.
#[test]
fn related_set_field_keeps_the_record_open() {
    let (mut h, [inv, ito, ..]) = cascade_host();
    let (cto, ct) = {
        let (to, t) = layout_table(&h.db, h.win.layout).unwrap();
        (to, t.id)
    };
    let name = h.db.table(ct).unwrap().field_by_name("Name").unwrap().id;
    let cname = h.db.table(inv).unwrap();
    let cname = cname.field_by_name("ClientName").unwrap().id;
    let mods = |h: &TestHost, t: u32| h.db.table(t).unwrap().records[0].modifications;
    let (c0, i0) = (mods(&h, ct), mods(&h, inv));
    let both = || vec![set(cto, name, "\"P\""), set(ito, cname, "\"R\"")];
    let mut s = both();
    s.push(plain(id::REVERT_RECORD));
    go(&mut h, s);
    let v = |h: &TestHost, t: u32, f: u32| h.db.value(t, 0, f).to_text();
    assert_eq!(v(&h, ct, name), "Ada");
    assert_ne!(v(&h, inv, cname), "R");
    let mut s = both();
    s.push(plain(id::COMMIT));
    let (e, _) = go(&mut h, s);
    assert!(e.open.is_empty());
    assert_eq!(
        (v(&h, ct, name), v(&h, inv, cname)),
        ("P".into(), "R".into())
    );
    assert_eq!((mods(&h, ct), mods(&h, inv)), (c0 + 1, i0 + 1));
    // The first record's « not empty » is checked although the related
    // one was written last.
    let t = h.db.tables.iter_mut().find(|t| t.id == ct).unwrap();
    let f = t.fields.iter_mut().find(|f| f.id == name).unwrap();
    f.def.options.resize(26, 0);
    f.def.options[15] |= 1 << 3;
    let s = vec![
        set(cto, name, "\"\""),
        set(ito, cname, "\"S\""),
        plain(id::COMMIT),
    ];
    let (_, o) = go(&mut h, s);
    assert_eq!(o.last_error, 509);
}

/// Records a run left open are committed once the app goes to another
/// record: a later Revert Record gives back only what its own run changed.
#[test]
fn revert_leaves_what_an_earlier_run_changed() {
    let mut h = TestHost::new(PEOPLE);
    let mut e = Engine::new(vec![
        script(1, vec![set_field(NAME, "\"New\"")]),
        script(
            2,
            vec![set_field(NAME, "\"Bad\""), plain(id::REVERT_RECORD)],
        ),
    ]);
    let names = |h: &TestHost| [0, 1].map(|r| h.db.value(T, r, NAME).to_text());
    e.perform(&mut h, 1, None);
    h.win.current = 1;
    let o = e.perform(&mut h, 2, None);
    assert_eq!(o.last_error, 0);
    assert_eq!(names(&h), ["New", "Bob"]);
    // Without a move the record is still open: it goes back.
    e.perform(&mut h, 1, None);
    e.perform(&mut h, 2, None);
    assert_eq!(names(&h), ["New", "Bob"]);
}

/// A delete the account may not make, or cancelled, leaves the open record
/// open: Commit Records still validates it, Revert Record undoes it.
#[test]
fn a_refused_delete_keeps_the_record_open() {
    let mut h = TestHost::new(PEOPLE);
    let mut ask = delete(id::DELETE_ALL_RECORDS);
    ask.params = StepParams::Records {
        dialog: true,
        count: None,
    };
    h.answers.push_back(DialogAnswer {
        button: 2,
        inputs: vec![],
    });
    let steps = vec![set_field(NAME, "\"Bad\""), ask, plain(id::REVERT_RECORD)];
    go(&mut h, steps);
    assert_eq!(h.names(), ["Ann", "Bob", "Cid", "Dee"]);
}

/// Revert Transaction gives back the records deleted on another layout; its
/// found set takes them when it was every record, and stays without them
/// when one was omitted.
#[test]
fn revert_a_delete_on_another_layout() {
    // The Invoices layout with a found set of its own, then never shown.
    for seen in [true, false] {
        let (mut h, [inv, _, cl, il]) = cascade_host();
        let mut steps = vec![];
        if seen {
            steps.extend([to_layout(il), plain(id::OMIT_RECORD), to_layout(cl)]);
        }
        steps.extend([
            rawp(sid::OPEN_TRANSACTION, &[], 0, 0),
            to_layout(il),
            delete(id::DELETE_RECORD),
            rawp(sid::REVERT_TRANSACTION, &[], 0, 0),
            rawp(sid::COMMIT_TRANSACTION, &[], 0, 0),
        ]);
        go(&mut h, steps);
        assert_eq!((h.win.layout, count(&h, inv)), (il, 2));
        let want: &[usize] = if seen { &[] } else { &[0, 1] };
        assert_eq!(*h.win.found, *want);
    }
}

/// FND-05 §2.5 (O10, O26): a sort, and an unsort, keep the current record.
#[test]
fn sort_keeps_the_current_record() {
    let mut h = TestHost::new(PEOPLE);
    let sort = step(
        id::SORT,
        StepParams::Sort {
            dialog: false,
            restore: true,
            keys: vec![(field(NAME), SortOrder::Descending)],
        },
    );
    let at = "Get ( RecordNumber ) & People::Name";
    let steps = vec![
        to_record(&h, "2"),
        sort,
        var_c(&h, "$a", at),
        plain(id::UNSORT),
        exit_c(&h, &format!("$a & {at}")),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "3Bob2Bob");
}

/// SCR-12 §2.5 (E09, N–Q): after Commit Records no field is active; the
/// editing steps give 3 and change nothing.
#[test]
fn commit_leaves_the_field() {
    let mut h = TestHost::new(PEOPLE);
    let steps = vec![
        step(
            id::GO_TO_FIELD,
            StepParams::GoToField {
                field: Some(field(NAME)),
                select: true,
            },
        ),
        plain(id::COMMIT),
        rawp(sid::CLEAR, &[], 0x1000, 0),
        var_c(&h, "$a", "Get ( LastError )"),
        rawp(sid::SELECT_ALL, &[], 0, 0),
        exit_c(&h, "$a & \"/\" & Get ( LastError )"),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "3/3");
    assert_eq!(h.names(), ["Ann", "Bob", "Cid", "Dee"]);
}

/// Enter Find Mode's stored requests are on the layout's occurrence, whose
/// id need not be its table's.
#[test]
fn stored_requests_on_a_second_occurrence() {
    let mut h = TestHost::new(PEOPLE);
    let to = T + 9;
    h.db.occurrences[0].id = to;
    for l in &mut h.db.layouts {
        l.table_occurrence = 0x104000 | to as u64;
    }
    let mut r = request(false, &[(NAME, "Ann")]);
    r.criteria[0].0.to = to;
    go(
        &mut h,
        vec![
            find_step(id::ENTER_FIND_MODE, vec![r]),
            set(to, NAME, "\"Bob\""),
        ],
    );
    assert_eq!(h.win.requests.len(), 1);
    assert_eq!(h.win.requests[0].criteria, [(NAME, "Bob".to_string())]);
}

/// Set Field in Find mode on a related field adds its criterion.
#[test]
fn set_field_finds_on_a_related_field() {
    let (mut h, [inv, ito, ..]) = cascade_host();
    let cid = h.db.relationships.last().unwrap().predicates[0].right_field;
    assert_eq!(count(&h, inv), 2);
    let steps = vec![
        find_step(id::ENTER_FIND_MODE, vec![]),
        set(ito, cid, "1"),
        step(
            id::PERFORM_FIND,
            StepParams::Find {
                pause: false,
                restore: false,
                requests: vec![],
            },
        ),
    ];
    let (_, o) = go(&mut h, steps);
    // Only client 1 has invoices.
    assert_eq!((o.last_error, h.win.found.as_slice()), (0, &[0][..]));
}

/// FND-05 O23: a sorted found set omitted to nothing, or a find that
/// finds nothing, is unsorted.
#[test]
fn an_empty_found_set_is_unsorted() {
    let none = find("Lima");
    let mut all = plain(id::OMIT_MULTIPLE);
    let h = TestHost::new(PEOPLE);
    all.params = StepParams::Records {
        dialog: false,
        count: Some(calc(&h, "4")),
    };
    for s in [none, all] {
        let mut h = TestHost::new(PEOPLE);
        h.win.sorted = true;
        h.win.sort = vec![NAME];
        go(&mut h, vec![s]);
        assert!(h.win.found.is_empty() && !h.win.sorted);
    }
}

/// Replace Field Contents in Find mode: no record, nothing replaced.
#[test]
fn replace_in_find_mode() {
    let mut h = TestHost::new(PEOPLE);
    let mut replace = raw_step(
        id::REPLACE_FIELD_CONTENTS,
        T,
        NAME,
        &[calc(&h, "Upper ( People::Name )")],
        0,
    );
    set_byte(&mut replace, 1, 3);
    let (_, o) = go(
        &mut h,
        vec![find_step(id::ENTER_FIND_MODE, vec![]), replace],
    );
    assert_eq!(o.last_error, error::RECORD_MISSING);
    assert_eq!(h.names(), ["Ann", "Bob", "Cid", "Dee"]);
}

/// SCR-11 N04, N05: a layout number given as text.
#[test]
fn layout_number_from_text() {
    for (n, want) in [("\"2x\"", (2, 0)), ("1.7", (1, 105)), ("\"\"", (1, 105))] {
        let mut h = TestHost::new(PEOPLE);
        let s = step(
            id::GO_TO_LAYOUT,
            StepParams::GoToLayout {
                dest: LayoutDest::NumberByCalc(calc(&h, n)),
                animation: Default::default(),
            },
        );
        let (_, o) = go(&mut h, vec![s]);
        assert_eq!((h.win.layout, o.last_error), want, "{n}");
    }
}
