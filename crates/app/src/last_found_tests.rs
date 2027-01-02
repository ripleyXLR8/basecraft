//! A file opens as FileMaker left it (FORMAT.md §13): the records last
//! found, still sorted, on the same current record; every record once
//! another program changed one. [`leave`] writes the list FileMaker leaves.
//! A file changed here opens where it was left, too.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use fmp12::graph::SortKey;
use fmp12::schema::DataType;
use fmp12::schema_edit::{Editor, FieldSpec, new_file};
use fmp12::scripts::SortOrder;
use fmstore::tree::ItemKey;

use super::*;
use crate::ui_tests::{harness_for, restrict};

/// The occurrences of the one table, and its fields after a new table's.
const PEOPLE: u32 = 129;
const OTHERS: u32 = 130;
const NAME: u32 = 6;
const CITY: u32 = 7;

/// P1 to P6 (records 1 to 6), of the cities F to A.
fn people() -> Vec<u8> {
    people_in(engine::fmfind::Language::English)
}

/// The same, with the cities in language `lang`.
fn people_in(lang: engine::fmfind::Language) -> Vec<u8> {
    let mut file = fmp12::File::from_bytes(new_file("People").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let t = db.tables[0].id;
    for (id, n) in [(NAME, "Name"), (CITY, "City")] {
        let mut f = FieldSpec::new(n, DataType::Text);
        f.index_language = lang.w3().map(u32::from);
        assert_eq!(db.add_field(&mut file, t, &f).unwrap(), id);
    }
    let others = db.edit_schema(&mut file, |ed| ed.add_occurrence(t, "Others"));
    assert_eq!((db.occurrences[0].id, others.unwrap()), (PEOPLE, OTHERS));
    for i in 1..=6 {
        add(&mut db, &format!("P{i}"), &char::from(b'G' - i).to_string());
    }
    db.save(&file).unwrap()
}

fn add(db: &mut Database, name: &str, city: &str) {
    let t = db.tables[0].id;
    let r = db.new_record(t).unwrap();
    db.set_values(t, r, &[(NAME, name.into()), (CITY, city.into())]);
}

/// `file` changed and saved by BaseCraft.
fn edited(file: &[u8], change: impl FnOnce(&mut Database)) -> Vec<u8> {
    let file = fmp12::File::from_bytes(file.to_vec()).unwrap();
    let mut db = Database::load(&file).unwrap();
    change(&mut db);
    db.save(&file).unwrap()
}

/// The node of occurrence `to`'s record list, `[TO].[7].[1]`.
fn node(to: u32) -> Vec<Vec<u8>> {
    vec![vec![0xD0, 0, (to - 128) as u8], vec![7], vec![1]]
}

/// Writes `items` (their keys below that node) as FileMaker's.
fn put(file: &mut Vec<u8>, to: u32, items: Vec<(Vec<Vec<u8>>, Vec<u8>)>) {
    let item = |(k, v)| (ItemKey::value([node(to), k].concat()), Some(v));
    let items = items.into_iter().map(item).collect();
    fmstore::update::commit(file, &items, Default::default()).unwrap();
}

/// The table's element, and its change counter.
const TABLE: [u8; 2] = [0x80, 1];
fn counter(file: &[u8]) -> u32 {
    let path = [vec![3], vec![16], vec![5], TABLE.to_vec()];
    let v = fmstore::tree::lookup(file, &path, &[251]).unwrap().unwrap();
    u32::from_be_bytes(v.try_into().unwrap())
}

/// A sort order of occurrence `to`: by City, ascending.
fn by_city(to: u32) -> Vec<u8> {
    city(to, false)
}

fn city(to: u32, down: bool) -> Vec<u8> {
    let to = fmstore::tables::parse_key_number(&node(to)[0]).unwrap();
    let mut b = vec![0, 0, 0, 1];
    let e = fmstore::scripts::SortEntry::new(to, CITY, down);
    e.encode(&mut b).unwrap();
    b
}

/// What FileMaker leaves of occurrence `to`: the ids of the records found
/// (none when all show), whether they are sorted, the current one, and in
/// any case the last sort order and the table's change counter.
fn leave(file: &mut Vec<u8>, to: u32, found: &[u32], sorted: bool, current: u32) {
    let mut items = vec![
        (vec![vec![2]], vec![u8::from(sorted)]),
        (vec![vec![3]], fmp12::save::counter_value(current)),
        (vec![vec![10]], by_city(to)),
        (
            vec![vec![254], TABLE.to_vec()],
            counter(file).to_be_bytes().to_vec(),
        ),
    ];
    let found = found.iter().copied().collect();
    for (k, v) in fmstore::index::set_entries(&found) {
        items.push((vec![vec![5], k], v));
    }
    put(file, to, items);
}

fn open(file: &[u8]) -> App {
    let mut app = App::default();
    app.open("People".into(), file.to_vec());
    assert!(app.error.is_none() && !app.dirty);
    app
}

/// What occurrence `to` shows: its records in order, the current one
/// starred, and whether they are sorted.
fn shown(app: &mut App, to: u32) -> String {
    let o = Occ(to);
    let found = app.found(o).clone();
    let at = app.current.get(&o).copied().unwrap_or(0);
    let t = &app.doc.as_ref().unwrap().db.tables[0];
    let mut s = String::new();
    for (i, r) in found.iter().enumerate() {
        s += t.raw(*r, NAME).unwrap();
        s += if i == at { "* " } else { " " };
    }
    let sorted = app.sorted.get(&o) == Some(&true);
    s + if sorted { "sorted" } else { "unsorted" }
}

/// The same for People once `file` is opened.
fn opened(file: &[u8]) -> String {
    shown(&mut open(file), PEOPLE)
}

/// Found and sorted: the toolbar and the Sort Records dialog know it as
/// after a sort made here, and the order is kept after a commit.
#[test]
fn the_records_found_open_sorted_on_the_same_one() {
    let mut f = people();
    leave(&mut f, PEOPLE, &[2, 3, 5], true, 3);
    let mut app = open(&f);
    assert_eq!(shown(&mut app, PEOPLE), "P5 P3* P2 sorted");
    let mut h = harness_for(app);
    h.run_steps(3);
    let painted = crate::lay02_tests::painted(&h);
    for s in [
        format!("3 {}", toolbar::tx("Found")),
        format!("6 {} ({})", tr("Total"), tr("Sorted")),
    ] {
        assert!(painted.contains(&s), "{s}: {painted:?}");
    }
    let app = h.state_mut();
    app.open_sort(false);
    let order = app.m5.sort.take().unwrap().order;
    assert_eq!(order, [(CITY, SortOrder::Ascending)]);
    let db = &mut app.doc.as_mut().unwrap().db;
    let t = db.tables[0].id;
    db.set_values(t, 4, &[(CITY, "Z".into())]);
    app.keep_sort();
    assert_eq!(shown(app, PEOPLE), "P3* P2 P5 sorted");
}

/// The sort order stays in the file once unsorted: it is the dialog's only.
#[test]
fn an_unsorted_set_opens_unsorted() {
    let mut f = people();
    leave(&mut f, PEOPLE, &[2, 3, 6], false, 3);
    let mut app = open(&f);
    assert_eq!(shown(&mut app, PEOPLE), "P2 P3* P6 unsorted");
    app.open_sort(false);
    let order = app.m5.sort.unwrap().order;
    assert_eq!(order, [(CITY, SortOrder::Ascending)]);
}

/// The Sort Records dialog's two check boxes are the file's: blank records
/// last or first, and the order kept after a commit or not.
#[test]
fn the_sort_dialogs_check_boxes_open_as_they_were() {
    let blank = edited(&people(), |db| {
        db.set_values(db.tables[0].id, 1, &[(CITY, String::new())]);
    });
    for (boxes, want, after) in [
        (0, "P2 P6 P3* sorted", "P2 P3* P6 sorted"),
        (1, "P2 P6 P3* sorted", "P2 P6 P3* sorted"),
        (2, "P6 P3* P2 sorted", "P3* P6 P2 sorted"),
        (3, "P6 P3* P2 sorted", "P6 P3* P2 sorted"),
    ] {
        let mut f = blank.clone();
        leave(&mut f, PEOPLE, &[2, 3, 6], true, 3);
        let mut order = by_city(PEOPLE);
        order[1] = boxes;
        put(&mut f, PEOPLE, vec![(vec![vec![10]], order)]);
        let mut app = open(&f);
        assert_eq!(shown(&mut app, PEOPLE), want, "{boxes}");
        let db = &mut app.doc.as_mut().unwrap().db;
        db.set_values(db.tables[0].id, 5, &[(CITY, "Z".into())]);
        app.keep_sort();
        assert_eq!(shown(&mut app, PEOPLE), after, "{boxes}");
    }
}

/// Left "Semi-sorted" (a value changed since the sort, its order not kept),
/// the records are sorted again.
#[test]
fn a_semi_sorted_set_opens_sorted() {
    let mut f = people();
    leave(&mut f, PEOPLE, &[2, 3, 6], true, 3);
    put(&mut f, PEOPLE, vec![(vec![vec![2]], vec![2])]);
    assert_eq!(opened(&f), "P6 P3* P2 sorted");
}

#[test]
fn every_record_shows_when_none_was_left_out() {
    for (sorted, want) in [
        (true, "P6 P5 P4* P3 P2 P1 sorted"),
        (false, "P1 P2 P3 P4* P5 P6 unsorted"),
    ] {
        let mut f = people();
        leave(&mut f, PEOPLE, &[], sorted, 4);
        assert_eq!(opened(&f), want);
    }
    // No list at all.
    assert_eq!(opened(&people()), "P1* P2 P3 P4 P5 P6 unsorted");
}

/// BaseCraft changed a record since. It does not write the list, which would
/// be the same at each opening: every record shows, in the same order and on
/// the same current one, or the first if that was deleted.
#[test]
fn every_record_shows_once_one_changed() {
    let mut f = people();
    leave(&mut f, PEOPLE, &[2, 3, 6], true, 3);
    let list = |f: &[u8]| fmstore::tree::scan_under(f, &node(PEOPLE)).unwrap();
    let after = |change: &dyn Fn(&mut Database, u32)| {
        let g = edited(&f, |db| change(db, db.tables[0].id));
        assert_eq!(list(&f), list(&g));
        opened(&g)
    };
    let changed = after(&|db, t| db.set_values(t, 0, &[(CITY, "AA".into())]));
    assert_eq!(changed, "P6 P1 P5 P4 P3* P2 sorted");
    let added = after(&|db, _| add(db, "P7", "CC"));
    assert_eq!(added, "P6 P5 P4 P7 P3* P2 P1 sorted");
    let delete = |r| after(&|db, t| drop(db.delete_record(t, r)));
    assert_eq!(delete(5), "P5 P4 P3* P2 P1 sorted");
    assert_eq!(delete(2), "P6* P5 P4 P2 P1 sorted");
}

/// Nor is a record added since hidden where the list was one ahead of its
/// table, as in a file of FileMaker Pro 17.
#[test]
fn a_record_added_since_is_not_hidden() {
    let mut f = people();
    leave(&mut f, PEOPLE, &[2, 3], true, 3);
    let key = vec![vec![254], TABLE.to_vec()];
    let ahead = (counter(&f) + 1).to_be_bytes().to_vec();
    put(&mut f, PEOPLE, vec![(key, ahead)]);
    assert_eq!(opened(&f), "P3* P2 sorted");
    let g = edited(&f, |db| add(db, "P7", "CC"));
    assert_eq!(opened(&g), "P6 P5 P4 P7 P3* P2 P1 sorted");
}

/// A damaged list is as none.
#[test]
fn a_damaged_list_is_not_followed() {
    let cut = by_city(PEOPLE)[..12].to_vec();
    let two = [&[0, 0, 0, 2], &by_city(PEOPLE)[4..]].concat();
    for (key, value) in [
        // Records: no key number, not on a multiple of 32, not whole words.
        (vec![vec![5], vec![0x80]], vec![]),
        (vec![vec![5], vec![7]], vec![0, 0, 0, 1]),
        (vec![vec![5], vec![32]], vec![0, 0, 1]),
        // The sort order: cut, one entry short, no order at all.
        (vec![vec![10]], cut),
        (vec![vec![10]], two),
        (vec![vec![10]], vec![0xFF; 9]),
    ] {
        let mut f = people();
        leave(&mut f, PEOPLE, &[2, 3, 6], true, 3);
        put(&mut f, PEOPLE, vec![(key.clone(), value)]);
        assert_eq!(opened(&f), "P1* P2 P3 P4 P5 P6 unsorted", "{key:?}");
    }
    // Records that are not there: all.
    let mut f = people();
    leave(&mut f, PEOPLE, &[8, 9], false, 9);
    assert_eq!(opened(&f), "P1* P2 P3 P4 P5 P6 unsorted");
    // An unknown current record: the first; a sort by no field: none.
    let mut f = people();
    leave(&mut f, PEOPLE, &[2, 3, 6], true, 3);
    put(&mut f, PEOPLE, vec![(vec![vec![3]], vec![0xFF])]);
    let f = fmp12::File::from_bytes(f).unwrap();
    let mut ed = Editor::open(&f).unwrap();
    ed.delete_field(ed.table_id("People").unwrap(), CITY)
        .unwrap();
    assert_eq!(opened(&ed.finish().unwrap()), "P2* P3 P6 unsorted");
}

/// [`people`] with a second layout, Others: its id.
fn two_layouts() -> (Vec<u8>, u32) {
    let mut f = fmp12::File::from_bytes(people()).unwrap();
    let mut db = Database::load(&f).unwrap();
    let layout = db.edit_schema(&mut f, |ed| ed.new_layout(OTHERS, "Others"));
    (f.bytes().to_vec(), layout.unwrap())
}

/// Each occurrence has its own list; the layout File Options name opens,
/// and the file's opening script finds the records there.
#[test]
fn each_occurrence_opens_on_its_own_list() {
    use fmstore::file_options::{FileOptions, write_file_options};
    let (mut f, others) = two_layouts();
    let o = FileOptions {
        open_layout: Some(others),
        on_first_window_open: Some(90),
        ..FileOptions::default()
    };
    write_file_options(&mut f, &o, Default::default()).unwrap();
    leave(&mut f, PEOPLE, &[2, 3, 6], true, 3);
    leave(&mut f, OTHERS, &[1, 5, 6], false, 5);
    let mut app = open(&f);
    assert_eq!(shown(&mut app, PEOPLE), "P6 P3* P2 sorted");
    assert_eq!(shown(&mut app, OTHERS), "P1 P5* P6 unsorted");
    let seen = "Get ( FoundCount ) & \" \" & Get ( RecordID )";
    crate::trigger_tests::script(&mut app, 90, "seen", seen, None);
    let mut h = harness_for(app);
    h.run_steps(4);
    assert_eq!(crate::trigger_tests::global(&h, "$$seen"), "3 5");
    // Both are left as they were by the script.
    assert_eq!(shown(h.state_mut(), PEOPLE), "P6 P3* P2 sorted");
    assert_eq!(shown(h.state_mut(), OTHERS), "P1 P5* P6 unsorted");
}

/// Records found there before a window showed it stay found.
#[test]
fn a_list_replaces_no_found_set() {
    let (mut f, _) = two_layouts();
    leave(&mut f, OTHERS, &[1, 2, 5], true, 2);
    let mut app = open(&f);
    app.found.insert(Occ(OTHERS), vec![3]);
    assert_eq!(shown(&mut app, OTHERS), "P4* unsorted");
}

/// An occurrence is sorted once a window shows it, not while the file opens,
/// which would be slow in a large one: what changed before counts.
#[test]
fn a_list_waits_for_its_layout() {
    let (mut f, _) = two_layouts();
    leave(&mut f, PEOPLE, &[2, 3, 6], true, 3);
    leave(&mut f, OTHERS, &[1, 2, 5], true, 5);
    let mut h = harness_for(open(&f));
    h.run_steps(3);
    let app = h.state_mut();
    let t = app.table().unwrap();
    // P5 was the first, by its city B.
    let db = &mut app.doc.as_mut().unwrap().db;
    db.set_values(t, 4, &[(CITY, "Z".into())]);
    app.delete_records(&[0]);
    app.go_to_layout(1);
    assert_eq!(shown(app, OTHERS), "P2 P5* sorted");
    app.go_to_layout(0);
    assert_eq!(shown(app, PEOPLE), "P6 P3* P2 sorted");
}

/// A script that goes there first finds the same, and leaves it so, with
/// the order's direction.
#[test]
fn a_script_goes_to_a_list() {
    use fmp12::scripts::{LayoutDest, Step, StepParams, id};
    let (mut f, others) = two_layouts();
    leave(&mut f, OTHERS, &[1, 2, 5], true, 2);
    put(&mut f, OTHERS, vec![(vec![vec![10]], city(OTHERS, true))]);
    let mut app = open(&f);
    let seen = "Get ( FoundCount ) & \" \" & Get ( RecordNumber ) & \" \" & Get ( SortState )";
    crate::trigger_tests::script(&mut app, 90, "seen", seen, None);
    let home = app.doc.as_ref().unwrap().layouts[0].id;
    let go = |l| {
        let mut s = Step::new(id::GO_TO_LAYOUT);
        s.params = StepParams::GoToLayout {
            dest: LayoutDest::Layout(l),
            animation: 0,
        };
        s
    };
    let scripts = &mut app.engine.as_mut().unwrap().scripts;
    let steps = &mut scripts.iter_mut().find(|s| s.id == 90).unwrap().steps;
    steps.insert(0, go(others));
    steps.push(go(home));
    app.pending_script = Some(90);
    let mut h = harness_for(app);
    h.run_steps(4);
    assert_eq!(crate::trigger_tests::global(&h, "$$seen"), "3 2 1");
    let app = h.state_mut();
    assert_eq!(app.layout, 0);
    assert_eq!(shown(app, OTHERS), "P1 P2* P5 sorted");
    let down = [SortKey::new(OTHERS, CITY, SortOrder::Descending)];
    let by = engine::SortedBy::all(OTHERS, &down);
    assert_eq!(app.sort_of(Occ(OTHERS)), by);
}

/// Each window finds it the first time it goes there.
#[test]
fn each_window_goes_to_a_list() {
    let (mut f, _) = two_layouts();
    leave(&mut f, OTHERS, &[1, 2, 5], true, 2);
    let mut h = harness_for(open(&f));
    h.run_steps(3);
    let first = h.state().front_name();
    h.state_mut().new_window();
    h.run_steps(4);
    assert_ne!(h.state().front_name(), first);
    for all in ["P1 P2* P3 P4 P5 P6 unsorted"; 2] {
        h.state_mut().go_to_layout(1);
        h.run_steps(3);
        assert_eq!(shown(h.state_mut(), OTHERS), "P5 P2* P1 sorted");
        h.state_mut().show_all();
        assert_eq!(shown(h.state_mut(), OTHERS), all);
        h.state_mut().select_window(&first);
        h.run_steps(3);
    }
}

/// An account that may not see City learns nothing of its order.
#[test]
fn a_hidden_field_does_not_sort() {
    let mut f = people();
    leave(&mut f, PEOPLE, &[2, 3, 6], true, 3);
    let mut app = open(&f);
    let t = app.doc.as_ref().unwrap().db.tables[0].id;
    restrict(&mut app, |s| {
        let a = s.tables.entry(t).or_default();
        a.fields.insert(CITY, fmp12::security::NO_ACCESS);
    });
    let d = app.doc.take().unwrap();
    app.opened("People".into(), d.db, d.file);
    assert!(shown(&mut app, PEOPLE).starts_with("P2 P3* P6 "));
}

/// An occurrence given another table loses its list, which is of the
/// former one; renamed, it keeps it.
#[test]
fn another_table_drops_the_list() {
    let mut f = people();
    leave(&mut f, OTHERS, &[2, 6], true, 2);
    let f = fmp12::File::from_bytes(f).unwrap();
    let list = |table: Option<&str>| {
        let mut ed = Editor::open(&f).unwrap();
        let (other, ..) = ed.add_table("Other").unwrap();
        let t = table.map_or(other, |n| ed.table_id(n).unwrap());
        ed.set_occurrence_table(OTHERS, t, "Again").unwrap();
        fmstore::tree::scan_under(&ed.finish().unwrap(), &node(OTHERS)[..2]).unwrap()
    };
    assert!(!list(Some("People")).is_empty());
    assert_eq!(list(None), []);
    // Nor does a window that had not shown it yet follow it.
    let mut app = open(f.bytes());
    app.open_manage_database();
    let mut dlg = app.manage_db.take().unwrap();
    dlg.edit(|ed| {
        let (other, ..) = ed.add_table("Other")?;
        ed.set_occurrence_table(OTHERS, other, "Again")
    })
    .unwrap();
    app.commit_manage_database(&dlg).unwrap();
    assert_eq!(shown(&mut app, OTHERS), "unsorted");
    assert!(app.kept_sorts.is_empty());
}

/// `file` on disk, in a folder of its own, and opened.
fn on_disk(test: &str, file: &[u8]) -> (std::path::PathBuf, App) {
    let dir = format!("bc_last_found_{test}_{}", std::process::id());
    let dir = std::env::temp_dir().join(dir);
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("People.fmp12");
    std::fs::write(&p, file).unwrap();
    (p.clone(), open_path(&p))
}

fn open_path(p: &std::path::Path) -> App {
    let mut app = App::default();
    app.open_path(p);
    assert!(app.error.is_none() && !app.dirty);
    app
}

/// A change that the file is written for: P6 is now called Q6.
fn change(app: &mut App) {
    let db = &mut app.doc.as_mut().unwrap().db;
    let t = db.tables[0].id;
    db.set_values(t, 5, &[(NAME, "Q6".into())]);
    app.dirty = true;
}

/// The window goes to Others and finds P2, P4 and P5 there, on P4.
fn find_others(app: &mut App) {
    app.go_to_layout(1);
    app.found.insert(Occ(OTHERS), vec![1, 3, 4]);
    app.current.insert(Occ(OTHERS), 1);
}

/// The file closes; BaseCraft quits; a Mac's Quit, which ends it at once
/// when all is saved.
const CLOSE: [fn(&mut App); 3] = [
    App::close_file,
    |a| {
        assert!(a.quit());
        eframe::App::on_exit(a);
    },
    |a| {
        a.flush();
        assert!(!a.dirty);
        eframe::App::on_exit(a);
    },
];

/// A file changed here opens on the layout it was left on, on the records
/// found there and the same one of them.
#[test]
fn a_changed_file_opens_where_it_was_left() {
    let (f, _) = two_layouts();
    for close in CLOSE {
        let (p, mut app) = on_disk("left", &f);
        assert_eq!(shown(&mut app, PEOPLE), "P1* P2 P3 P4 P5 P6 unsorted");
        app.current.insert(Occ(PEOPLE), 2);
        find_others(&mut app);
        change(&mut app);
        close(&mut app);
        drop(app);
        let mut app = open_path(&p);
        assert_eq!(app.layout, 1);
        assert_eq!(shown(&mut app, OTHERS), "P2 P4* P5 unsorted");
        assert_eq!(shown(&mut app, PEOPLE), "P1 P2 P3* P4 P5 Q6 unsorted");
    }
}

/// One that was only looked at stays as it was, to the byte.
#[test]
fn a_file_only_looked_at_stays_as_it_was() {
    let (f, _) = two_layouts();
    for close in CLOSE {
        let (p, mut app) = on_disk("seen", &f);
        find_others(&mut app);
        close(&mut app);
        drop(app);
        assert!(std::fs::read(&p).unwrap() == f);
    }
}

/// With a change not saved nothing is kept: the list would name a record
/// that the file does not hold.
#[test]
fn a_record_not_saved_is_in_no_list() {
    let (f, _) = two_layouts();
    let (p, mut app) = on_disk("unsaved", &f);
    change(&mut app);
    app.flush();
    assert!(!app.dirty);
    find_others(&mut app);
    let db = &mut app.doc.as_mut().unwrap().db;
    db.new_record(db.tables[0].id);
    app.dirty = true;
    eframe::App::on_exit(&mut app);
    drop(app);
    let mut app = open_path(&p);
    assert_eq!(app.layout, 0);
    assert_eq!(shown(&mut app, PEOPLE), "P1* P2 P3 P4 P5 Q6 unsorted");
}

/// `file`, its records 2, 3 and 5 left `sorted` by City and on 3, as it is
/// after a change that closing it here wrote.
fn closed(file: &[u8], sorted: bool, boxes: u8, change: fn(&mut App)) -> Vec<u8> {
    let mut f = file.to_vec();
    leave(&mut f, PEOPLE, &[2, 3, 5], sorted, 3);
    let mut order = by_city(PEOPLE);
    order[1] = boxes;
    // (With the place of a record not found any more.)
    let gone = vec![vec![8], vec![1], vec![1, 2], vec![6]];
    put(
        &mut f,
        PEOPLE,
        vec![(vec![vec![10]], order), (gone, vec![])],
    );
    // (Tests that run at the same time each have a folder.)
    let test = format!("list_{:?}", std::thread::current().id());
    let (p, mut app) = on_disk(&test, &f);
    let want = ["P2 P3* P5 unsorted", "P5 P3* P2 sorted"][usize::from(sorted)];
    assert_eq!(shown(&mut app, PEOPLE), want);
    change(&mut app);
    app.close_file();
    std::fs::read(&p).unwrap()
}

/// The list is the one FileMaker writes, with the order of sorted records
/// and, in any case, the last sort order; nothing stays of the one before.
#[test]
fn the_list_is_written_as_filemaker_does() {
    for (sorted, want) in [(false, "P2 P3* P5 unsorted"), (true, "P5 P3* P2 sorted")] {
        let now = closed(&people(), sorted, 0, change);
        assert_eq!(opened(&now), want);

        // (A new file comes with FileMaker's list of every record.)
        let mut like = people();
        let list = |f: &[u8]| fmstore::tree::scan_under(f, &node(PEOPLE)).unwrap();
        let old = list(&like).into_iter().map(|(k, _)| (k, None)).collect();
        fmstore::update::commit(&mut like, &old, Default::default()).unwrap();
        let mut items = vec![
            (vec![vec![3]], fmp12::save::counter_value(3)),
            (vec![vec![10]], by_city(PEOPLE)),
            (vec![vec![240]], vec![0; 4]),
            (
                vec![vec![254], TABLE.to_vec()],
                counter(&now).to_be_bytes().to_vec(),
            ),
        ];
        for (k, v) in fmstore::index::set_entries(&[2, 3, 5].into()) {
            items.push((vec![vec![5], k], v));
        }
        if sorted {
            items.push((vec![vec![2]], vec![1]));
            items.push((vec![vec![8], vec![0]], vec![0, 0, 0, 0, 0, 0, 0, 3]));
            // The keys of B, D and E.
            for (weight, id) in [([0x12, 0x25], 5), ([0x12, 0x50], 3), ([0x12, 0x6B], 2)] {
                let key = [&[1], &weight[..], &[0, 0]].concat();
                items.push((vec![vec![8], vec![1], key, vec![id]], vec![]));
            }
        }
        put(&mut like, PEOPLE, items);
        assert_eq!(list(&now), list(&like));
    }
}

/// A sort made by a script is kept as well.
#[test]
fn a_scripts_sort_is_kept() {
    let (p, app) = on_disk("script", &people());
    let mut h = harness_for(app);
    crate::sort_tests::script_sort(&mut h, PEOPLE, CITY, SortOrder::Ascending, false);
    change(h.state_mut());
    h.state_mut().close_file();
    drop(h);
    let mut app = open_path(&p);
    assert!(shown(&mut app, PEOPLE).ends_with(" sorted"));
    assert_eq!(app.found[&Occ(PEOPLE)], [5, 4, 3, 2, 1, 0]);
}

/// Without an order that holds, or whose keys are known, they open unsorted.
#[test]
fn an_order_that_does_not_hold_is_not_written() {
    use engine::fmfind::Language::Hungarian;
    // "Keep records in sorted order" is off, and P5 moved to the city Z.
    let moved = |app: &mut App| {
        let db = &mut app.doc.as_mut().unwrap().db;
        db.set_values(db.tables[0].id, 4, &[(CITY, "Z".into())]);
        app.dirty = true;
        app.stale_sorts.insert(Occ(PEOPLE));
        app.keep_sorts();
        assert_eq!(shown(app, PEOPLE), "P5 P3* P2 sorted");
    };
    let now = closed(&people(), true, 1, moved);
    assert_eq!(opened(&now), "P2 P3* P5 unsorted");
    // The keys of a sort in Hungarian are not known.
    let now = closed(&people_in(Hungarian), true, 0, change);
    assert_eq!(opened(&now), "P2 P3* P5 unsorted");
}

/// The layout named by File Options' "Switch to layout" still opens.
#[test]
fn the_layout_to_switch_to_still_opens() {
    use fmstore::file_options::{read_file_options, write_file_options};
    let (mut f, _) = two_layouts();
    let first = open(&f).doc.unwrap().layouts[0].id;
    let mut o = read_file_options(&f).unwrap().unwrap_or_default();
    o.flags.switch_layout = true;
    o.open_layout = Some(first);
    write_file_options(&mut f, &o, Default::default()).unwrap();
    let (p, mut app) = on_disk("switch", &f);
    find_others(&mut app);
    change(&mut app);
    app.close_file();
    let mut app = open_path(&p);
    assert_eq!(app.layout, 0);
    assert_eq!(shown(&mut app, OTHERS), "P2 P4* P5 unsorted");
}

/// Not kept for an account that may not change the layout.
#[test]
fn an_account_that_may_not_change_the_layout_leaves_no_trace() {
    let (f, _) = two_layouts();
    let (p, mut app) = on_disk("account", &f);
    find_others(&mut app);
    change(&mut app);
    app.flush();
    let was = std::fs::read(&p).unwrap();
    restrict(&mut app, |_| {});
    app.close_file();
    assert!(
        fmstore::tree::scan_under(&was, &node(OTHERS))
            .unwrap()
            .is_empty()
    );
    let mut app = open_path(&p);
    assert_eq!(app.layout, 0);
    assert_eq!(shown(&mut app, OTHERS), "P1* P2 P3 P4 P5 Q6 unsorted");
}

/// Of several windows, the one in front counts.
#[test]
fn the_front_window_is_kept() {
    let (f, _) = two_layouts();
    let (p, app) = on_disk("front", &f);
    let mut h = harness_for(app);
    h.run_steps(3);
    h.state_mut().new_window();
    h.run_steps(3);
    find_others(h.state_mut());
    change(h.state_mut());
    h.run_steps(3);
    h.state_mut().close_file();
    drop(h);
    let mut app = open_path(&p);
    assert_eq!(app.layout, 1);
    assert_eq!(shown(&mut app, OTHERS), "P2 P4* P5 unsorted");
}
