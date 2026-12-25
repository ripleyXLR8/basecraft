//! Working from the keyboard in Form view, List view and portals: where
//! the typing goes, what leaving a record does, sorts that last, Revert.
//! A Bills file (Id, Nom, Ville, Ne) with Lines (BillId, Item, Qty, Ser)
//! made with the schema editor, then used through clicks and keys only.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui::accesskit::Role;
use egui::{Key, Modifiers as M};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use fmp12::layouts::{Bounds, Layout, LayoutObject, field_flags as ff, kind as K, portal_flags};
use fmp12::schema::DataType;
use fmp12::schema_edit::{FieldSpec, RelationshipSpec};

use super::*;
use crate::journey_tests::press;
use crate::ui_tests::harness_for;

/// `n` bills named B1…Bn (Ville Vn…V1), the first with `lines` lines
/// L1… of quantity 1…; the Bills layout with its fields (objects 100 to
/// 102) over a portal (110) of `rows` rows on Item and Qty (111, 112).
fn bills(n: usize, lines: usize, rows: u32) -> App {
    use fmstore::{fields as sf, options::Options, update};
    let mut file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("Bills").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let b = db.tables[0].id;
    let l = db.add_table(&mut file, "Lines").unwrap();
    let mut add = |db: &mut Database, t, n: &str, ty| {
        db.add_field(&mut file, t, &FieldSpec::new(n, ty)).unwrap()
    };
    let id = add(&mut db, b, "Id", DataType::Number);
    let nom = add(&mut db, b, "Nom", DataType::Text);
    let ville = add(&mut db, b, "Ville", DataType::Text);
    add(&mut db, b, "Ne", DataType::Date);
    add(&mut db, b, "Quand", DataType::Timestamp);
    for n in ["F1", "F2", "F3", "F4"] {
        add(&mut db, b, n, DataType::Text);
    }
    let bid = add(&mut db, l, "BillId", DataType::Number);
    let mut item = FieldSpec::new("Item", DataType::Text);
    item.validation.max_chars = Some(5);
    item.validation.allow_override = false;
    let item = db.add_field(&mut file, l, &item).unwrap();
    let qty = FieldSpec::new("Qty", DataType::Number);
    let qty = db.add_field(&mut file, l, &qty).unwrap();
    let quand = FieldSpec::new("Quand", DataType::Timestamp);
    db.add_field(&mut file, l, &quand).unwrap();
    // A serial given on commit has no Manage Database option yet.
    let mut spec = sf::NewField::standard(sf::DataType::Number);
    spec.options = Options::PLAIN
        .with_serial_on_commit(true)
        .with_serial_increment(1);
    spec.side.next_serial = Some("7".into());
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    let mut bytes = db.save(&file).unwrap();
    sf::create_field(&mut bytes, l, "Ser", &spec, who, update::Layout::default()).unwrap();
    let mut file = fmp12::File::from_bytes(bytes).unwrap();
    let mut db = Database::load(&file).unwrap();
    let to = |db: &Database, n: &str| db.occurrences.iter().find(|o| o.name == n).unwrap().id;
    let (bto, lto) = (to(&db, "Bills"), to(&db, "Lines"));
    let mut rel = RelationshipSpec::equal(bto, id, lto, bid);
    rel.right_options.create = true;
    db.add_relationship(&mut file, &rel).unwrap();
    for i in 1..=n {
        let r = db.new_record(b).unwrap();
        let v = [
            (id, i.to_string()),
            (nom, format!("B{i}")),
            (ville, format!("V{}", n + 1 - i)),
        ];
        db.set_values(b, r, &v);
    }
    for i in 1..=lines {
        let r = db.new_record(l).unwrap();
        let v = [
            (bid, "1".into()),
            (item, format!("L{i}")),
            (qty, i.to_string()),
        ];
        db.set_values(l, r, &v);
    }
    let mut app = App::default();
    app.open("Bills".into(), db.save(&file).unwrap());
    // (a new file is French: the English form)
    app.doc.as_mut().unwrap().db.locale = fmp12::schema::Locale::default();
    let d = app.doc.as_mut().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "Bills").unwrap();
    let ids = |t: u32| {
        let t = d.db.table(t).unwrap();
        ["Nom", "Ville", "Ne", "Quand", "Item", "Qty"].map(|n| t.field_by_name(n).map(|f| f.id))
    };
    let ([nom, ville, ne, quand, ..], [.., item, qty]) = (ids(b), ids(l));
    let lay = &mut d.layouts[app.layout];
    lay.objects.clear();
    let body = lay.parts.iter_mut().find(|p| p.kind == 4).unwrap();
    body.height = 200.0;
    let top = body.top;
    let field = |o: u64, to: u32, f: Option<u32>, y: f64, x: f64, parent| LayoutObject {
        id: o,
        kind: K::FIELD,
        bounds: Bounds {
            top: y,
            left: x,
            bottom: y + 22.0,
            right: x + 120.0,
        },
        field: Some((0x104000 | u64::from(to), u64::from(f.unwrap()), 1)),
        field_flags: ff::FO_DEFAULT,
        parent,
        ..Default::default()
    };
    lay.objects = vec![
        field(100, bto, nom, top + 10.0, 10.0, None),
        field(101, bto, ville, top + 10.0, 140.0, None),
        field(102, bto, ne, top + 10.0, 270.0, None),
        field(103, bto, quand, top + 10.0, 400.0, None),
        LayoutObject {
            id: 110,
            kind: K::PORTAL,
            bounds: Bounds {
                top: top + 50.0,
                left: 10.0,
                bottom: top + 50.0 + 30.0 * f64::from(rows),
                right: 310.0,
            },
            portal: Some((u64::from(lto), rows, 1)),
            portal_flags: portal_flags::NEW,
            ..Default::default()
        },
        field(111, lto, item, 4.0, 4.0, Some(110)),
        field(112, lto, qty, 4.0, 140.0, Some(110)),
    ];
    lay.tab_order = vec![100, 101, 102, 103, 111, 112];
    app
}

/// The layout without its portal, its body 40 pt high (List view).
fn no_portal(mut app: App) -> App {
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    l.objects.retain(|o| o.id < 110);
    l.tab_order.retain(|o| *o < 110);
    l.parts.iter_mut().find(|p| p.kind == 4).unwrap().height = 40.0;
    app
}

fn run(app: App) -> Harness<'static, App> {
    prefs::set(prefs::Prefs {
        french: Some(false),
        ..Default::default()
    });
    calc::functions::set_use_system_formats(false);
    let mut h = harness_for(app);
    h.run_steps(3);
    h
}

fn ctrl(h: &mut Harness<'_, App>, k: Key) {
    h.key_press_modifiers(M::COMMAND, k);
    h.run_steps(4);
}

fn key(h: &mut Harness<'_, App>, k: Key) {
    h.key_press(k);
    h.run_steps(4);
}

fn typed(h: &mut Harness<'_, App>, s: &str) {
    h.event(egui::Event::Text(s.into()));
    h.run_steps(3);
}

/// The whole text of the entered field replaced.
fn retype(h: &mut Harness<'_, App>, s: &str) {
    h.key_press_modifiers(M::COMMAND, Key::A);
    h.run_steps(1);
    typed(h, s);
}

fn layout<'a>(h: &'a Harness<'_, App>) -> &'a Layout {
    let a = h.state();
    &a.doc.as_ref().unwrap().layouts[a.layout]
}

/// A click on object `id`: in List view's row `row`, or a portal's.
fn enter(h: &mut Harness<'_, App>, id: u64, row: usize) {
    let l = layout(h);
    let o = l.objects.iter().find(|o| o.id == id).unwrap();
    let b = l.absolute(o);
    let step = match o.parent.and_then(|p| l.objects.iter().find(|x| x.id == p)) {
        Some(p) => (p.bounds.bottom - p.bounds.top) / p.portal.unwrap().1 as f64,
        None => l.parts.iter().find(|p| p.kind == 4).unwrap().height,
    };
    let origin: egui::Pos2 = h
        .ctx
        .data(|d| d.get_temp(egui::Id::NULL.with("bc_browse_origin")))
        .unwrap();
    let y = (b.top + b.bottom) / 2.0 + step * row as f64;
    let at = origin + egui::vec2(b.left as f32 + 30.0, y as f32);
    press(h, at);
    h.run_steps(3);
}

/// Values of `field` in `table`, in creation order, as stored.
fn values(h: &Harness<'_, App>, table: &str, field: &str) -> Vec<String> {
    let db = &h.state().doc.as_ref().unwrap().db;
    let t = db.tables.iter().find(|t| t.name == table).unwrap();
    let f = t.field_by_name(field).unwrap().id;
    let raw = |r| t.raw(r, f).cloned().unwrap_or_default();
    (0..t.records.len()).map(raw).collect()
}

/// `Nom` of the found set, in its order, and of the current record.
fn shown(h: &mut Harness<'_, App>) -> (Vec<String>, String) {
    let all = values(h, "Bills", "Nom");
    let a = h.state_mut();
    let t = a.table().unwrap();
    let found = a.found(t).iter().map(|r| all[*r].clone()).collect();
    let cur = a.current_record().map(|r| all[r].clone());
    (found, cur.unwrap_or_default())
}

fn sees(h: &Harness<'_, App>, s: &str) -> bool {
    h.query_all_by_label_contains(s).next().is_some()
}

/// Records › Sort Records… on `field`, the options as they are.
fn sort(h: &mut Harness<'_, App>, field: &str) {
    sort_with(h, field, None);
}

/// The same, a check box of the dialog clicked.
fn sort_with(h: &mut Harness<'_, App>, field: &str, check: Option<&'static str>) {
    ctrl(h, Key::S);
    if let Some(c) = check {
        h.get_by_label(browse::t(c)).click();
        h.run_steps(2);
    }
    h.get_by_label(browse::t("Clear All")).click();
    h.run_steps(2);
    let at = h.query_all_by_label(field).last().unwrap().rect().center();
    press(h, at);
    h.get_by_label(browse::t("Move")).click();
    h.run_steps(2);
    let b = h.query_all_by_label(browse::t("Sort")).last().unwrap();
    b.click();
    h.run_steps(4);
}

/// A menu item: its menu, then the item whose label starts with `item`.
fn menu(h: &mut Harness<'_, App>, top: &str, item: &str) {
    h.get_by_label(top).click();
    h.run_steps(2);
    h.get_by_label_contains(item).click();
    h.run_steps(4);
}

/// Tab in List view's third row goes to that row's next field.
#[test]
fn list_view_tab_stays_in_its_record() {
    let mut h = run(no_portal(bills(4, 0, 1)));
    h.state_mut().set_view(View::List);
    h.run_steps(3);
    enter(&mut h, 100, 2);
    assert_eq!(shown(&mut h).1, "B3");
    key(&mut h, Key::Tab);
    retype(&mut h, "Nice");
    assert_eq!(values(&h, "Bills", "Ville"), ["V4", "V3", "Nice", "V1"]);
    // Shift+Tab too, back to Nom.
    h.key_press_modifiers(M::SHIFT, Key::Tab);
    h.run_steps(4);
    retype(&mut h, "Third");
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B2", "Third", "B4"]);
    assert_eq!(h.state().editing.map(|e| e.1), Some(2));
}

/// Ctrl+N in List view: the typing goes into the new record.
#[test]
fn list_view_new_record_takes_the_typing() {
    let mut h = run(no_portal(bills(3, 0, 1)));
    h.state_mut().set_view(View::List);
    h.run_steps(3);
    ctrl(&mut h, Key::N);
    typed(&mut h, "New");
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B2", "B3", "New"]);
    // Duplicating leaves the first record alone too.
    key(&mut h, Key::Tab);
    typed(&mut h, "Here");
    assert_eq!(values(&h, "Bills", "Ville"), ["V3", "V2", "V1", "Here"]);
}

/// Tab in a portal's third row goes to that row's next field; past the
/// row's last field, to the layout's first.
#[test]
fn portal_tab_stays_in_its_row() {
    let mut h = run(bills(2, 3, 3));
    enter(&mut h, 111, 2);
    retype(&mut h, "Pen");
    key(&mut h, Key::Tab);
    retype(&mut h, "30");
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2", "Pen"]);
    assert_eq!(values(&h, "Lines", "Qty"), ["1", "2", "30"]);
    key(&mut h, Key::Tab);
    retype(&mut h, "Top");
    assert_eq!(values(&h, "Bills", "Nom"), ["Top", "B2"]);
}

/// Tab passes the fields that cannot be entered: in a panel behind, view
/// only.
#[test]
fn tab_passes_fields_out_of_reach() {
    let mut app = bills(2, 0, 1);
    let li = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[li];
    let object = |id, kind, parent| LayoutObject {
        id,
        kind,
        parent,
        ..Default::default()
    };
    l.objects.extend([
        object(200, K::TAB_CONTROL, None),
        object(201, K::TAB_PANEL, Some(200)),
        object(202, K::TAB_PANEL, Some(200)),
    ]);
    for o in &mut l.objects {
        match o.id {
            101 => o.parent = Some(202),
            102 => {
                let view = fmstore::layouts::FieldEntry::ViewOnly;
                o.field_flags = view.store(o.field_flags, false);
            }
            _ => {}
        }
    }
    let mut h = run(app);
    enter(&mut h, 100, 0);
    key(&mut h, Key::Tab);
    typed(&mut h, "1/31/2024 10:00 AM");
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Bills", "Quand")[0], "1/31/2024 10:00 AM");
    assert_eq!(values(&h, "Bills", "Ville"), ["V2", "V1"]);
}

/// A shortcut that leaves the record ends the field first, as Tab does:
/// a date is read, a refused one keeps the field and shows its alert.
#[test]
fn shortcuts_end_the_field_being_typed() {
    // System formats: the text typed is only in the editor until then.
    let mut h = run(bills(2, 0, 1));
    calc::functions::set_use_system_formats(true);
    for (k, left) in [(Key::ArrowDown, "B2"), (Key::N, ""), (Key::D, "B1")] {
        while shown(&mut h).1 != "B1" {
            ctrl(&mut h, Key::ArrowUp);
        }
        enter(&mut h, 102, 0);
        let day = if k == Key::N {
            "15/01/2020"
        } else {
            "16/02/2021"
        };
        retype(&mut h, day);
        ctrl(&mut h, k);
        let want = if k == Key::N {
            "1/15/2020"
        } else {
            "2/16/2021"
        };
        assert_eq!(values(&h, "Bills", "Ne")[0], want, "{k:?}");
        assert_eq!(shown(&mut h).1, left, "{k:?} still does its work");
    }
    calc::functions::set_use_system_formats(false);
}

/// The same with a timestamp refused (no time, LAY-03 §2.11.2): the
/// record is not left, and the alert is in the interface's language.
#[test]
fn shortcuts_do_not_leave_a_refused_entry() {
    let mut h = run(bills(2, 0, 1));
    enter(&mut h, 103, 0);
    retype(&mut h, "1/31/2024");
    ctrl(&mut h, Key::N);
    assert_eq!(values(&h, "Bills", "Nom").len(), 2, "no new record");
    assert!(h.query_by_label(tr("Revert Field")).is_some(), "the alert");
    assert!(sees(&h, "must be a valid timestamp"));
    h.get_by_label(tr("Revert Field")).click();
    h.run_steps(4);
    assert_eq!(values(&h, "Bills", "Quand")[0], "");
    // Nothing is left waiting: the next key does only its own work.
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(shown(&mut h).1, "B2");
    assert_eq!(values(&h, "Bills", "Nom").len(), 2);
}

/// FND-04 §2.1, §2.8: a sort keeps the current record; a changed key
/// moves it to its place, still current; a new record waits for its
/// commit.
#[test]
fn sorting_keeps_the_current_record() {
    let mut h = run(bills(4, 0, 1));
    ctrl(&mut h, Key::ArrowDown);
    sort(&mut h, "Ville");
    let v = |s: &str| s.split(' ').map(str::to_string).collect::<Vec<_>>();
    assert_eq!(shown(&mut h), (v("B4 B3 B2 B1"), "B2".into()));
    enter(&mut h, 101, 0);
    retype(&mut h, "V9");
    ctrl(&mut h, Key::ArrowUp);
    assert_eq!(shown(&mut h).0, v("B4 B3 B1 B2"), "moved at its commit");
    assert_eq!(shown(&mut h).1, "B1", "then the record before it");
    // Edited, then a new record: the typing goes into the new one.
    enter(&mut h, 101, 0);
    retype(&mut h, "V0");
    ctrl(&mut h, Key::N);
    typed(&mut h, "New");
    assert_eq!(shown(&mut h).1, "New");
    key(&mut h, Key::Tab);
    typed(&mut h, "V2");
    ctrl(&mut h, Key::ArrowUp);
    assert_eq!(shown(&mut h).0, v("B1 B4 B3 New B2"), "at its place");
}

/// FND-04 §2.8: Show All, a find and another table's layout are not
/// sorted by the sort kept.
#[test]
fn a_kept_sort_ends_with_its_found_set() {
    let mut h = run(bills(3, 2, 2));
    sort(&mut h, "Ville");
    assert_eq!(shown(&mut h).0, ["B3", "B2", "B1"]);
    ctrl(&mut h, Key::J);
    enter(&mut h, 100, 0);
    let was = shown(&mut h).1;
    retype(&mut h, "Changed");
    ctrl(&mut h, Key::ArrowUp);
    assert_ne!(was, "Changed");
    assert_eq!(values(&h, "Bills", "Nom").len(), 3);
    let f = shown(&mut h).0;
    assert_eq!(f, values(&h, "Bills", "Nom"), "creation order");
    // Sorted again, a find: its found set is in creation order.
    sort(&mut h, "Ville");
    ctrl(&mut h, Key::F);
    enter(&mut h, 101, 0);
    typed(&mut h, "V");
    key(&mut h, Key::Enter);
    enter(&mut h, 100, 0);
    retype(&mut h, "Again");
    ctrl(&mut h, Key::ArrowDown);
    let f = shown(&mut h).0;
    assert_eq!(f, values(&h, "Bills", "Nom"), "a find's order");
}

fn wheel(h: &mut Harness<'_, App>, at: egui::Pos2, dy: f32) {
    h.event(egui::Event::PointerMoved(at));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, dy),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: M::NONE,
    });
    h.run_steps(8);
}

/// A portal with a scroll bar reaches every related record and its
/// creation row.
#[test]
fn portal_scrolls_to_its_last_row() {
    let mut app = bills(2, 4, 2);
    let li = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[li];
    l.objects
        .iter_mut()
        .find(|o| o.id == 110)
        .unwrap()
        .portal_flags = portal_flags::SCROLL_BAR;
    let mut h = run(app);
    enter(&mut h, 111, 0);
    key(&mut h, Key::Tab);
    let at = h
        .get_all_by_role(Role::TextInput)
        .find(|n| n.accesskit_node().is_focused());
    let at = at.unwrap().rect().center();
    wheel(&mut h, at, -400.0);
    enter(&mut h, 111, 1);
    typed(&mut h, "Fifth");
    assert_eq!(
        values(&h, "Lines", "Item"),
        ["L1", "L2", "L3", "L4", "Fifth"]
    );
    assert_eq!(values(&h, "Lines", "BillId")[4], "1");
    enter(&mut h, 111, 0);
    // Another record, then back: the first rows again.
    ctrl(&mut h, Key::ArrowDown);
    ctrl(&mut h, Key::ArrowUp);
    enter(&mut h, 111, 0);
    retype(&mut h, "First");
    assert_eq!(values(&h, "Lines", "Item")[0], "First");
}

/// SCR-14 §2, REC-06 §2.1: Revert on a new record removes it.
#[test]
fn revert_removes_a_new_record() {
    let mut h = run(bills(2, 0, 1));
    ctrl(&mut h, Key::N);
    // Nothing typed yet.
    menu(&mut h, tr("Records"), "Revert Record");
    h.get_by_label("Revert").click();
    h.run_steps(3);
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B2"]);
    ctrl(&mut h, Key::N);
    typed(&mut h, "Oops");
    menu(&mut h, tr("Records"), "Revert Record");
    h.get_by_label("Revert").click();
    h.run_steps(3);
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B2"]);
    assert_eq!(shown(&mut h).0, ["B1", "B2"]);
    assert!(h.state().editing.is_none() && h.state().created.is_none());
}

/// Lines changed or added through a portal belong to the bill's commit:
/// validated, given their serials, and reverted with it.
#[test]
fn portal_lines_commit_and_revert_with_their_parent() {
    let mut h = run(bills(2, 1, 3));
    // A new line: its serial on commit.
    enter(&mut h, 111, 1);
    typed(&mut h, "New");
    assert_eq!(values(&h, "Lines", "Ser"), ["", ""]);
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(values(&h, "Lines", "Ser"), ["", "7"], "the new line only");
    ctrl(&mut h, Key::ArrowUp);
    // An invalid value in a line keeps the record.
    enter(&mut h, 111, 0);
    retype(&mut h, "Too long");
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(shown(&mut h).1, "B1", "not left");
    assert!(sees(&h, "Item"), "the validation alert names the field");
    h.get_by_label(tr("Revert Record")).click();
    h.run_steps(3);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "New"]);
    // Undone in a line: it is still the bill's record that is open.
    enter(&mut h, 112, 0);
    retype(&mut h, "55");
    ctrl(&mut h, Key::Z);
    assert_eq!(values(&h, "Lines", "Qty")[0], "1");
    let bills = h.state().table().unwrap();
    assert_eq!(h.state().editing, Some((bills, 0)));
    // Changed and added lines, then Records › Revert Record….
    enter(&mut h, 111, 0);
    retype(&mut h, "Bad");
    enter(&mut h, 111, 2);
    typed(&mut h, "Bad2");
    enter(&mut h, 100, 0);
    retype(&mut h, "Bad3");
    menu(&mut h, tr("Records"), "Revert Record");
    h.get_by_label("Revert").click();
    h.run_steps(3);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "New"]);
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B2"]);
}

/// The dialogs answer the keyboard: Enter their blue button, Escape their
/// close box; a message closes, and until then keeps the shortcuts.
#[test]
fn dialogs_answer_the_keyboard() {
    let mut h = run(bills(4, 0, 1));
    let count = |h: &Harness<'_, App>| values(h, "Bills", "Nom").len();
    // Delete Record: Escape keeps it, Enter deletes it.
    ctrl(&mut h, Key::E);
    assert!(sees(&h, "Permanently delete"));
    // The record's shortcuts wait.
    ctrl(&mut h, Key::N);
    assert_eq!(count(&h), 4, "a dialog is open");
    key(&mut h, Key::Enter);
    assert_eq!(count(&h), 3);
    assert!(!sees(&h, "Permanently delete"));
    // A message.
    let msg = ("".to_string(), "Something to read".to_string());
    for k in [Key::Enter, Key::Escape] {
        h.state_mut().messages.push(msg.clone());
        h.run_steps(3);
        ctrl(&mut h, Key::N);
        assert_eq!(count(&h), 3, "a message is open");
        key(&mut h, k);
        assert!(h.state().messages.is_empty(), "{k:?}");
    }
    // Sort Records: Escape closes it.
    ctrl(&mut h, Key::S);
    assert!(sees(&h, browse::t("Clear All")));
    key(&mut h, Key::Escape);
    assert!(!sees(&h, browse::t("Clear All")));
    ctrl(&mut h, Key::N);
    assert_eq!(count(&h), 4, "the shortcuts are back");
}

/// FND-01 §2.8: a find without a match can be cancelled from its alert:
/// Browse mode on the found set before it.
#[test]
fn a_find_without_a_match_can_be_cancelled() {
    let mut h = run(bills(3, 0, 1));
    ctrl(&mut h, Key::ArrowDown);
    ctrl(&mut h, Key::F);
    enter(&mut h, 100, 0);
    typed(&mut h, "Nobody");
    key(&mut h, Key::Enter);
    assert!(sees(&h, "No records match"));
    h.get_by_label("Cancel").click();
    h.run_steps(3);
    assert!(h.state().mode() == Mode::Browse);
    let v = ["B1", "B2", "B3"].map(str::to_string).to_vec();
    assert_eq!(shown(&mut h), (v, "B2".into()));
}

/// FND-05 §2.2: more records than are left omits none; the dialog stays
/// on the largest number.
#[test]
fn omit_multiple_refuses_too_many() {
    let mut h = run(bills(4, 0, 1));
    ctrl(&mut h, Key::ArrowDown);
    menu(&mut h, tr("Records"), "Omit Multiple");
    typed(&mut h, "9");
    key(&mut h, Key::Enter);
    assert_eq!(shown(&mut h).0.len(), 4);
    assert_eq!(h.state().m8.omit.as_ref().map(|o| o.0.as_str()), Some("3"));
    key(&mut h, Key::Enter);
    assert_eq!(shown(&mut h).0, ["B1"]);
    assert!(h.state().m8.omit.is_none());
}

/// Export's order list scrolls: a field past the seventh can be seen and
/// taken out.
#[test]
fn export_order_list_scrolls() {
    // On the layout too: the list has its fields, sorted by name.
    let mut app = bills(2, 0, 1);
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let t = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let f = ["F1", "F2", "F3", "F4"].map(|n| u64::from(t.field_by_name(n).unwrap().id));
    let l = &mut d.layouts[li];
    for (i, f) in (300..).zip(f) {
        let mut o = l.objects.iter().find(|o| o.id == 100).unwrap().clone();
        o.id = i;
        o.field.as_mut().unwrap().1 = f;
        l.objects.push(o);
    }
    i18n::set_french(Some(false));
    // Short frames: a double click is within 0.3 s.
    let mut h = crate::ui_tests::harness_dt(app, 0.02);
    h.state_mut().open_export();
    h.run_steps(3);
    h.get_by_label(browse::t("Move All")).click();
    h.run_steps(3);
    let list = h.get_by_label("liste Ordre d'exportation").rect();
    // The last one's row in it, when in sight.
    let row = |h: &Harness<'_, App>| {
        let all = h
            .query_all_by_label("Lines::Qty")
            .map(|n| n.rect().center());
        all.into_iter().find(|p| list.contains(*p))
    };
    assert!(row(&h).is_none(), "below the list");
    wheel(&mut h, list.center(), -400.0);
    h.run_steps(40);
    let at = row(&h).expect("scrolled into it");
    press(&mut h, at);
    press(&mut h, at);
    h.run_steps(3);
    assert!(row(&h).is_none(), "taken out");
}

/// A shortcut typed in a field of one of two windows acts in that one.
#[test]
fn shortcuts_act_in_the_window_they_are_typed_in() {
    let mut h = run(no_portal(bills(3, 0, 1)));
    menu(&mut h, tr("Window"), tr("New Window"));
    let second = h.state().front_name();
    assert_ne!(second, "Bills");
    enter(&mut h, 100, 0);
    retype(&mut h, "Two");
    ctrl(&mut h, Key::N);
    assert_eq!(values(&h, "Bills", "Nom"), ["Two", "B2", "B3", ""]);
    assert_eq!(h.state().front_name(), second);
    assert_eq!(shown(&mut h).1, "", "the new record, in this window");
    let current = |h: &Harness<'_, App>| h.state().engine.as_ref().unwrap().windows[0].current;
    assert_eq!(current(&h), 0, "the other one stays");
    // On the desktop every window takes the keys: a shortcut held for a
    // window is not another's.
    let ev = egui::Event::Key {
        key: Key::N,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: M::COMMAND,
    };
    h.state_mut().edits.held = Some((99, vec![ev]));
    h.run_steps(3);
    assert_eq!(values(&h, "Bills", "Nom").len(), 4);
    assert!(h.state_mut().edits.held.take().is_some());
    // Ctrl+W closes the window typed in.
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    ctrl(&mut h, Key::W);
    assert_eq!(h.state().window_names(), ["Bills"]);
    assert_eq!(values(&h, "Bills", "Ville")[3], "Nice");
}

/// Tab passes an empty portal's creation row where the account may not
/// modify its field: nothing is made, and no field waits for the focus.
#[test]
fn tab_passes_a_creation_row_out_of_reach() {
    use fmp12::security::{RecordAccess, TableAccess, VIEW_ONLY};
    let mut app = bills(2, 0, 1);
    let db = &app.doc.as_ref().unwrap().db;
    let lines = db.tables.iter().find(|t| t.name == "Lines").unwrap();
    let (lines, item) = (lines.id, lines.field_by_name("Item").unwrap().id);
    crate::ui_tests::restrict(&mut app, |s| {
        let mut a = TableAccess {
            access: RecordAccess::ALL,
            ..Default::default()
        };
        s.records = Some(RecordAccess::ALL);
        a.fields.insert(item, VIEW_ONLY);
        s.tables.insert(lines, a);
    });
    let mut h = run(app);
    enter(&mut h, 100, 0);
    for _ in 0..8 {
        key(&mut h, Key::Tab);
        let waits = |d: &egui::util::IdTypeMap| d.get_temp::<u64>(crate::objects::focus_id());
        assert_eq!(h.ctx.data(waits), None);
        assert!(h.ctx.memory(|m| m.focused()).is_some());
    }
    assert!(values(&h, "Lines", "Item").is_empty());
}

/// Tab passes a container and enters an empty portal's creation row; a
/// field that did not take the focus never costs a later shortcut.
#[test]
fn tab_towards_a_field_that_cannot_be_entered() {
    let mut app = bills(2, 0, 1);
    let d = app.doc.as_mut().unwrap();
    let t = d.db.tables.iter_mut().find(|t| t.name == "Bills").unwrap();
    let ville = t.fields.iter_mut().find(|f| f.name == "Ville").unwrap();
    ville.data_type = DataType::Container;
    let mut h = run(app);
    enter(&mut h, 100, 0);
    key(&mut h, Key::Tab);
    typed(&mut h, "1/31/2024");
    assert_eq!(values(&h, "Bills", "Ne")[0], "1/31/2024", "Ville passed");
    key(&mut h, Key::Tab);
    key(&mut h, Key::Tab);
    typed(&mut h, "Pen");
    assert_eq!(values(&h, "Lines", "Item"), ["Pen"], "the creation row");
    // A focus nobody took.
    enter(&mut h, 100, 0);
    retype(&mut h, "One");
    h.ctx
        .data_mut(|d| d.insert_temp(crate::objects::focus_id(), 999u64));
    ctrl(&mut h, Key::N);
    assert_eq!(values(&h, "Bills", "Nom"), ["One", "B2", ""]);
}

/// Scrolling a portal while an entry in it is refused: its row stays, and
/// OK goes back to it.
#[test]
fn scrolling_does_not_leave_a_refused_entry() {
    let mut app = bills(1, 4, 2);
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let lines = d.db.tables.iter().find(|t| t.name == "Lines").unwrap();
    let quand = lines.field_by_name("Quand").unwrap().id;
    for o in &mut d.layouts[li].objects {
        match o.id {
            110 => o.portal_flags = portal_flags::SCROLL_BAR,
            112 => o.field.as_mut().unwrap().1 = u64::from(quand),
            _ => {}
        }
    }
    let mut h = run(app);
    enter(&mut h, 112, 0);
    typed(&mut h, "1/31/2024");
    let at = h
        .get_all_by_role(Role::TextInput)
        .find(|n| n.accesskit_node().is_focused());
    let at = at.unwrap().rect().center();
    wheel(&mut h, at, -400.0);
    assert!(sees(&h, "must be a valid timestamp"));
    h.get_by_label("OK").click();
    h.run_steps(4);
    // The insertion point is after the text, in the same row.
    typed(&mut h, " 10:00 AM");
    wheel(&mut h, at, -400.0);
    assert_eq!(values(&h, "Lines", "Quand")[0], "1/31/2024 10:00 AM");
    // Accepted: scrolled now.
    enter(&mut h, 111, 1);
    typed(&mut h, "Fifth");
    assert_eq!(values(&h, "Lines", "Item").len(), 5);
}

/// OnObjectExit's False in a portal's second row: the insertion point
/// goes back to that row.
#[test]
fn a_kept_portal_field_stays_in_its_row() {
    use crate::trigger_tests::{on_object, script, trigger};
    let mut app = bills(1, 3, 3);
    script(&mut app, 90, "exited", "1", Some("0"));
    on_object(&mut app, 111, trigger(event::OBJECT_EXIT, 90));
    let mut h = run(app);
    enter(&mut h, 111, 1);
    retype(&mut h, "Pen");
    key(&mut h, Key::Tab);
    retype(&mut h, "Ink");
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "Ink", "L3"]);
    // It drops a shortcut too.
    ctrl(&mut h, Key::N);
    assert_eq!(values(&h, "Bills", "Nom").len(), 1);
}

/// Enter in « Find what » is Find Next.
#[test]
fn enter_finds_next() {
    let mut h = run(bills(3, 0, 1));
    h.key_press_modifiers(M::COMMAND | M::SHIFT, Key::F);
    h.run_steps(4);
    typed(&mut h, "B3");
    key(&mut h, Key::Enter);
    assert_eq!(shown(&mut h).1, "B3");
}

/// FND-04 §2.8: the sort kept is not applied over a script's of the same
/// field, the other way round.
#[test]
fn a_scripts_sort_is_not_undone() {
    use fmp12::scripts::{FieldRef, SortOrder, Step, StepParams, id};
    let mut h = run(bills(3, 0, 1));
    sort(&mut h, "Ville");
    assert_eq!(shown(&mut h).0, ["B3", "B2", "B1"]);
    let d = h.state().doc.as_ref().unwrap();
    let to = d.db.occurrences.iter().find(|o| o.name == "Bills").unwrap();
    let t = d.db.table(to.base_table).unwrap();
    let field = FieldRef {
        to: to.id,
        field: t.field_by_name("Ville").unwrap().id,
        repetition: 1,
    };
    let mut step = Step::new(id::SORT);
    step.params = StepParams::Sort {
        dialog: false,
        restore: true,
        keys: vec![(field, SortOrder::Descending)],
    };
    h.state_mut()
        .start_run(false, |e, x| e.start_step(x, &step));
    h.run_steps(3);
    assert_eq!(shown(&mut h).0, ["B1", "B2", "B3"]);
    enter(&mut h, 102, 0);
    typed(&mut h, "1/31/2024");
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(shown(&mut h).0, ["B1", "B2", "B3"]);
}

/// FND-04 §2.1, §2.8: each table, in each window, keeps its own sort.
#[test]
fn each_table_and_window_keeps_its_sort() {
    let mut app = bills(3, 2, 1);
    let d = app.doc.as_mut().unwrap();
    let lines = d.db.occurrences.iter().find(|o| o.name == "Lines").unwrap();
    let mut l = d.layouts[app.layout].clone();
    l.id = 900;
    l.name = "Only lines".into();
    l.table_occurrence = 0x104000 | u64::from(lines.id);
    l.objects.retain(|o| matches!(o.id, 111 | 112));
    l.objects.iter_mut().for_each(|o| o.parent = None);
    d.layouts.push(l);
    let (bills, last) = (app.layout, d.layouts.len() - 1);
    let mut h = run(app);
    sort(&mut h, "Ville");
    h.state_mut().go_to_layout(last);
    h.run_steps(3);
    sort(&mut h, "Item");
    h.state_mut().go_to_layout(bills);
    h.run_steps(3);
    let moved = |h: &mut Harness<'_, App>, ville: &str, want: [&str; 3]| {
        enter(h, 101, 0);
        retype(h, ville);
        ctrl(h, Key::ArrowDown);
        assert_eq!(shown(h).0, want, "{ville}");
    };
    // B1, the current record, was the last.
    moved(&mut h, "V0", ["B1", "B3", "B2"]);
    // Another window, sorted by another field.
    menu(&mut h, tr("Window"), tr("New Window"));
    let t = h.state().doc.as_ref().unwrap().db.tables[0].clone();
    let nom = t.field_by_name("Nom").unwrap().id;
    h.state_mut().sort_by(nom, Order::Ascending);
    h.run_steps(3);
    assert_eq!(shown(&mut h).0, ["B1", "B2", "B3"]);
    h.state_mut().select_window("Bills");
    h.run_steps(3);
    assert_eq!(shown(&mut h).0, ["B1", "B3", "B2"]);
    // Behind the other window's frame: typed by hand here.
    let a = h.state_mut();
    let t = a.table().unwrap();
    a.current.insert(t, 0);
    let r = a.current_record().unwrap();
    a.editing = Some((t, r));
    let db = &mut a.doc.as_mut().unwrap().db;
    let ville = db.table(t).unwrap().field_by_name("Ville").unwrap().id;
    db.set_values(t, r, &[(ville, "V8".into())]);
    assert!(a.commit());
    assert_eq!(shown(&mut h).0, ["B3", "B2", "B1"]);
}

/// FND-04 §2.2: « Sort empty records last in ascending order ».
#[test]
fn empty_values_sort_last_when_asked() {
    let mut app = bills(3, 0, 1);
    let d = app.doc.as_mut().unwrap();
    let t = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (id, ville) = (t.id, t.field_by_name("Ville").unwrap().id);
    d.db.set_values(id, 1, &[(ville, String::new())]);
    let mut h = run(app);
    sort(&mut h, "Ville");
    assert_eq!(shown(&mut h).0, ["B2", "B3", "B1"]);
    let last = "Sort empty records last in ascending order";
    sort_with(&mut h, "Ville", Some(last));
    assert_eq!(shown(&mut h).0, ["B3", "B1", "B2"]);
}

/// A line a script left open, then typed into by the user: one commit,
/// one modification.
#[test]
fn a_line_left_open_by_a_script_counts_once() {
    use fmp12::scripts::{FieldRef, Step, StepParams, id};
    let mut h = run(bills(2, 1, 3));
    let d = h.state().doc.as_ref().unwrap();
    let to = d.db.occurrences.iter().find(|o| o.name == "Lines").unwrap();
    let lines = d.db.table(to.base_table).unwrap();
    let t = lines.id;
    let names = script::text::Names {
        db: &d.db,
        scripts: &[],
    };
    let mut step = Step::new(id::SET_FIELD);
    step.params = StepParams::SetField {
        field: Some(FieldRef {
            to: to.id,
            field: lines.field_by_name("Item").unwrap().id,
            repetition: 1,
        }),
        value: Some(names.compile("\"Set\"").unwrap()),
        repetition: None,
    };
    let count = |h: &Harness<'_, App>| {
        let db = &h.state().doc.as_ref().unwrap().db;
        db.table(t).unwrap().records[0].modifications
    };
    let before = count(&h);
    h.state_mut()
        .start_run(false, |e, x| e.start_step(x, &step));
    h.run_steps(3);
    assert_eq!(values(&h, "Lines", "Item"), ["Set"]);
    enter(&mut h, 111, 0);
    retype(&mut h, "Typed");
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(values(&h, "Lines", "Item"), ["Typed"]);
    assert_eq!(count(&h), before + 1);
}

/// Records deleted before the one being edited: Revert Record still gives
/// that one its values back.
#[test]
fn revert_follows_its_record_past_a_deletion() {
    let mut h = run(bills(3, 0, 1));
    ctrl(&mut h, Key::ArrowDown);
    enter(&mut h, 100, 0);
    retype(&mut h, "Bad");
    let a = h.state_mut();
    let t = a.table().unwrap();
    assert_eq!(a.editing, Some((t, 1)));
    a.remove_records(t, &[0]);
    assert_eq!(a.editing, Some((t, 0)));
    a.revert_record();
    assert_eq!(values(&h, "Bills", "Nom"), ["B2", "B3"]);
    // The record made goes, not the one now at its place.
    ctrl(&mut h, Key::N);
    let a = h.state_mut();
    a.remove_records(t, &[0]);
    assert_eq!(a.created, Some((t, 1)));
    a.revert_record();
    assert_eq!(values(&h, "Bills", "Nom"), ["B3"]);
}

/// A script sorts one table, then goes to another's layout: the first
/// table's kept sort ends, the other's stays.
#[test]
fn a_scripts_sort_ends_the_kept_one_of_its_table() {
    use fmp12::scripts::{FieldRef, LayoutDest, Script, SortOrder, Step, StepParams, id};
    let mut app = bills(3, 2, 1);
    let d = app.doc.as_mut().unwrap();
    let to = |n: &str| d.db.occurrences.iter().find(|o| o.name == n).unwrap();
    let (b, l) = (to("Bills").clone(), to("Lines").clone());
    let mut lay = d.layouts[app.layout].clone();
    lay.id = 900;
    lay.name = "Only lines".into();
    lay.table_occurrence = 0x104000 | u64::from(l.id);
    lay.objects.clear();
    d.layouts.push(lay.clone());
    d.db.layouts.push(lay);
    let field = |t: u32, n: &str| {
        let f = d.db.table(t).unwrap().field_by_name(n).unwrap();
        f.id
    };
    let (ville, item) = (field(b.base_table, "Ville"), field(l.base_table, "Item"));
    let mut h = run(app);
    sort(&mut h, "Ville");
    let kept = h.state().kept_sorts[&b.base_table].clone();
    let a = h.state_mut();
    a.kept_sorts.insert(l.base_table, kept);
    let key = FieldRef {
        to: b.id,
        field: ville,
        repetition: 1,
    };
    let mut by = Step::new(id::SORT);
    by.params = StepParams::Sort {
        dialog: false,
        restore: true,
        keys: vec![(key, SortOrder::Descending)],
    };
    let mut go = Step::new(id::GO_TO_LAYOUT);
    go.params = StepParams::GoToLayout {
        dest: LayoutDest::Layout(900),
        animation: Default::default(),
    };
    a.engine.as_mut().unwrap().scripts = vec![Script {
        id: 1,
        name: "S".into(),
        steps: vec![by, go],
        ..Default::default()
    }];
    a.last_sort
        .insert(l.base_table, vec![(item, Order::Ascending)]);
    a.start_run(false, |e, x| e.start(x, 1, None));
    assert_eq!(a.table(), Some(l.base_table));
    assert!(!a.kept_sorts.contains_key(&b.base_table));
    assert!(a.kept_sorts.contains_key(&l.base_table));
    assert_eq!(a.last_sort[&b.base_table][0].0, ville);
    // The next run knows the other table's sort.
    let w = a.whole_window().unwrap();
    assert_eq!(w.saved[&b.id].sort, [ville]);
    assert!(!w.saved[&b.id].sorted_now);
}

/// OnRecordRevert's script deletes the record being reverted: the next
/// record keeps its values, and what was typed in the portal is settled,
/// not left to that record's Revert.
#[test]
fn a_revert_trigger_may_delete_the_record() {
    use fmp12::scripts::{Script, Step, StepParams, id};
    let mut app = bills(3, 1, 3);
    let mut delete = Step::new(id::DELETE_RECORD);
    delete.params = StepParams::Records {
        dialog: false,
        count: None,
    };
    app.engine.as_mut().unwrap().scripts.push(Script {
        id: 90,
        name: "Delete".into(),
        options: 0,
        steps: vec![delete],
    });
    let d = app.doc.as_mut().unwrap();
    let t = crate::trigger_tests::trigger(event::RECORD_REVERT, 90);
    d.triggers.layouts.insert(d.layouts[app.layout].id, vec![t]);
    let mut h = run(app);
    enter(&mut h, 111, 0);
    retype(&mut h, "Too long");
    enter(&mut h, 111, 1);
    typed(&mut h, "New");
    enter(&mut h, 100, 0);
    retype(&mut h, "Bad");
    h.state_mut().revert_record();
    assert_eq!(values(&h, "Bills", "Nom"), ["B2", "B3"]);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "New"]);
    assert_eq!(values(&h, "Lines", "Ser"), ["", "7"], "committed");
    let a = h.state();
    assert!(a.editing.is_none() && a.m8.lines.is_empty());
}

/// A deletion the account may not do leaves the record open, with its
/// portal lines, and announces nothing.
#[test]
fn a_refused_deletion_keeps_the_record_open() {
    use fmp12::security::{Account, Level, RecordAccess, Security, TableAccess};
    let mut app = bills(2, 1, 3);
    let bills = app.table().unwrap();
    let d = app.doc.as_mut().unwrap();
    d.triggers.file = vec![crate::trigger_tests::trigger(event::WINDOW_TRANSACTION, 90)];
    let mut h = run(app);
    enter(&mut h, 111, 0);
    retype(&mut h, "Bad");
    enter(&mut h, 100, 0);
    retype(&mut h, "Bad");
    let a = h.state_mut();
    let mut access = RecordAccess::ALL;
    access.delete = Level::No;
    let d = a.doc.as_mut().unwrap();
    let mut s = Security::load(&d.file).unwrap();
    let mut set = s.sets[1].clone();
    set.name = "Keeps".into();
    let ta = TableAccess {
        access,
        ..Default::default()
    };
    set.tables.insert(bills, ta);
    let sid = s.add_set(set);
    s.add_account(Account::new("clerk", "test123", sid));
    d.db.access.session = Some(s.login("clerk", "test123").unwrap());
    a.delete_records(&[0]);
    assert!(a.trigger_queue.is_empty());
    assert_eq!(a.editing, Some((bills, 0)));
    a.revert_record();
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B2"]);
    assert_eq!(values(&h, "Lines", "Item"), ["L1"]);
}

/// Set Field [ Lines::Item ; `value` ], for scripts, and the layout as they
/// read it.
fn set_item(app: &mut App, value: &str) -> fmp12::scripts::Step {
    use fmp12::scripts::{FieldRef, Step, StepParams, id};
    let d = app.doc.as_mut().unwrap();
    let shown = d.layouts[app.layout].clone();
    let l = d.db.layouts.iter_mut().find(|l| l.id == shown.id).unwrap();
    *l = shown;
    let to = d.db.occurrences.iter().find(|o| o.name == "Lines").unwrap();
    let lines = d.db.table(to.base_table).unwrap();
    let names = script::text::Names {
        db: &d.db,
        scripts: &[],
    };
    let mut step = Step::new(id::SET_FIELD);
    step.params = StepParams::SetField {
        field: Some(FieldRef {
            to: to.id,
            field: lines.field_by_name("Item").unwrap().id,
            repetition: 1,
        }),
        value: Some(names.compile(value).unwrap()),
        repetition: None,
    };
    step
}

/// A script paused on a portal's creation row is still there when it goes
/// on: its Set Field adds a line, the first one is not overwritten.
#[test]
fn a_paused_script_keeps_the_creation_row() {
    use fmp12::scripts::{Script, Step, StepParams, id};
    let mut app = bills(2, 2, 3);
    let mut last = Step::new(id::GO_TO_PORTAL_ROW);
    last.arg = 2;
    let mut pause = Step::new(id::PAUSE_RESUME);
    pause.params = StepParams::Pause(None);
    let set = set_item(&mut app, "\"New\"");
    app.engine.as_mut().unwrap().scripts = vec![Script {
        id: 1,
        name: "S".into(),
        steps: vec![last, pause.clone(), set.clone(), pause, set],
        ..Default::default()
    }];
    let mut h = run(app);
    h.state_mut().start_run(false, |e, x| e.start(x, 1, None));
    for _ in 0..2 {
        h.run_steps(3);
        assert!(h.state().active.is_some());
        h.state_mut().answer(script::Answer::Continue, 0.0);
    }
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2", "New"]);
    assert_eq!(values(&h, "Lines", "BillId"), ["1", "1", "1"]);
}

/// Delete Record in a portal row is part of the bill's edit: Revert Record
/// brings the line back as it was, with what was typed elsewhere undone;
/// leaving the record keeps it deleted.
#[test]
fn a_line_deleted_comes_back_with_revert() {
    let mut app = bills(2, 2, 3);
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    let p = l.objects.iter_mut().find(|o| o.id == 110).unwrap();
    p.portal_flags |= portal_flags::ALLOW_DELETE;
    let mut h = run(app);
    let delete = |h: &mut Harness<'_, App>| {
        enter(h, 111, 0);
        ctrl(h, Key::E);
        assert!(sees(h, "related record"));
        key(h, Key::Enter);
    };
    // Changed first, then deleted.
    enter(&mut h, 111, 0);
    retype(&mut h, "Bad");
    delete(&mut h);
    enter(&mut h, 100, 0);
    retype(&mut h, "Bad");
    assert_eq!(values(&h, "Lines", "Item"), ["L2"]);
    h.state_mut().revert_record();
    h.run_steps(3);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2"]);
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B2"]);
    // Nothing else edited.
    delete(&mut h);
    h.state_mut().revert_record();
    h.run_steps(3);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2"]);
    delete(&mut h);
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(shown(&mut h).1, "B2");
    h.state_mut().revert_record();
    assert_eq!(values(&h, "Lines", "Item"), ["L2"]);
}

/// Duplicate Record in a portal row copies the line, not the bill, and
/// Revert Record takes the copy out.
#[test]
fn duplicate_in_a_portal_row_copies_the_line() {
    let mut h = run(bills(2, 2, 4));
    enter(&mut h, 111, 1);
    ctrl(&mut h, Key::D);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2", "L2"]);
    assert_eq!(values(&h, "Bills", "Nom").len(), 2);
    h.state_mut().revert_record();
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2"]);
}
