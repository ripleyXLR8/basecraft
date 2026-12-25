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
    ctrl(h, Key::S);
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
