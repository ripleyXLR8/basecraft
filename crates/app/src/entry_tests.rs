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
pub(crate) fn bills(n: usize, lines: usize, rows: u32) -> App {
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
    let mut ser = FieldSpec::new("Ser", DataType::Number);
    ser.auto_enter.serial = Some("7".into());
    ser.auto_enter.serial_on_commit = true;
    db.add_field(&mut file, l, &ser).unwrap();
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
    // FileMaker's default anchors (LAY-06 §2.1).
    for o in &mut lay.objects {
        o.options = fmp12::layouts::anchor::LEFT | fmp12::layouts::anchor::TOP;
    }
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

pub(crate) fn run(app: App) -> Harness<'static, App> {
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
pub(crate) fn values(h: &Harness<'_, App>, table: &str, field: &str) -> Vec<String> {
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
    let found = a.found(a.on(t)).iter().map(|r| all[*r].clone()).collect();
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
pub(crate) fn menu(h: &mut Harness<'_, App>, top: &str, item: &str) {
    h.get_by_label(top).click();
    h.run_steps(2);
    h.get_by_label_contains(item).click();
    h.run_steps(4);
}

/// `bills` with auto-enter calculations on Nom, `nR` replacing the
/// existing value and `nK` not, and on nothing: `uR` and `uK`; on Lines,
/// `lR` on Item.
fn with_autos(mut app: App) -> App {
    let d = app.doc.as_mut().unwrap();
    let id = |d: &Doc, n: &str| d.db.tables.iter().find(|t| t.name == n).unwrap().id;
    let (b, l) = (id(d, "Bills"), id(d, "Lines"));
    for (t, n, c, replace) in [
        (b, "nR", "Nom & \"|x\"", true),
        (b, "nK", "Nom & \"|x\"", false),
        (b, "uR", "Get ( UUID )", true),
        (b, "uK", "Get ( UUID )", false),
        (l, "lR", "Item & Get ( RecordID )", true),
    ] {
        let mut f = FieldSpec::new(n, DataType::Text);
        f.auto_enter.calculation = Some(c.into());
        f.auto_enter.replace_existing = replace;
        let f = d.db.add_field(&mut d.file, t, &f).unwrap();
        for r in 0..d.db.table(t).unwrap().records.len() {
            d.db.set_values(t, r, &[(f, "old".into())]);
        }
    }
    app
}

/// SCH-03 v1.5 §2.9, O58, O59 typed in Form and Table view: a field
/// emptied empties the calculation that replaces, one only typed into and
/// emptied again does not.
#[test]
fn typing_a_field_empty_empties_what_follows_it() {
    for view in [View::Form, View::Table] {
        let mut h = run(with_autos(no_portal(bills(1, 0, 1))));
        h.state_mut().set_view(view);
        h.run_steps(3);
        if view == View::Form {
            enter(&mut h, 100, 0);
        } else {
            press_input(&mut h, "B1");
        }
        let now =
            |h: &Harness<'_, App>| ["Nom", "nR", "nK"].map(|f| values(h, "Bills", f).remove(0));
        let clear = |h: &mut Harness<'_, App>| {
            h.key_press_modifiers(M::COMMAND, Key::A);
            h.run_steps(1);
            key(h, Key::Delete);
        };
        let back = |h: &mut Harness<'_, App>| {
            h.key_press_modifiers(M::SHIFT, Key::Tab);
            h.run_steps(4);
        };
        retype(&mut h, "C");
        key(&mut h, Key::Tab);
        assert_eq!(now(&h), ["C", "C|x", "old"], "{view:?}");
        back(&mut h);
        clear(&mut h);
        key(&mut h, Key::Tab);
        assert_eq!(now(&h), ["", "", "old"], "{view:?}");
        // Emptied, left for the Edit menu, undone there: it comes back.
        if view == View::Form {
            back(&mut h);
            typed(&mut h, "C");
            key(&mut h, Key::Tab);
            back(&mut h);
            clear(&mut h);
            menu(&mut h, tr("Edit"), "Undo");
            assert_eq!(now(&h), ["C", "C|x", "old"]);
            enter(&mut h, 100, 0);
            clear(&mut h);
            key(&mut h, Key::Tab);
            assert_eq!(now(&h), ["", "", "old"]);
        }
        // A value of its own, then Nom typed and emptied in one go.
        let d = h.state_mut().doc.as_mut().unwrap();
        let t = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let (t, f) = (t.id, t.field_by_name("nR").unwrap().id);
        d.db.set_values(t, 0, &[(f, "mine".into())]);
        back(&mut h);
        typed(&mut h, "a");
        clear(&mut h);
        key(&mut h, Key::Tab);
        assert_eq!(now(&h), ["", "mine", "old"], "{view:?}");
        back(&mut h);
        typed(&mut h, "D");
        key(&mut h, Key::Tab);
        assert_eq!(now(&h), ["D", "D|x", "old"], "{view:?}");
    }
}

/// Text inserted from the Insert menu, or by its shortcut, is followed as
/// what is typed once the field is left.
#[test]
fn an_inserted_text_is_followed() {
    for by_menu in [true, false] {
        let mut h = run(with_autos(no_portal(bills(1, 0, 1))));
        enter(&mut h, 100, 0);
        match by_menu {
            true => menu(&mut h, tr("Insert"), editing::tx("Current User Name")),
            false => {
                let ctx = h.ctx.clone();
                h.state_mut().insert_now(&ctx, "Current User Name");
                h.run_steps(2);
            }
        }
        key(&mut h, Key::Tab);
        let now = |f| values(&h, "Bills", f).remove(0);
        assert!(now("Nom") != "B1");
        assert_eq!(now("nR"), now("Nom") + "|x", "{by_menu}");
    }
}

/// Clicks the text input holding `s`.
fn press_input(h: &mut Harness<'_, App>, s: &str) {
    let at = h
        .query_all_by_role(Role::TextInput)
        .find(|n| n.accesskit_node().value().as_deref() == Some(s))
        .map(|n| n.rect().center());
    press(h, at.expect("an input with the text"));
    h.run_steps(3);
}

/// File › Print… has Ctrl+P (⌘P on a Mac), as its menu says. The field is
/// left first: what is typed in it is printed too.
#[test]
fn ctrl_p_opens_print() {
    let mut h = run(bills(2, 0, 1));
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    ctrl(&mut h, Key::P);
    assert!(h.state().steps_ui.print_dialog.is_some());
    assert_eq!(values(&h, "Bills", "Ville")[0], "Nice");
}

/// With Shift too, P and L are Format's: Plain Text and Align Left. Print
/// stays closed and Layout mode isn't entered.
#[test]
fn ctrl_shift_p_and_l_format_the_text() {
    let mut h = run(bills(2, 0, 1));
    enter(&mut h, 101, 0);
    ctrl(&mut h, Key::A);
    let shift = |h: &mut Harness<'_, App>, k| {
        h.key_press_modifiers(M::COMMAND | M::SHIFT, k);
        h.run_steps(4);
        assert!(h.state().steps_ui.print_dialog.is_none(), "{k:?}");
        assert!(h.state().mode() == Mode::Browse, "{k:?}");
        let db = &h.state().doc.as_ref().unwrap().db;
        let t = db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let f = t.fields.iter().find(|f| f.name == "Ville").unwrap();
        let st = db.styled_rep(t.id, 0, f.id, 1);
        st.map(|s| (s.chars.len(), s.paras.len()))
    };
    assert_eq!(shift(&mut h, Key::B), Some((1, 0)));
    assert_eq!(shift(&mut h, Key::P), None);
    assert_eq!(shift(&mut h, Key::L), Some((0, 1)));
}

/// SCH-03 v1.5 §2.9, O56 with Ctrl+D, on the record and on a portal row;
/// Revert Record takes the copy out and leaves the original.
#[test]
fn ctrl_d_evaluates_what_replaces() {
    let mut h = run(with_autos(bills(1, 2, 4)));
    let all = |h: &Harness<'_, App>| ["nR", "nK", "uR", "uK"].map(|f| values(h, "Bills", f));
    let was = all(&h);
    ctrl(&mut h, Key::D);
    let is = all(&h).map(|v| v[1].clone());
    assert_eq!([&is[0], &is[1], &is[3]], ["B1|x", "old", "old"]);
    assert!(is[2].len() == 36, "{is:?}");
    h.state_mut().revert_record();
    h.run_steps(3);
    assert_eq!(all(&h), was);
    enter(&mut h, 111, 1);
    ctrl(&mut h, Key::D);
    let ids = &h.state().doc.as_ref().unwrap().db;
    let lines = ids.tables.iter().find(|t| t.name == "Lines").unwrap();
    let copy = format!("L2{}", lines.records[2].id);
    assert_eq!(values(&h, "Lines", "lR"), ["old", "old", &copy]);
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

/// A click on the status toolbar's Next record button ends the field
/// being typed too: the date typed (system formats, so only in the
/// editor until then) is in the record that is left.
#[test]
fn a_toolbar_click_ends_the_field_being_typed() {
    let mut h = run(bills(2, 0, 1));
    calc::functions::set_use_system_formats(true);
    enter(&mut h, 102, 0);
    retype(&mut h, "16/02/2021");
    let typed = editor(&h);
    let at = h.get_by_label(toolbar::tx("Next record")).rect().center();
    // A real click: pressed in one frame, released in a later one.
    h.event(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: M::NONE,
        });
        h.run_steps(1);
    }
    h.run_steps(4);
    let got = (values(&h, "Bills", "Ne")[0].clone(), shown(&mut h).1);
    calc::functions::set_use_system_formats(false);
    assert_eq!(
        typed.as_deref(),
        Some("16/02/2021"),
        "the editor before the click"
    );
    assert_eq!(got, ("2/16/2021".to_string(), "B2".to_string()));
}

/// The window's close box (or Alt+F4) ends the field being typed before
/// the file is written and the app closes: the date typed (system
/// formats, so only in the editor until then) is in the file on disk.
#[test]
fn the_close_box_ends_the_field_being_typed() {
    use egui::{ViewportCommand, ViewportEvent, ViewportId};
    let dir =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/tmp/verif-close-box");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("bills.fmp12");
    // A file opened from a path: written as it goes, closed with no question.
    let mut app = bills(2, 0, 1);
    app.doc.as_mut().unwrap().path = Some(path.clone());
    let mut h = run(app);
    calc::functions::set_use_system_formats(true);
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    enter(&mut h, 102, 0);
    retype(&mut h, "16/02/2021");
    let typed = editor(&h);
    // The close box: the close request of the application window.
    let root = h.input_mut().viewports.entry(ViewportId::ROOT);
    root.or_default().events.push(ViewportEvent::Close);
    h.step();
    let out = &h.output().viewport_output;
    let commands = out.get(&ViewportId::ROOT).unwrap().commands.clone();
    let cancelled = commands.contains(&ViewportCommand::CancelClose);
    // A close put off is given its frames.
    if cancelled {
        h.run_steps(4);
    }
    calc::functions::set_use_system_formats(false);
    let on_disk = fmp12::File::open(&path).ok().map(|f| {
        let db = Database::load(&f).unwrap();
        let t = db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let v = |n: &str| t.raw(0, t.field_by_name(n).unwrap().id).cloned();
        (v("Ville").unwrap_or_default(), v("Ne").unwrap_or_default())
    });
    drop(h);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(
        typed.as_deref(),
        Some("16/02/2021"),
        "the editor before the close"
    );
    assert_eq!(
        on_disk,
        Some(("Nice".to_string(), "2/16/2021".to_string())),
        "Ville and Ne of the file on disk after the close request (close cancelled: {cancelled})"
    );
}

/// A minimized window is not drawn, but it can be closed (from the taskbar).
/// The record being typed in is kept, and the window comes back to ask about
/// a file never saved; with nothing to save it closes.
#[test]
fn a_minimized_windows_close_saves_or_asks() {
    use eframe::App as _;
    use egui::{ViewportCommand as C, ViewportEvent, ViewportId};
    let mut h = run(bills(2, 0, 1));
    let close = |h: &mut Harness<App>| {
        let mut raw = egui::RawInput::default();
        let root = raw.viewports.entry(ViewportId::ROOT).or_default();
        root.minimized = Some(true);
        root.events.push(ViewportEvent::Close);
        let mut frame = eframe::Frame::_new_kittest();
        let ctx = h.ctx.clone();
        let logic = |ctx: &egui::Context| h.state_mut().logic(ctx, &mut frame);
        let mut asked = ctx.run_logic(&raw, logic).viewport_commands;
        asked.remove(&ViewportId::ROOT).unwrap_or_default()
    };
    assert_eq!(close(&mut h), []);
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    assert!(h.state().editing.is_some());
    let back = [C::CancelClose, C::Minimized(false), C::Focus];
    assert_eq!(close(&mut h), back);
    assert!(h.state().editing.is_none() && h.state().ask_close);
    assert_eq!(values(&h, "Bills", "Ville")[0], "Nice");
}

/// Window > Minimize Window, on a Mac: egui goes on taking the window for
/// minimized when it is back from the Dock, and draws it once it is told.
#[test]
fn a_window_back_from_the_dock_is_drawn_again() {
    use eframe::App as _;
    use egui::{ViewportCommand as C, ViewportId};
    let mut h = run(bills(2, 0, 1));
    let place = egui::Rect::from_min_size(egui::pos2(40.0, 60.0), egui::vec2(800.0, 600.0));
    let other = ViewportId::from_hash_of("other");
    for (inner_rect, told) in [(None, None), (Some(place), Some(vec![C::Minimized(false)]))] {
        let mut raw = egui::RawInput::default();
        for id in [ViewportId::ROOT, other] {
            let window = raw.viewports.entry(id).or_default();
            (window.minimized, window.inner_rect) = (Some(true), inner_rect);
        }
        let mut frame = eframe::Frame::_new_kittest();
        let ctx = h.ctx.clone();
        let logic = |ctx: &egui::Context| h.state_mut().logic(ctx, &mut frame);
        let asked = ctx.run_logic(&raw, logic).viewport_commands;
        for id in [ViewportId::ROOT, other] {
            assert_eq!(asked.get(&id), told.as_ref(), "{inner_rect:?}");
        }
    }
}

/// What a Mac's Quit must not end at once: a record being typed in, and
/// Layout mode.
#[cfg(target_os = "macos")]
#[test]
fn a_record_or_layout_open_is_not_saved_yet() {
    let mut h = run(bills(2, 0, 1));
    assert!(h.state().saved());
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    assert!(!h.state().saved());
    let app = h.state_mut();
    app.commit();
    // As the end of a frame leaves a file on disk.
    app.dirty = false;
    assert!(app.saved());
    app.enter_layout();
    assert!(!app.saved());
}

/// Layout mode: undoing or redoing a move leaves every object on the
/// layout, also when the move before it was of another selection with
/// the same lowest object id.
#[test]
fn undoing_a_move_keeps_the_objects_of_the_move_before() {
    let app = no_portal(bills(1, 0, 1));
    let d = app.doc.as_ref().unwrap();
    let ids = |ds: &design::Designer| -> Vec<u64> {
        let mut v: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
        v.sort_unstable();
        v
    };
    let left = |ds: &design::Designer, id: u64| {
        let o = ds.layout.objects.iter().find(|o| o.id == id);
        o.map(|o| o.bounds.left)
    };
    // Object 100 alone, then 100 and 101 together; Undo.
    let mut ds = design::Designer::new(d, app.layout);
    let all = ids(&ds);
    let at = (left(&ds, 100).unwrap(), left(&ds, 101).unwrap());
    ds.select([100]);
    ds.nudge(10.0, 0.0);
    ds.select([100, 101]);
    ds.nudge(10.0, 0.0);
    let moved = (left(&ds, 100), left(&ds, 101));
    ds.undo();
    let after_undo = ids(&ds);
    // The other order: 100 and 101 together, then 100 alone; Undo, Redo.
    let mut ds = design::Designer::new(d, app.layout);
    ds.select([100, 101]);
    ds.nudge(10.0, 0.0);
    ds.select([100]);
    ds.nudge(10.0, 0.0);
    ds.undo();
    ds.redo();
    let after_redo = ids(&ds);
    assert_eq!(moved, (Some(at.0 + 20.0), Some(at.1 + 10.0)), "the moves");
    assert_eq!(
        (after_undo, after_redo),
        (all.clone(), all),
        "the layout's objects after Undo, and after Undo then Redo"
    );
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

/// Text pasted into a field keeps its lines, whatever ends them, in the
/// field's text and where the insertion point is.
#[test]
fn pasted_lines_stay_lines() {
    for view in [View::Form, View::List] {
        let mut h = run(no_portal(bills(1, 0, 1)));
        h.state_mut().set_view(view);
        h.run_steps(4);
        enter(&mut h, 101, 0);
        retype(&mut h, "Oslo");
        h.event(egui::Event::Paste(", Rome\r\nBerne\nParis\r".into()));
        h.run_steps(3);
        typed(&mut h, "Bonn");
        key(&mut h, Key::Tab);
        let kept = "Oslo, Rome\rBerne\rParis\rBonn";
        assert_eq!(values(&h, "Bills", "Ville")[0], kept, "{view:?}");
    }
}

/// On a Mac, the keypad's Enter leaves the field and saves the record, where
/// Return types a new line. A field with *Enter* among its options goes on to
/// the next one instead, and a value refused keeps its field.
#[test]
#[cfg(target_os = "macos")]
fn the_keypads_enter_saves_the_record() {
    use crate::mac::enter_is_keypads;
    let entered = |h: &Harness<'_, App>| crate::edited_object(&h.ctx).map(|o| o.0);
    for view in [View::Form, View::List] {
        let mut h = run(no_portal(bills(2, 0, 1)));
        h.state_mut().set_view(view);
        h.run_steps(4);
        enter(&mut h, 101, 0);
        retype(&mut h, "Oslo");
        enter_is_keypads(false);
        key(&mut h, Key::Enter);
        assert_eq!(
            values(&h, "Bills", "Ville")[0],
            "Oslo\r",
            "{view:?}: Return"
        );
        assert_eq!(entered(&h), Some(101), "{view:?}: Return stays");
        assert!(h.state().editing.is_some(), "{view:?}: the record is open");
        enter_is_keypads(true);
        key(&mut h, Key::Enter);
        assert_eq!(values(&h, "Bills", "Ville")[0], "Oslo\r", "{view:?}: Enter");
        assert_eq!(entered(&h), None, "{view:?}: Enter leaves");
        assert!(h.state().editing.is_none(), "{view:?}: the record is saved");
        // Its own option.
        let a = h.state_mut();
        let l = &mut a.doc.as_mut().unwrap().layouts[a.layout];
        let o = l.objects.iter_mut().find(|o| o.id == 101).unwrap();
        o.field_flags |= fmp12::layouts::field_flags::FO_NEXT_ENTER;
        enter(&mut h, 101, 0);
        key(&mut h, Key::Enter);
        assert_eq!(entered(&h), Some(102), "{view:?}: the next field");
        // A timestamp without its time.
        enter(&mut h, 103, 0);
        retype(&mut h, "1/31/2024");
        key(&mut h, Key::Enter);
        assert!(sees(&h, "must be a valid timestamp"), "{view:?}");
        h.get_by_label(tr("Revert Field")).click();
        h.run_steps(4);
        assert_eq!(values(&h, "Bills", "Quand")[0], "", "{view:?}");
    }
}

/// The same in Table view.
#[test]
#[cfg(target_os = "macos")]
fn the_keypads_enter_saves_a_tables_record() {
    let mut h = as_table(no_portal(bills(2, 0, 1)));
    click_cell(&mut h, Role::TextInput, "B1");
    retype(&mut h, "Oslo");
    assert_eq!(cell_entered(&h), (0, "Nom".into()));
    crate::mac::enter_is_keypads(true);
    key(&mut h, Key::Enter);
    assert_eq!(values(&h, "Bills", "Nom"), ["Oslo", "B2"]);
    assert_eq!(h.ctx.memory(|m| m.focused()), None, "no cell is entered");
    assert!(h.state().editing.is_none(), "the record is saved");
}

/// A letter and Enter that come in one frame, as from fast typing: the
/// letter is in the field before Enter saves the record.
#[test]
#[cfg(target_os = "macos")]
fn the_keypads_enter_waits_for_the_letter_before_it() {
    let mut h = run(no_portal(bills(1, 0, 1)));
    enter(&mut h, 101, 0);
    retype(&mut h, "Osl");
    crate::mac::enter_is_keypads(true);
    let pressed = egui::Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: M::NONE,
    };
    let events = [egui::Event::Text("o".into()), pressed];
    h.input_mut().events.extend(events);
    h.run_steps(4);
    assert_eq!(values(&h, "Bills", "Ville"), ["Oslo"]);
    assert_eq!(h.ctx.memory(|m| m.focused()), None, "the field is left");
    assert!(h.state().editing.is_none(), "the record is saved");
}

/// On a Mac, Control and an arrow go to the next or the previous record
/// from a field too. Command and an arrow do with no field entered; in a
/// field they go to an end of its text, as in every Mac application.
#[test]
fn a_macs_keys_between_records() {
    let mut h = run(bills(2, 0, 1));
    h.ctx.set_os(egui::os::OperatingSystem::Mac);
    // As a Mac's keyboard gives them: Command is not Control there.
    let command = M::MAC_CMD | M::COMMAND;
    let press = |h: &mut Harness<'_, App>, m: M, k: Key| {
        h.key_press_modifiers(m, k);
        h.run_steps(4);
        shown(h).1
    };
    assert_eq!(press(&mut h, M::CTRL, Key::ArrowDown), "B2");
    assert_eq!(press(&mut h, command, Key::ArrowUp), "B1");
    assert_eq!(press(&mut h, command, Key::ArrowDown), "B2");
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    assert_eq!(press(&mut h, command, Key::ArrowUp), "B2", "in the field");
    typed(&mut h, "A ");
    press(&mut h, command, Key::ArrowDown);
    typed(&mut h, "!");
    assert_eq!(press(&mut h, M::CTRL, Key::ArrowUp), "B1");
    assert_eq!(values(&h, "Bills", "Ville")[1], "A Nice!");
}

/// On a Mac, ⌘- and ⌘+ zoom the layout, as View › Zoom Out and Zoom In do,
/// never the menus and the dialogs with it; with a field entered, ⌘- is
/// today's date. ⌘, opens the preferences, ⌘M puts the window in the Dock
/// and ⌥⌘M is Merge Field. The menus show these keys.
#[test]
fn a_macs_own_shortcuts() {
    use egui::os::OperatingSystem::{Mac, Windows};
    use egui::{ViewportCommand, ViewportId};
    let mut h = run(bills(2, 0, 1));
    h.ctx.set_os(Mac);
    crate::menus::mac_zoom(&h.ctx);
    let command = M::MAC_CMD | M::COMMAND;
    let press = |h: &mut Harness<'_, App>, m: M, k: Key| {
        h.key_press_modifiers(m, k);
        h.run_steps(4);
        (h.state().win.zoom, h.ctx.zoom_factor())
    };
    assert_eq!(press(&mut h, command, Key::Minus), (75, 1.0));
    assert_eq!(press(&mut h, command | M::SHIFT, Key::Plus), (100, 1.0));
    // As the numeric keypad gives it.
    assert_eq!(press(&mut h, command, Key::Plus), (150, 1.0));
    assert_eq!(press(&mut h, command, Key::Minus), (100, 1.0));
    enter(&mut h, 101, 0);
    press(&mut h, command, Key::A);
    assert_eq!(press(&mut h, command, Key::Minus), (100, 1.0), "a date");
    assert_eq!(press(&mut h, command | M::SHIFT, Key::Plus), (100, 1.0));
    press(&mut h, M::NONE, Key::Tab);
    let ville = &values(&h, "Bills", "Ville")[0];
    assert!(ville.len() >= 8 && ville != "V2", "{ville}");

    h.event(egui::Event::ModifiersChanged(command));
    h.event(egui::Event::Key {
        key: Key::M,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: command,
    });
    h.step();
    // What the frame of the key itself asks of the system.
    let asked = &h.output().viewport_output[&ViewportId::ROOT].commands;
    assert!(asked.contains(&ViewportCommand::Minimized(true)));
    h.event(egui::Event::ModifiersChanged(M::NONE));
    h.run_steps(2);
    press(&mut h, command, Key::Comma);
    assert!(h.state().prefs.is_some());
    // The dialog takes the keys: the whole window keeps its size.
    assert_eq!(press(&mut h, command, Key::Minus), (100, 1.0));
    press(&mut h, M::NONE, Key::Escape);
    assert!(h.state().prefs.is_none());

    press(&mut h, command, Key::L);
    for (os, keys) in [
        (Windows, ["", "Ctrl+M", "F3", "Shift+F3", ""]),
        (Mac, ["⌘,", "⌥⌘M", "⇧⌘+", "⌘-", "⌘M"]),
    ] {
        h.ctx.set_os(os);
        let ctx = h.ctx.clone();
        let bar = h.state_mut().menu_bar_model(&ctx);
        let all: Vec<_> = bar.iter().flat_map(|m| items(&m.items)).collect();
        let shown = |l: &str| {
            let i = all.iter().find(|i| i.label == l).unwrap();
            crate::menus::shown_keys(&ctx, &i.keys)
        };
        let labels = [
            "Preferences…",
            "Merge Field…",
            "Zoom In",
            "Zoom Out",
            "Minimize Window",
        ];
        assert_eq!(labels.map(shown), keys);
    }
    press(&mut h, command | M::ALT, Key::M);
    assert!(sees(&h, tr("Specify Field")));
}

/// The items of a menu, with those of its submenus.
fn items(nodes: &[crate::menus::Node]) -> Vec<&crate::menus::Item> {
    use crate::menus::Node;
    let mut all = Vec::new();
    for n in nodes {
        match n {
            Node::Item(i) => all.push(i),
            Node::Sub { items: n, .. } | Node::Dyn(n) => all.extend(items(n)),
            Node::Sep => {}
        }
    }
    all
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
    // (Ctrl+J is greyed: every record is shown.)
    h.state_mut().show_all();
    h.run_steps(3);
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

fn sort_state(h: &mut Harness<'_, App>) -> String {
    let a = h.state_mut();
    let names = script::text::Names {
        db: &a.doc.as_ref().unwrap().db,
        scripts: &[],
    };
    let c = names.compile("Get ( SortState )").unwrap();
    let v = a.with_host(|e, x| e.evaluate(x, &c));
    v.unwrap().unwrap().to_text()
}

/// A record created or duplicated in a sorted set leaves the state at 1,
/// whatever is typed in its key before its commit; changed later, 2.
#[test]
fn a_new_record_of_a_sort_not_kept_leaves_the_sort_state() {
    for k in [Key::N, Key::D] {
        let mut h = run(bills(4, 0, 1));
        sort_with(&mut h, "Ville", Some("Keep records in sorted order"));
        ctrl(&mut h, k);
        assert_eq!(values(&h, "Bills", "Nom").len(), 5);
        enter(&mut h, 101, 0);
        retype(&mut h, "V9");
        ctrl(&mut h, Key::ArrowUp);
        assert_eq!(values(&h, "Bills", "Ville")[4], "V9", "{k:?}");
        assert_eq!(sort_state(&mut h), "1", "{k:?}");
        ctrl(&mut h, Key::ArrowDown);
        enter(&mut h, 101, 0);
        retype(&mut h, "A0");
        ctrl(&mut h, Key::ArrowUp);
        assert_eq!(sort_state(&mut h), "2", "{k:?}");
    }
}

/// FND-04 §2.8 (M03): inside a script too, `Get ( SortState )` stays 1
/// once it changed a key of the user's sort, kept in order (sorted again
/// when the script is done, its layout left or not); not kept, it is 2.
#[test]
fn a_script_sees_whether_the_sort_is_kept() {
    use fmp12::scripts::{FieldRef, LayoutDest, Script, Step, StepParams, id};
    for (keep, away) in [(true, false), (true, true), (false, false)] {
        let mut app = bills(4, 0, 1);
        let d = app.doc.as_ref().unwrap();
        let b = d.db.occurrences.iter().find(|o| o.name == "Bills").unwrap();
        let of = |n: &str| FieldRef {
            to: b.id,
            field: (d.db.table(b.base_table).unwrap())
                .field_by_name(n)
                .unwrap()
                .id,
            repetition: 1,
        };
        let names = script::text::Names {
            db: &d.db,
            scripts: &[],
        };
        let set = |n: &str, v: &str| {
            let mut s = Step::new(id::SET_FIELD);
            s.params = StepParams::SetField {
                field: Some(of(n)),
                value: Some(names.compile(v).unwrap()),
                repetition: None,
            };
            s
        };
        let mut steps = vec![
            set("Ville", "\"A0\""),
            Step::new(id::COMMIT),
            set("Nom", "\"S\" & Get ( SortState )"),
        ];
        if away {
            let lines = d.layouts.iter().find(|x| x.name == "Lines").unwrap();
            let mut go = Step::new(id::GO_TO_LAYOUT);
            go.params = StepParams::GoToLayout {
                dest: LayoutDest::Layout(lines.id),
                animation: Default::default(),
            };
            steps.push(go);
        }
        app.engine.as_mut().unwrap().scripts = vec![Script {
            id: 1,
            name: "S".into(),
            steps,
            ..Default::default()
        }];
        let o = crate::Occ(b.id);
        let mut h = run(app);
        let off = (!keep).then_some("Keep records in sorted order");
        sort_with(&mut h, "Ville", off);
        let r = h.state_mut().found(o)[3];
        assert_eq!(h.state_mut().current_record(), Some(r));
        h.state_mut().start_run(move |e, x| e.start(x, 1, None));
        h.run_steps(3);
        let want = if keep { "S1" } else { "S2" };
        assert_eq!(values(&h, "Bills", "Nom")[r], want);
        let now = h.state_mut().found(o).clone();
        let at = if keep { 0 } else { 3 };
        assert_eq!(now[at], r, "{keep} {away}");
        if !away {
            assert_eq!(sort_state(&mut h), if keep { "1" } else { "2" });
        }
    }
}

/// FND-04 §2.8 (M07): with « Conserver l'ordre de tri » off, a changed key
/// leaves the order and `Get ( SortState )` is 2 until the next sort; on,
/// the set is sorted again and it stays 1.
#[test]
fn a_changed_key_of_a_sort_not_kept_shows_in_sort_state() {
    let state = sort_state;
    let mut h = run(bills(4, 0, 1));
    sort(&mut h, "Ville");
    assert_eq!(state(&mut h), "1");
    enter(&mut h, 101, 0);
    retype(&mut h, "V9");
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(state(&mut h), "1", "kept in order");
    sort_with(&mut h, "Ville", Some("Keep records in sorted order"));
    let order = shown(&mut h).0;
    enter(&mut h, 100, 0);
    retype(&mut h, "Other");
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(state(&mut h), "1", "not a sort key");
    enter(&mut h, 101, 0);
    retype(&mut h, "V00");
    ctrl(&mut h, Key::ArrowUp);
    assert_eq!(state(&mut h), "2");
    assert_eq!(shown(&mut h).0.len(), order.len());
    sort(&mut h, "Ville");
    assert_eq!(state(&mut h), "1");
}

pub(crate) fn wheel(h: &mut Harness<'_, App>, at: egui::Pos2, dy: f32) {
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
    // A new line: its serial on commit, given before the validation: « not
    // empty » does not refuse it (REC-06 v1.5 §2.1b).
    let not_empty = |h: &mut Harness<'static, App>, on: bool| {
        let db = &mut h.state_mut().doc.as_mut().unwrap().db;
        let t = db.tables.iter_mut().find(|t| t.name == "Lines").unwrap();
        let f = t.fields.iter_mut().find(|f| f.name == "Ser").unwrap();
        f.def.options[15] = f.def.options[15] & !8 | u8::from(on) << 3;
        assert_eq!(f.def.validation().not_empty, on);
    };
    not_empty(&mut h, true);
    enter(&mut h, 111, 1);
    typed(&mut h, "New");
    assert_eq!(values(&h, "Lines", "Ser"), ["", ""]);
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(values(&h, "Lines", "Ser"), ["", "7"], "the new line only");
    not_empty(&mut h, false);
    ctrl(&mut h, Key::ArrowUp);
    // An invalid value in a line keeps the record.
    enter(&mut h, 111, 0);
    retype(&mut h, "Too long");
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(shown(&mut h).1, "B1", "not left");
    assert!(sees(&h, "Item"), "the validation alert names the field");
    h.get_by_label(tr("Revert Field")).click();
    h.run_steps(3);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "New"]);
    assert_eq!(shown(&mut h).1, "B2", "then left");
    ctrl(&mut h, Key::ArrowUp);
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

/// Tab enters a container, nothing typed in it, and an empty portal's creation row; a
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
    typed(&mut h, "x");
    assert_eq!(values(&h, "Bills", "Ville")[0], "V2");
    key(&mut h, Key::Tab);
    typed(&mut h, "1/31/2024");
    assert_eq!(values(&h, "Bills", "Ne")[0], "1/31/2024", "after Ville");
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
        keys: vec![(field, SortOrder::Descending).into()],
    };
    h.state_mut().start_run(move |e, x| e.start_step(x, &step));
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
    a.current.insert(a.on(t), 0);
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
    h.state_mut().start_run(move |e, x| e.start_step(x, &step));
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
fn a_scripts_sort_replaces_the_kept_one_of_its_table() {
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
    let kept = h.state().kept_sorts[&h.state().on(b.base_table)].clone();
    let a = h.state_mut();
    a.kept_sorts.insert(a.on(l.base_table), kept);
    let key = FieldRef {
        to: b.id,
        field: ville,
        repetition: 1,
    };
    let mut step = Step::new(id::SORT);
    let keys = vec![(key, SortOrder::Descending).into()];
    let by = engine::SortedBy::all(b.id, &keys);
    step.params = StepParams::Sort {
        dialog: false,
        restore: true,
        keys,
    };
    let mut go = Step::new(id::GO_TO_LAYOUT);
    go.params = StepParams::GoToLayout {
        dest: LayoutDest::Layout(900),
        animation: Default::default(),
    };
    a.engine.as_mut().unwrap().scripts = vec![Script {
        id: 1,
        name: "S".into(),
        steps: vec![step, go],
        ..Default::default()
    }];
    a.last_sort
        .insert(a.on(l.base_table), vec![(item, Order::Ascending).into()]);
    a.start_run(move |e, x| e.start(x, 1, None));
    assert_eq!(a.table(), Some(l.base_table));
    // FND-04 S109: the script's order is the kept one now.
    let now = &a.kept_sorts[&a.on(b.base_table)];
    assert!(now.keep && now.is(&by));
    assert!(a.kept_sorts.contains_key(&a.on(l.base_table)));
    assert_eq!(a.last_sort[&a.on(b.base_table)], by);
    // The next run knows the other table's sort.
    let w = a.whole_window().unwrap();
    assert_eq!(w.saved[&b.id].sort, by);
    assert!(!w.saved[&b.id].sorted_now);
}

/// OnRecordRevert's script deletes the record reverted: the next record
/// keeps its values, and what was typed in the portal went back before
/// (SCR-04 §2.4), not left to that record's Revert.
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
    h.run_steps(3);
    assert_eq!(values(&h, "Bills", "Nom"), ["B2", "B3"]);
    assert_eq!(values(&h, "Lines", "Item"), ["L1"]);
    assert_eq!(values(&h, "Lines", "Ser"), [""]);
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
    h.state_mut().start_run(move |e, x| e.start(x, 1, None));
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

/// The Bills layout with a number field Note (object 102, 5 in each bill)
/// that takes 1 to 10, or another value when the user accepts it (`over`).
/// `ask`: « Save record changes automatically » off.
fn with_range(over: bool, ask: bool) -> App {
    let mut app = no_portal(bills(4, 0, 1));
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
    let mut note = FieldSpec::new("Note", DataType::Number);
    note.validation.range = Some(("1".into(), "10".into()));
    note.validation.allow_override = over;
    let note = d.db.add_field(&mut d.file, b, &note).unwrap();
    for r in 0..4 {
        d.db.set_values(b, r, &[(note, "5".into())]);
    }
    let l = &mut d.layouts[li];
    let o = l.objects.iter_mut().find(|o| o.id == 102).unwrap();
    o.field.as_mut().unwrap().1 = u64::from(note);
    if ask {
        l.options |= fmp12::layouts::setup::NO_AUTO_SAVE;
    }
    let mut l2 = l.clone();
    (l2.id, l2.name) = (90, "Other".into());
    d.layouts.push(l2.clone());
    d.db.layouts.push(l2);
    app
}

fn click(h: &mut Harness<'_, App>, label: &'static str) {
    h.get_by_label(tr(label)).click();
    h.run_steps(5);
}

/// The script steps of a menu script: it goes to the layout « Other ».
fn to_other() -> fmp12::scripts::Script {
    use fmp12::scripts::{LayoutDest, Script, Step, StepParams, id};
    let mut go = Step::new(id::GO_TO_LAYOUT);
    go.params = StepParams::GoToLayout {
        dest: LayoutDest::Layout(90),
        animation: 0,
    };
    Script {
        id: 77,
        name: "Other".into(),
        steps: vec![go],
        ..Default::default()
    }
}

/// What the user does next, and whether it was done.
type Action = (
    &'static str,
    fn(&mut Harness<'_, App>),
    fn(&mut Harness<'_, App>) -> bool,
);

const ACTIONS: [Action; 7] = [
    (
        "next",
        |h| ctrl(h, Key::ArrowDown),
        |h| h.state_mut().current_record() == Some(2),
    ),
    (
        "new",
        |h| ctrl(h, Key::N),
        |h| h.state_mut().current_record() == Some(4) && values(h, "Bills", "Nom").len() == 5,
    ),
    (
        "find",
        |h| ctrl(h, Key::F),
        |h| h.state().mode() == Mode::Find,
    ),
    (
        "preview",
        |h| ctrl(h, Key::U),
        |h| h.state().mode() == Mode::Preview,
    ),
    (
        "layout mode",
        |h| ctrl(h, Key::L),
        |h| h.state().mode() == Mode::Layout,
    ),
    (
        "close",
        |h| ctrl(h, Key::W),
        |h| h.state().window_names().len() == 1,
    ),
    (
        "script",
        |h| {
            h.state_mut().pending_script = Some(77);
            h.run_steps(4);
        },
        |h| layout(h).id == 90,
    ),
];

/// Bill B2 with `text` typed in field `id`, then `act`, in the front one of
/// two windows.
fn act_after(app: App, id: u64, text: &str, act: Action) -> Harness<'static, App> {
    let mut h = run(app);
    h.state_mut()
        .engine
        .as_mut()
        .unwrap()
        .scripts
        .push(to_other());
    h.state_mut().new_window();
    h.run_steps(4);
    assert_eq!(h.state().window_names().len(), 2);
    ctrl(&mut h, Key::ArrowDown);
    enter(&mut h, id, 0);
    retype(&mut h, text);
    (act.1)(&mut h);
    assert!(h.state().asking(), "{}: an alert", act.0);
    assert!(!(act.2)(&mut h), "{}: not done yet", act.0);
    h
}

/// Still in the record B2, its field of value `v` active: typing goes on
/// in it.
fn stays(h: &mut Harness<'_, App>, act: Action, field: &str) {
    assert!(!(act.2)(h), "{}: not done", act.0);
    assert!(h.state().editing.is_some(), "{}: open", act.0);
    retype(h, "7");
    assert_eq!(values(h, "Bills", field)[1], "7", "{}: active", act.0);
}

/// FileMaker 26, the save alert: Save and Don't Save go on with what was
/// asked, Cancel stays in the field.
#[test]
fn the_action_goes_on_after_the_save_alert() {
    for act in ACTIONS {
        let start = || act_after(with_range(true, true), 101, "Nice", act);
        let mut h = start();
        click(&mut h, "Save");
        assert!((act.2)(&mut h), "{}: Save", act.0);
        assert_eq!(values(&h, "Bills", "Ville")[1], "Nice", "{}", act.0);
        let mut h = start();
        click(&mut h, "Don't Save");
        assert!((act.2)(&mut h), "{}: Don't Save", act.0);
        assert_eq!(values(&h, "Bills", "Ville")[1], "V3", "{}", act.0);
        let mut h = start();
        click(&mut h, "Cancel");
        assert_eq!(values(&h, "Bills", "Ville")[1], "Nice", "{}", act.0);
        stays(&mut h, act, "Ville");
    }
}

/// FileMaker 26, the validation alert: Yes and Revert Field go on, No and
/// OK stay in that field.
#[test]
fn the_action_goes_on_after_the_validation_alert() {
    for act in ACTIONS {
        let start = |over| act_after(with_range(over, false), 102, "50", act);
        let mut h = start(true);
        click(&mut h, "Yes");
        assert!((act.2)(&mut h), "{}: Yes", act.0);
        assert_eq!(values(&h, "Bills", "Note")[1], "50", "{}", act.0);
        for (over, stay) in [(true, "No"), (false, "OK")] {
            let mut h = start(over);
            click(&mut h, stay);
            assert_eq!(values(&h, "Bills", "Note")[1], "50", "{}", act.0);
            stays(&mut h, act, "Note");
            let mut h = start(over);
            click(&mut h, "Revert Field");
            assert!((act.2)(&mut h), "{}: Revert Field", act.0);
            assert_eq!(values(&h, "Bills", "Note")[1], "5", "{}", act.0);
        }
    }
}

/// FileMaker 26: the save alert comes before the validation one, whose
/// Revert Field gives back that field alone. Don't Save asks nothing more.
#[test]
fn the_save_alert_comes_before_the_validation() {
    let start = |button| {
        let mut h = run(with_range(true, true));
        enter(&mut h, 101, 0);
        retype(&mut h, "Nice");
        enter(&mut h, 102, 0);
        retype(&mut h, "50");
        ctrl(&mut h, Key::ArrowDown);
        assert!(h.state().alert.is_none() && h.state().m5.ask_save);
        click(&mut h, button);
        h
    };
    let all = |h: &Harness<'_, App>| {
        let v = |f| values(h, "Bills", f)[0].clone();
        [v("Ville"), v("Note")]
    };
    let mut h = start("Don't Save");
    assert!(h.state().alert.is_none());
    assert_eq!(
        (all(&h), shown(&mut h).1),
        (["V4", "5"].map(String::from), "B2".into())
    );
    for (button, note, at) in [
        ("Yes", "50", "B2"),
        ("Revert Field", "5", "B2"),
        ("No", "50", "B1"),
    ] {
        let mut h = start("Save");
        assert!(h.state().alert.is_some(), "then the validation alert");
        click(&mut h, button);
        assert_eq!(all(&h), ["Nice", note], "{button}");
        assert_eq!(shown(&mut h).1, at, "{button}");
        assert_eq!(h.state().editing.is_some(), button == "No");
    }
}

/// FileMaker 26: after a move to another record or to Find mode, the same
/// field is the active one; New Record enters the first.
#[test]
fn the_field_stays_active_after_a_move() {
    let mut h = run(with_range(true, false));
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    ctrl(&mut h, Key::ArrowDown);
    retype(&mut h, "Oslo");
    assert_eq!(values(&h, "Bills", "Ville")[..2], ["Nice", "Oslo"]);
    ctrl(&mut h, Key::F);
    typed(&mut h, "Rome");
    let d = h.state().doc.as_ref().unwrap();
    let bills = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let ville = bills.field_by_name("Ville").unwrap().id;
    assert_eq!(
        h.state().request.get(&ville).map(String::as_str),
        Some("Rome")
    );
}

/// FileMaker 26: Tab out of an invalid field raises its alert at once. Yes
/// and Revert Field go to the next field, the record still open; No and OK
/// stay.
#[test]
fn tab_validates_the_field_left() {
    for (over, button, note, next) in [
        (true, "Yes", "50", true),
        (true, "No", "50", false),
        (true, "Revert Field", "5", true),
        (false, "OK", "50", false),
        (false, "Revert Field", "5", true),
    ] {
        let mut h = run(with_range(over, false));
        enter(&mut h, 101, 0);
        retype(&mut h, "Nice");
        key(&mut h, Key::Tab);
        retype(&mut h, "50");
        key(&mut h, Key::Tab);
        assert!(h.state().alert.is_some(), "{button}: at once");
        click(&mut h, button);
        assert_eq!(values(&h, "Bills", "Note")[0], note, "{button}");
        assert!(h.state().editing.is_some(), "{button}: still open");
        retype(&mut h, "9");
        let v = |f| values(&h, "Bills", f)[0].clone();
        let want = if next { [note, "9"] } else { ["9", ""] };
        assert_eq!([v("Note"), v("Quand")], want, "{button}");
        assert_eq!(v("Ville"), "Nice");
    }
}

/// Tab in a new record uses up no serial number on commit, even one the
/// validation refuses: the commit gives it.
#[test]
fn tab_uses_no_serial_on_commit() {
    let mut app = no_portal(bills(1, 0, 1));
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
    let mut no = FieldSpec::new("No", DataType::Number);
    no.auto_enter.serial = Some("1".into());
    no.auto_enter.serial_on_commit = true;
    no.validation.unique = true;
    let no = d.db.add_field(&mut d.file, b, &no).unwrap();
    d.db.set_values(b, 0, &[(no, "1".into())]);
    let mut h = run(app);
    ctrl(&mut h, Key::N);
    enter(&mut h, 100, 0);
    for v in ["a", "b", "c"] {
        typed(&mut h, v);
        key(&mut h, Key::Tab);
    }
    assert!(h.state().created.is_some() && h.state().alert.is_none());
    let t = h.state().doc.as_ref().unwrap().db.table(b).unwrap();
    assert_eq!(t.field(no).unwrap().def.serial_next, "1");
}

/// Quitting asks about a record that is not saved by itself, writes
/// nothing before the answer, and asks to close again after it.
#[test]
fn quitting_asks_about_the_open_record() {
    let mut h = run(with_range(true, true));
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    assert!(!h.state_mut().quit());
    assert!(!h.state_mut().quit(), "still asked");
    h.run_steps(2);
    click(&mut h, "Cancel");
    assert!(h.state().editing.is_some() && !h.state().leaving.quit);
    assert!(!h.state_mut().quit());
    h.run_steps(2);
    let modified = h.state().dirty;
    click(&mut h, "Save");
    assert!(modified && h.state().editing.is_none());
    assert_eq!(values(&h, "Bills", "Ville")[0], "Nice");
}

/// FileMaker 26: a record left open in a window stays open there, unsaved,
/// and cannot be modified in another window.
#[test]
fn a_record_open_in_a_window_is_locked_in_the_others() {
    let mut h = run(with_range(true, false));
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    let first = h.state().front_name();
    // Made behind the open one, as a script's would be.
    let mut w = h.state_mut().whole_window().unwrap();
    (w.id, w.name) = (w.id + 1, "Two".into());
    h.state_mut().engine.as_mut().unwrap().windows.push(w);
    h.state_mut().select_window("Two");
    h.run_steps(4);
    assert_eq!(h.state().front_name(), "Two");
    let ville = |h: &Harness<'_, App>| values(h, "Bills", "Ville");
    assert!(!h.state().asking());
    assert_eq!(
        ville(&h)[0],
        "V4",
        "not committed: the others see it as it was"
    );
    // The other fields of that record too.
    let (t, id) = {
        let a = h.state();
        let t = a.table().unwrap();
        (
            t,
            a.doc
                .as_ref()
                .unwrap()
                .db
                .table(t)
                .unwrap()
                .field_by_name("Nom")
                .unwrap()
                .id,
        )
    };
    let a = h.state_mut();
    a.doc
        .as_mut()
        .unwrap()
        .db
        .set_values(t, 0, &[(id, "X".into())]);
    assert!(a.undo_elsewhere(&egui::Context::default(), (t, 0)));
    assert_eq!(values(&h, "Bills", "Nom")[0], "B1");
    h.run_steps(2);
    assert!(sees(&h, "already being modified in a different window"));
    click(&mut h, "OK");
    // Another record can be.
    ctrl(&mut h, Key::ArrowDown);
    h.state_mut()
        .doc
        .as_mut()
        .unwrap()
        .db
        .set_values(t, 1, &[(id, "Y".into())]);
    // Deleting it here is refused as well.
    ctrl(&mut h, Key::ArrowUp);
    ctrl(&mut h, Key::E);
    key(&mut h, Key::Enter);
    assert_eq!(ville(&h).len(), 4);
    click(&mut h, "OK");
    // Back in the first window: the edit goes on, and is committed.
    h.state_mut().select_window(&first);
    h.run_steps(4);
    assert_eq!(ville(&h)[0], "Nice");
    assert!(h.state().editing.is_some());
    assert_eq!(values(&h, "Bills", "Nom")[1], "Y");
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(ville(&h)[0], "Nice");
    assert!(h.state().editing.is_none());
}

/// Nothing typed is lost with the edit of a window behind: quitting shows
/// its alert, its close saves it, a script that closes it too.
#[test]
fn an_edit_left_in_a_window_is_not_lost() {
    let start = |ask, id, text: &str| {
        let mut h = run(with_range(true, ask));
        let mut w = h.state_mut().whole_window().unwrap();
        (w.id, w.name) = (w.id + 1, "Two".into());
        h.state_mut().engine.as_mut().unwrap().windows.push(w);
        enter(&mut h, id, 0);
        retype(&mut h, text);
        h.state_mut().select_window("Two");
        h.run_steps(3);
        assert!(h.state().any_parked() && h.state().editing.is_none());
        h
    };
    let mut h = start(true, 101, "Nice");
    assert!(!h.state_mut().quit());
    assert_ne!(h.state().front_name(), "Two");
    h.run_steps(2);
    click(&mut h, "Save");
    assert_eq!(values(&h, "Bills", "Ville")[0], "Nice");
    // The window closed.
    let mut h = start(false, 101, "Nice");
    let first = h.state().window_names()[1].clone();
    h.state_mut().close_named(&first);
    h.run_steps(3);
    assert_eq!(h.state().window_names(), ["Two"]);
    assert_eq!(values(&h, "Bills", "Ville")[0], "Nice");
    // By a script.
    for (id, text, field, kept) in [(101, "Nice", "Ville", "Nice"), (102, "50", "Note", "5")] {
        let mut h = start(false, id, text);
        h.state_mut().with_host(|e, _| e.windows.clear());
        assert_eq!(values(&h, "Bills", field)[0], kept);
        assert_eq!(h.state().messages.len(), usize::from(id == 102), "told");
    }
}

/// FileMaker 26, Tab and Shift+Tab through one field of each kind: view
/// only, calculation and summary fields are passed; round at both ends, on
/// the same record, which is not opened.
#[test]
fn tab_enters_containers_and_selectable_fields() {
    use fmp12::schema::SummaryOp;
    use fmstore::layouts::FieldEntry;
    let mut app = no_portal(bills(3, 0, 1));
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (b, id) = (b.id, b.field_by_name("Id").unwrap().id);
    let mut add = |f: FieldSpec| d.db.add_field(&mut d.file, b, &f).unwrap();
    let mut glob = FieldSpec::new("Glob", DataType::Text);
    glob.storage.global = true;
    let mut auto = FieldSpec::new("Auto", DataType::Text);
    auto.auto_enter.prohibit_modification = true;
    let fields = [
        ("T1", add(FieldSpec::new("T1", DataType::Text))),
        ("Box", add(FieldSpec::new("Box", DataType::Container))),
        (
            "Calc",
            add(FieldSpec::calculated("Calc", DataType::Number, "1 + 1")),
        ),
        ("View", add(FieldSpec::new("View", DataType::Text))),
        ("Sel", add(FieldSpec::new("Sel", DataType::Text))),
        ("Glob", add(glob)),
        ("Auto", add(auto)),
        ("Sum", add(FieldSpec::summary("Sum", SummaryOp::Total, id))),
        ("T2", add(FieldSpec::new("T2", DataType::Text))),
    ];
    let l = &mut d.layouts[li];
    l.parts.iter_mut().find(|p| p.kind == 4).unwrap().height = 320.0;
    let model = l.objects.iter().find(|o| o.id == 100).unwrap().clone();
    l.objects = fields
        .iter()
        .enumerate()
        .map(|(i, (n, f))| {
            let mut o = model.clone();
            o.id = 200 + i as u64;
            o.bounds.top += 30.0 * i as f64;
            o.bounds.bottom += 30.0 * i as f64;
            o.field.as_mut().unwrap().1 = u64::from(*f);
            match *n {
                "View" => o.field_flags = FieldEntry::ViewOnly.store(o.field_flags, false),
                "Sel" => o.field_flags = FieldEntry::Selectable.store(o.field_flags, false),
                _ => {}
            }
            o
        })
        .collect();
    l.tab_order = (200..209).collect();
    let mut h = run(app);
    ctrl(&mut h, Key::ArrowDown);
    enter(&mut h, 200, 0);
    let active = |h: &Harness<'_, App>| {
        let f = h.state().focus_seen.clone().map_or(0, |f| f.0.field);
        fields.iter().find(|x| x.1 == f).map_or("", |x| x.0)
    };
    let walk = |h: &mut Harness<'_, App>, m: M| -> Vec<&str> {
        (0..7)
            .map(|_| {
                h.key_press_modifiers(m, Key::Tab);
                h.run_steps(4);
                active(h)
            })
            .collect()
    };
    assert_eq!(active(&h), "T1");
    let forth = ["Box", "Sel", "Glob", "Auto", "T2", "T1", "Box"];
    assert_eq!(walk(&mut h, M::NONE), forth);
    let back = ["T1", "T2", "Auto", "Glob", "Sel", "Box", "T1"];
    assert_eq!(walk(&mut h, M::SHIFT), back);
    assert_eq!(h.state().editing, None, "no record opened");
    assert_eq!(shown(&mut h).1, "B2");
    // Nothing typed goes into a container or a selectable field.
    key(&mut h, Key::Tab);
    typed(&mut h, "x");
    key(&mut h, Key::Tab);
    typed(&mut h, "y");
    // Nor into one with « Prohibit modification », which says so.
    key(&mut h, Key::Tab);
    key(&mut h, Key::Tab);
    assert_eq!(active(&h), "Auto");
    typed(&mut h, "z");
    told(&mut h, 1);
    let ctx = h.ctx.clone();
    let f = toolbar::last_focus(&ctx).unwrap();
    h.state_mut().insert_text(&ctx, f, "z");
    h.run_steps(2);
    told(&mut h, 1);
    assert_eq!(values(&h, "Bills", "Auto"), ["", "", ""]);
    assert_eq!(values(&h, "Bills", "Box"), ["", "", ""]);
    assert_eq!(values(&h, "Bills", "Sel"), ["", "", ""]);
    assert_eq!(h.state().editing, None);
}

/// FileMaker 26's wheel over a portal: with the scroll bar option its rows
/// move by a distance, the first one shown cut (one notch is 19 pt);
/// without it, they stay and the layout scrolls.
#[test]
fn the_wheel_over_a_portal() {
    let scrolled = |bar: bool| {
        let mut app = bills(2, 6, 3);
        let li = app.layout;
        let l = &mut app.doc.as_mut().unwrap().layouts[li];
        let p = l.objects.iter_mut().find(|o| o.id == 110).unwrap();
        if bar {
            p.portal_flags = portal_flags::SCROLL_BAR;
        }
        l.parts.iter_mut().find(|p| p.kind == 4).unwrap().height = 2000.0;
        let mut h = run(app);
        enter(&mut h, 112, 1);
        let field = |h: &Harness<'_, App>| {
            let mut all = h.get_all_by_role(Role::TextInput);
            all.find(|n| n.accesskit_node().is_focused())
                .unwrap()
                .rect()
        };
        let at = field(&h).center();
        wheel(&mut h, at, -40.0);
        let id = windows::body_scroll_id(h.state().wins.file, h.state().win.id);
        let body = h.ctx.data(|d| d.get_temp::<[f64; 3]>(id)).unwrap()[0];
        let rows = h.state().m8.portal_scroll.values().map(|s| s.1);
        let rows = rows.fold(0.0, f32::max);
        // The first row shown, cut by the portal's top.
        let l = layout(&h);
        let origin: egui::Pos2 = h
            .ctx
            .data(|d| d.get_temp(egui::Id::NULL.with("bc_browse_origin")))
            .unwrap();
        let p = l.objects.iter().find(|o| o.id == 110).unwrap();
        let top = origin.y + p.bounds.top as f32;
        press(&mut h, egui::pos2(origin.x + 170.0, top + 2.0));
        h.run_steps(3);
        retype(&mut h, "99");
        (body, rows, values(&h, "Lines", "Qty"))
    };
    let (body, rows, qty) = scrolled(true);
    assert_eq!(body, 0.0, "the layout stays");
    assert!((rows * 30.0 - 18.8).abs() < 0.5, "{rows}");
    assert_eq!(qty[0], "99", "the first row is still there, cut: {qty:?}");
    let (body, rows, _) = scrolled(false);
    assert!(body > 0.0 && rows == 0.0, "{body} {rows}");
}

/// Bills with « Prohibit modification » on Lock (auto-enter `abc`; `abc`
/// in the first record, empty in the second), Box (container) and Day, and
/// on Lines::Shut: objects 101, 102, 103 and the portal's 112.
fn locked() -> App {
    let mut app = bills(2, 1, 2);
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let id = |d: &Doc, n: &str| d.db.tables.iter().find(|t| t.name == n).unwrap().id;
    let (b, l) = (id(d, "Bills"), id(d, "Lines"));
    let mut add = |t, n: &str, ty, data: Option<&str>| {
        let mut f = FieldSpec::new(n, ty);
        f.auto_enter.prohibit_modification = true;
        // (The engine does not fill in auto-enter Data.)
        f.auto_enter.calculation = data.map(Into::into);
        d.db.add_field(&mut d.file, t, &f).unwrap()
    };
    let lock = add(b, "Lock", DataType::Text, Some("\"abc\""));
    let at = [
        (101, lock),
        (102, add(b, "Box", DataType::Container, None)),
        (103, add(b, "Day", DataType::Date, None)),
        (112, add(l, "Shut", DataType::Text, None)),
    ];
    d.db.set_values(b, 0, &[(lock, "abc".into())]);
    for (o, f) in at {
        let l = &mut d.layouts[li];
        let o = l.objects.iter_mut().find(|x| x.id == o).unwrap();
        o.field.as_mut().unwrap().1 = u64::from(f);
    }
    app
}

/// The « not modifiable » alert is open `n` times; it is closed.
fn told(h: &mut Harness<'_, App>, n: usize) {
    let msg = tr(editing::NOT_MODIFIABLE);
    let all: Vec<_> = h.state().messages.iter().map(|m| m.1.as_str()).collect();
    assert_eq!(all, vec![msg; n]);
    if n > 0 {
        h.get_by_label("OK").click();
        h.run_steps(5);
        assert!(h.state().messages.is_empty(), "no alert loop");
    }
}

/// The text of the field being edited.
fn editor(h: &Harness<'_, App>) -> Option<String> {
    h.query_all_by_role(Role::TextInput)
        .chain(h.query_all_by_role(Role::MultilineTextInput))
        .find(|n| n.accesskit_node().is_focused())
        .map(|n| n.accesskit_node().value().unwrap_or_default())
}

/// SCH-03 v1.4 O44, O45, O48: a character, Delete, Backspace, an input
/// method's text and Return raise one alert each and write nothing; the
/// field stays active, leaving it raises nothing, the record is not opened.
#[test]
fn typing_in_a_field_not_modifiable() {
    let mut h = run(locked());
    let ime = egui::Event::Ime(egui::ImeEvent::Commit("é".into()));
    for (view, row) in [(View::Form, 0), (View::List, 0), (View::List, 1)] {
        h.state_mut().set_view(view);
        h.run_steps(3);
        enter(&mut h, 101, row);
        let was = ["abc", ""][row];
        assert_eq!(editor(&h).as_deref(), Some(was));
        // Two characters in one frame: one alert.
        h.event(egui::Event::Text("x".into()));
        typed(&mut h, "y");
        told(&mut h, 1);
        assert_eq!(editor(&h).as_deref(), Some(was), "still active");
        h.key_press_modifiers(M::COMMAND, Key::A);
        h.run_steps(1);
        for k in [Key::Delete, Key::Backspace, Key::Enter] {
            key(&mut h, k);
            told(&mut h, 1);
        }
        h.event(ime.clone());
        h.run_steps(3);
        told(&mut h, 1);
        // Undo has nothing to bring back.
        ctrl(&mut h, Key::Z);
        assert_eq!(values(&h, "Bills", "Lock"), ["abc", ""]);
        assert_eq!(h.state().editing, None, "not opened");
        // Entered once, and left without a word.
        let f = |h: &Harness<'_, App>| h.state().m8.focus;
        assert_eq!(f(&h), Some(101));
        key(&mut h, Key::Tab);
        assert_eq!(f(&h), Some(102));
        told(&mut h, 0);
    }
    // Table view: its cell.
    h.state_mut().set_view(View::Table);
    h.run_steps(3);
    let cell = h.query_all_by_role(Role::TextInput);
    let mut cell = cell.filter(|n| n.accesskit_node().value().as_deref() == Some("abc"));
    let at = cell.next().unwrap().rect().center();
    drop(cell);
    press(&mut h, at);
    h.run_steps(3);
    for _ in 0..2 {
        typed(&mut h, "x");
        told(&mut h, 1);
        assert_eq!(editor(&h).as_deref(), Some("abc"));
    }
    key(&mut h, Key::Delete);
    told(&mut h, 1);
    assert_eq!(values(&h, "Bills", "Lock"), ["abc", ""]);
    assert_eq!(h.state().editing, None);
}

/// The same in a portal's row and in its creation row, which makes no line.
#[test]
fn typing_in_a_portal_field_not_modifiable() {
    let mut h = run(locked());
    for row in [0, 1] {
        enter(&mut h, 112, row);
        assert_eq!(editor(&h).as_deref(), Some(""));
        for _ in 0..2 {
            typed(&mut h, "x");
            told(&mut h, 1);
            assert_eq!(editor(&h).as_deref(), Some(""), "row {row}");
        }
        h.event(egui::Event::Paste("zz".into()));
        h.run_steps(3);
        told(&mut h, 0);
    }
    assert_eq!(values(&h, "Lines", "Shut"), [""]);
    assert_eq!(h.state().editing, None);
}

/// O46, O47: Paste and Cut do nothing and say nothing; Cut leaves the
/// clipboard as it was, Copy works.
#[test]
fn clipboard_in_a_field_not_modifiable() {
    let mut h = run(locked());
    let copied = |h: &mut Harness<'_, App>, e: egui::Event| {
        h.event(e);
        let mut out = Vec::new();
        for _ in 0..3 {
            h.run_steps(1);
            for c in &h.output().platform_output.commands {
                if let egui::OutputCommand::CopyText(t) = c {
                    out.push(t.clone());
                }
            }
        }
        out
    };
    enter(&mut h, 101, 0);
    h.key_press_modifiers(M::COMMAND, Key::A);
    h.run_steps(1);
    assert!(copied(&mut h, egui::Event::Cut).is_empty());
    told(&mut h, 0);
    assert!(copied(&mut h, egui::Event::Paste("zz".into())).is_empty());
    told(&mut h, 0);
    assert_eq!(copied(&mut h, egui::Event::Copy), ["abc"], "still selected");
    assert_eq!(values(&h, "Bills", "Lock"), ["abc", ""]);
    assert_eq!(h.state().editing, None);
}

/// Whether the Insert menu's item `label` is enabled.
fn insertable(h: &mut Harness<'_, App>, label: &str) -> bool {
    h.get_by_label(tr("Insert")).click();
    h.run_steps(2);
    let on = !h
        .get_by_label_contains(label)
        .accesskit_node()
        .is_disabled();
    h.key_press(Key::Escape);
    h.run_steps(3);
    on
}

/// O49, O50: the Insert menu in such a field, and in one that has not the
/// option; the index's value is refused, the shortcuts do nothing.
#[test]
fn insert_menu_in_a_field_not_modifiable() {
    let mut h = run(locked());
    let now = [
        "Current Date",
        "Current Time",
        "Current User Name",
        "From Last Visited Record",
    ];
    // The record visited last, for From Last Visited Record.
    ctrl(&mut h, Key::ArrowDown);
    ctrl(&mut h, Key::ArrowUp);
    for (o, on) in [(100, true), (101, false)] {
        for label in now {
            enter(&mut h, o, 0);
            assert_eq!(insertable(&mut h, label), on, "{label} in {o}");
        }
        enter(&mut h, o, 0);
        assert!(insertable(&mut h, "From Index"), "{o}");
    }
    enter(&mut h, 101, 0);
    for k in [Key::Minus, Key::Semicolon, Key::Quote] {
        ctrl(&mut h, k);
        told(&mut h, 0);
    }
    ctrl(&mut h, Key::I);
    h.get_all_by_label("abc").last().unwrap().click();
    h.run_steps(2);
    h.get_by_label(tr("Paste")).click();
    h.run_steps(3);
    told(&mut h, 1);
    assert_eq!(values(&h, "Bills", "Lock"), ["abc", ""]);
    assert_eq!(h.state().editing, None);
}

/// What the Insert menu puts in a field is set as what is typed: the
/// auto-enter calculations follow when the field is left, with nothing
/// typed after it; from the menu, a shortcut and the index.
#[test]
fn what_is_inserted_is_followed_as_what_is_typed() {
    for way in 0..3 {
        let mut h = run(with_autos(no_portal(bills(2, 0, 1))));
        ctrl(&mut h, Key::ArrowDown);
        ctrl(&mut h, Key::ArrowUp);
        enter(&mut h, 100, 0);
        h.key_press_modifiers(M::COMMAND, Key::A);
        h.run_steps(2);
        match way {
            0 => menu(&mut h, tr("Insert"), "From Last Visited"),
            1 => ctrl(&mut h, Key::Quote),
            _ => {
                ctrl(&mut h, Key::I);
                h.get_all_by_label("B2").last().unwrap().click();
                h.run_steps(2);
                h.get_by_label(tr("Paste")).click();
                h.run_steps(3);
            }
        }
        let nom = values(&h, "Bills", "Nom").remove(0);
        // (From the menu or the index, nothing stays selected.)
        assert_eq!(nom, if way == 1 { "B2" } else { "B1B2" }, "{way}");
        // In the field, once it is left; the menu and the index had left it.
        let now = values(&h, "Bills", "nR").remove(0);
        assert_eq!(now == "old", way == 1, "{way}: {now}");
        key(&mut h, Key::Tab);
        assert_eq!(values(&h, "Bills", "nR")[0], format!("{nom}|x"), "{way}");
    }
}

/// Under the system's settings a date inserted goes into the text of the
/// edit box, in the system's form, and is read as it is left.
#[test]
fn a_date_is_inserted_in_the_system_form() {
    for by_menu in [true, false] {
        let mut app = no_portal(bills(2, 0, 1));
        let d = app.doc.as_mut().unwrap();
        let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let (b, ne) = (b.id, b.field_by_name("Ne").unwrap().id);
        let quand = |t: &engine::Table| t.field_by_name("Quand").unwrap().id;
        let quand = d.db.table(b).map(quand).unwrap();
        let stamp = "1/31/2024 10:00:05 AM";
        let mut f = FieldSpec::new("After", DataType::Number);
        f.auto_enter.calculation = Some("GetAsNumber ( Ne )".into());
        f.auto_enter.replace_existing = true;
        d.db.add_field(&mut d.file, b, &f).unwrap();
        d.db.locale = fmp12::schema::Locale::default();
        // (From the menu or the index, nothing stays selected.)
        let was = if by_menu { "" } else { "1/2/2003" };
        d.db.set_values(b, 0, &[(ne, was.into())]);
        d.db.set_values(b, 1, &[(quand, stamp.into())]);
        let mut h = run(app);
        calc::functions::set_use_system_formats(true);
        h.run_steps(2);
        enter(&mut h, 102, 0);
        h.key_press_modifiers(M::COMMAND, Key::A);
        h.run_steps(2);
        if by_menu {
            menu(&mut h, tr("Insert"), "Current Date");
        } else {
            ctrl(&mut h, Key::Minus);
        }
        key(&mut h, Key::Tab);
        let db = &h.state().doc.as_ref().unwrap().db;
        let today = |x: &str| db.eval_source(x, b, 0, Some(0));
        let want = engine::stored_text(&today("Get ( CurrentDate )"), &db.locale);
        let day = today("GetAsNumber ( Get ( CurrentDate ) )").to_text();
        assert_eq!(values(&h, "Bills", "Ne")[0], want, "{by_menu}");
        assert_eq!(values(&h, "Bills", "After")[0], day, "{by_menu}");
        // A timestamp keeps its time.
        ctrl(&mut h, Key::ArrowDown);
        ctrl(&mut h, Key::ArrowUp);
        enter(&mut h, 103, 0);
        ctrl(&mut h, Key::Quote);
        key(&mut h, Key::Tab);
        told(&mut h, 0);
        assert_eq!(values(&h, "Bills", "Quand"), [stamp, stamp]);
        calc::functions::set_use_system_formats(false);
    }
}

/// Tab goes on from a repeating field, which the tab order holds once per
/// repetition shown.
#[test]
fn tab_leaves_a_repeating_field() {
    let mut app = no_portal(bills(2, 0, 1));
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    l.objects[0].repetitions = 3;
    l.tab_order = vec![100, 100, 100, 101, 102, 103];
    let mut h = run(app);
    enter(&mut h, 101, 0);
    let mut at = |k| {
        h.key_press_modifiers(k, Key::Tab);
        h.run_steps(4);
        h.state().m8.focus
    };
    assert_eq!(at(M::SHIFT), Some(100));
    assert_eq!(at(M::NONE), Some(101));
}

/// WEB-D1 R6: a web viewer's page is its record's, though the address is
/// the same, whatever place the record has.
#[test]
fn a_web_page_for_each_record() {
    let mut app = no_portal(bills(3, 0, 1));
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    let mut o = l.objects[0].clone();
    (o.id, o.kind, o.field) = (150, fmp12::layouts::kind::EXTERNAL, None);
    o.external = Some((fmp12::layouts::WEB_VIEWER, 0));
    o.url = Some(fmp12::save::text_literal_tokens("about:blank"));
    l.objects.push(o);
    let mut h = run(app);
    let ids = |h: &mut Harness<'_, App>| {
        crate::webview::drawn();
        h.run_steps(1);
        let mut v: Vec<_> = crate::webview::drawn().iter().map(|k| k.2).collect();
        v.dedup();
        v
    };
    let t = h.state().table().unwrap();
    let db = &h.state().doc.as_ref().unwrap().db;
    let want: Vec<_> = db.table(t).unwrap().records.iter().map(|r| r.id).collect();
    for id in want {
        assert_eq!(ids(&mut h), [[Some(id); 2]]);
        ctrl(&mut h, Key::ArrowDown);
    }
}

/// SEC-02 §2.2: Ctrl+' and, with no field active, Ctrl+C do nothing where
/// the account's menus leave out their commands.
#[test]
fn last_visited_and_copy_record_follow_the_menus() {
    use fmp12::security::{Menus, RecordAccess};
    for menus in [Menus::All, Menus::EditingOnly, Menus::Minimum] {
        let mut app = bills(3, 0, 1);
        ui_tests::restrict(&mut app, |s| {
            s.records = Some(RecordAccess::ALL);
            s.set_menus(menus);
        });
        let mut h = run(app);
        h.state_mut().engine.as_mut().unwrap().clipboard = None;
        h.event(egui::Event::Copy);
        h.run_steps(3);
        let copied = h.state().engine.as_ref().unwrap().clipboard.is_some();
        assert_eq!(copied, menus != Menus::Minimum, "{menus:?} Ctrl+C");
        h.state_mut().step_record(true);
        h.run_steps(3);
        h.state_mut().step_record(false);
        h.run_steps(3);
        let was = values(&h, "Bills", "Nom");
        enter(&mut h, 100, 0);
        ctrl(&mut h, Key::Quote);
        h.state_mut().commit_record();
        h.run_steps(3);
        let same = values(&h, "Bills", "Nom") == was;
        assert_eq!(same, menus != Menus::All, "{menus:?} Ctrl+'");
    }
}

/// O50 and 🔸 a file dropped: nothing goes into a container not
/// modifiable, by the Insert menu, its own menu or a drop.
#[test]
fn a_container_not_modifiable_takes_no_file() {
    let mut app = locked();
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
    let free = FieldSpec::new("Free", DataType::Container);
    let free = d.db.add_field(&mut d.file, b, &free).unwrap();
    let o = d.layouts[app.layout].objects.iter_mut();
    let o = o.into_iter().find(|o| o.id == 100).unwrap();
    o.field.as_mut().unwrap().1 = u64::from(free);
    let mut h = run(app);
    for (o, on) in [(100, true), (102, false)] {
        enter(&mut h, o, 0);
        for label in ["Picture…", "Audio/Video…", "PDF…", "File…"] {
            assert_eq!(insertable(&mut h, label), on, "{label} in {o}");
        }
    }
    let shown = container::shown(&h.ctx);
    let lock = values(&h, "Bills", "Box");
    let &(r, target) = shown.iter().find(|(_, t)| t.2 != free).unwrap();
    h.hover_at(r.center());
    h.run_steps(1);
    let file = ui_tests::Dropped("note.txt".into(), b"hello".to_vec());
    h.input_mut().dropped_files.push(std::sync::Arc::new(file));
    h.run_steps(3);
    told(&mut h, 1);
    // Its own menu's Insert Picture or File…: no file is asked for.
    let ctx = h.ctx.clone();
    let db = &mut h.state_mut().doc.as_mut().unwrap().db;
    assert!(!container::perform(
        &ctx,
        db,
        container::Action::Insert,
        target,
        None
    ));
    h.run_steps(3);
    told(&mut h, 1);
    assert_eq!(values(&h, "Bills", "Box"), lock);
    assert!(h.state().others.is_empty(), "not opened as a file either");
    assert_eq!(h.state().editing, None);
}

/// O51: New Record enters the tab order's first field, not modifiable, the
/// cursor after the value entered automatically.
#[test]
fn new_record_enters_a_field_not_modifiable() {
    let mut app = locked();
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    l.tab_order = vec![101, 100, 102, 103];
    let mut h = run(app);
    ctrl(&mut h, Key::N);
    assert_eq!(h.state().m8.focus, Some(101));
    assert_eq!(editor(&h).as_deref(), Some("abc"));
    let f = toolbar::last_focus(&h.ctx).unwrap();
    assert_eq!(editing::selection(&h.ctx, f.id), (3, 0));
    typed(&mut h, "x");
    told(&mut h, 1);
    assert_eq!(editor(&h).as_deref(), Some("abc"));
    assert_eq!(values(&h, "Bills", "Lock"), ["abc", "", "abc"]);
}

/// 🔸 The other controls: a value picked is refused with the same alert.
#[test]
fn controls_of_a_field_not_modifiable() {
    let app = |display| {
        let mut app = no_portal(locked());
        let d = app.doc.as_mut().unwrap();
        d.db.value_lists.push(fmp12::valuelists::ValueList {
            id: 900,
            name: "Colours".into(),
            source: fmp12::valuelists::Source::Custom("Red\rBlue".into()),
            raw: Vec::new(),
        });
        let o = d.layouts[app.layout].objects.iter_mut();
        let id = if display == 6 { 103 } else { 101 };
        let o = o.into_iter().find(|o| o.id == id).unwrap();
        o.bounds.bottom += 40.0;
        o.display = display;
        o.value_list = (display < 5).then_some(900);
        app
    };
    for display in 1..=4 {
        let mut h = run(app(display));
        if display < 3 {
            enter(&mut h, 101, 0);
        }
        h.get_by_label("Blue").click();
        h.run_steps(3);
        told(&mut h, 1);
        assert_eq!(values(&h, "Bills", "Lock"), ["abc", ""], "{display}");
        assert_eq!(h.state().editing, None);
    }
    let mut h = run(app(6));
    enter(&mut h, 103, 0);
    h.get_by_label("15").click();
    h.run_steps(3);
    told(&mut h, 1);
    assert_eq!(values(&h, "Bills", "Day"), ["", ""]);
    assert_eq!(h.state().editing, None);
}

/// The left and top edges of the painted text `s`, not cut away.
fn painted_at(h: &Harness<'_, App>, s: &str) -> Option<egui::Pos2> {
    h.output().shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Text(t)
            if t.galley.text() == s && c.clip_rect.contains(t.visual_bounding_rect().center()) =>
        {
            Some(t.pos)
        }
        _ => None,
    })
}

/// LAY-06: in a window larger than the layout, the objects go by their
/// anchors in Browse and Find mode: drawn, clicked and told by
/// GetLayoutObjectAttribute at the same place, a portal's rows with it;
/// across only in List view (v1.11 §2.6), not in Preview.
#[test]
fn objects_follow_their_anchors() {
    use fmp12::layouts::anchor::{BOTTOM, LEFT, RIGHT, TOP};
    let mut app = bills(1, 2, 2);
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let l = &mut d.layouts[i];
    let anchors = [
        (100, LEFT | TOP),
        (101, RIGHT | TOP),
        (102, LEFT | RIGHT | TOP),
        (103, TOP),
        (110, RIGHT | BOTTOM),
    ];
    for (id, a) in anchors {
        let o = l.objects.iter_mut().find(|o| o.id == id).unwrap();
        (o.options, o.name) = (a, format!("o{id}"));
    }
    l.width = 540.0;
    let height = (l.parts.iter())
        .map(|p| p.top + p.height)
        .fold(0.0, f64::max);
    let same = l.clone();
    let id = same.id;
    *d.db.layouts.iter_mut().find(|x| x.id == id).unwrap() = same;
    let mut h = run(app);
    // An odd width: a centred object goes a half point further.
    h.set_size(egui::vec2(1101.0, 1000.0));
    h.run_steps(3);
    let (w, high) = h.state().seen.content.unwrap();
    let (dx, dy) = ((w - 17.0 - 540.0) as f32, (high - height) as f32);
    assert!(dx > 100.0 && dy > 100.0, "{dx} {dy}");
    let half = (dx / 2.0).round();
    let apart =
        |h: &Harness<'_, App>, s: &str| painted_at(h, s).unwrap() - painted_at(h, "B1").unwrap();
    let portal = |h: &Harness<'_, App>| apart(h, "L1");
    let moved = portal(&h);
    assert_eq!(apart(&h, "V1").x, 130.0 + dx);
    let told = |h: &Harness<'_, App>, id: u64, what: &str| -> f32 {
        let a = h.state();
        let src = format!("GetLayoutObjectAttribute ( \"o{id}\" ; \"{what}\" )");
        let v = a
            .doc
            .as_ref()
            .unwrap()
            .db
            .eval_source(&src, a.table().unwrap(), 0, None);
        v.to_text().parse().unwrap()
    };
    let gap = |h: &Harness<'_, App>, id| told(h, id, "left") - told(h, 100, "left");
    assert_eq!(gap(&h, 101), 130.0 + dx);
    assert_eq!((gap(&h, 102), told(&h, 102, "width")), (260.0, 120.0 + dx));
    assert_eq!(
        (gap(&h, 103), told(&h, 103, "width")),
        (390.0 + half, 120.0)
    );
    assert_eq!(told(&h, 110, "top") - told(&h, 100, "top"), 40.0 + dy);
    // A click where the field now is enters it; the portal's too.
    let body = layout(&h).parts.iter().find(|p| p.kind == 4).unwrap().top as f32;
    let origin = |h: &Harness<'_, App>| -> egui::Pos2 {
        let id = egui::Id::NULL.with("bc_browse_origin");
        h.ctx.data(|d| d.get_temp(id)).unwrap()
    };
    let at = origin(&h) + egui::vec2(170.0 + dx, body + 21.0);
    press(&mut h, at);
    h.run_steps(2);
    retype(&mut h, "Moved");
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Bills", "Ville"), ["Moved"]);
    let at = origin(&h) + egui::vec2(44.0 + dx, body + dy + 65.0);
    press(&mut h, at);
    h.run_steps(2);
    retype(&mut h, "Row");
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Lines", "Item"), ["Row", "L2"]);
    // Preview and List view: as designed.
    retype(&mut h, "1");
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    assert_eq!(apart(&h, "Moved").x, 130.0);
    assert_eq!(gap(&h, 101), 130.0);
    let still = painted_at(&h, "L2").unwrap() - painted_at(&h, "B1").unwrap();
    assert!(
        moved.x - still.x > dx - 5.0 && moved.y < still.y + dy,
        "{moved} {still}"
    );
    h.state_mut().mode = Some(Mode::Browse);
    let left = told(&h, 100, "left");
    h.state_mut().set_view(View::List);
    h.run_steps(3);
    // The left edges 3 pt further, the right ones where they were.
    assert_eq!(apart(&h, "Moved").x, 127.0 + dx);
    assert_eq!(gap(&h, 101), 127.0 + dx);
    assert_eq!(told(&h, 100, "left"), left + 3.0);
    assert_eq!(told(&h, 110, "top") - told(&h, 100, "top"), 40.0);
    // A window smaller than the layout: nothing moves.
    h.state_mut().set_view(View::Form);
    h.set_size(egui::vec2(500.0, 300.0));
    h.run_steps(3);
    assert_eq!(gap(&h, 101), 130.0);
}

/// What `GetLayoutObjectAttribute` tells of object `name`.
fn told_of(h: &Harness<'_, App>, name: &str, what: &str) -> f32 {
    let a = h.state();
    let src = format!("GetLayoutObjectAttribute ( \"{name}\" ; \"{what}\" )");
    let db = &a.doc.as_ref().unwrap().db;
    let v = db.eval_source(&src, a.table().unwrap(), 0, None);
    v.to_text().parse().unwrap()
}

/// LAY-06 v1.11 §2.6 (A20–A23): a portal anchored top and bottom shows more
/// rows of the same height, clicked and typed in where they are drawn, the
/// creation row after them; its objects go by their own anchors, as a
/// group's members; a button bar's segments share its width. The layout
/// itself keeps its bounds.
#[test]
fn containers_follow_the_window() {
    use fmp12::layouts::anchor::{ALL, LEFT, RIGHT, TOP};
    let mut app = bills(1, 4, 2);
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let l = &mut d.layouts[i];
    l.width = 540.0;
    for (id, a) in [(110, ALL), (111, LEFT | TOP), (112, LEFT | RIGHT | TOP)] {
        let o = l.objects.iter_mut().find(|o| o.id == id).unwrap();
        (o.options, o.name) = (a, format!("o{id}"));
    }
    let top = l.parts.iter().find(|p| p.kind == 4).unwrap().top;
    let o = |id, kind, parent, options, [t, l, b, r]: [f64; 4]| LayoutObject {
        id,
        kind,
        parent,
        options,
        name: format!("o{id}"),
        text: Some(format!("t{id}")),
        bounds: Bounds {
            top: t,
            left: l,
            bottom: b,
            right: r,
        },
        ..Default::default()
    };
    let lt = LEFT | TOP;
    let (bar, group) = (K::BUTTON_BAR, fmstore::layouts::OBJ_GROUP);
    // In front of the portal, which grows under them.
    l.objects.splice(
        0..0,
        [
            o(120, bar, None, lt | RIGHT, [top, 320.0, top + 8.0, 440.0]),
            o(121, K::BUTTON, Some(120), lt, [1.0, 1.0, 7.0, 40.0]),
            o(122, K::BUTTON, Some(120), lt, [1.0, 40.0, 7.0, 80.0]),
            o(123, K::BUTTON, Some(120), lt, [1.0, 80.0, 7.0, 119.0]),
            o(
                130,
                group,
                None,
                lt | RIGHT,
                [top + 60.0, 330.0, top + 80.0, 530.0],
            ),
            o(131, K::TEXT, Some(130), lt | RIGHT, [0.0, 0.0, 20.0, 60.0]),
            o(132, K::TEXT, Some(130), lt, [0.0, 100.0, 20.0, 200.0]),
        ],
    );
    let same = l.clone();
    let id = same.id;
    *d.db.layouts.iter_mut().find(|x| x.id == id).unwrap() = same.clone();
    let mut h = run(app);
    h.set_size(egui::vec2(1100.0, 1000.0));
    h.run_steps(3);
    let (w, high) = h.state().seen.content.unwrap();
    let height = (same.parts.iter())
        .map(|p| p.top + p.height)
        .fold(0.0, f64::max);
    let (dx, dy) = ((w - 17.0 - 540.0) as f32, (high - height) as f32);
    assert!(dx > 100.0 && dy > 150.0, "{dx} {dy}");
    let told = |name: &str, what: &str| told_of(&h, name, what);
    assert_eq!(told("o110", "height"), 60.0 + dy);
    assert_eq!(told("o110", "width"), 300.0 + dx);
    let gap = |a: &str, b: &str| told(a, "left") - told(b, "left");
    assert_eq!((gap("o111", "o110"), told("o111", "width")), (4.0, 120.0));
    assert_eq!(
        (gap("o112", "o110"), told("o112", "width")),
        (140.0, 120.0 + dx)
    );
    assert_eq!(told("o131", "width"), 60.0 + dx);
    assert_eq!((gap("o132", "o131"), told("o132", "width")), (100.0, 100.0));
    let edges = fmstore::layouts::segment_edges(f64::from(120.0 + dx), 3);
    for (n, name) in ["o121", "o122", "o123"].into_iter().enumerate() {
        assert_eq!(gap(name, "o120"), edges[n] as f32);
        assert_eq!(told(name, "width"), (edges[n + 1] - edges[n]) as f32);
    }
    // Four rows where two were designed, and the one creating a record.
    let at = |h: &Harness<'_, App>, s: &str| painted_at(h, s).unwrap_or_else(|| panic!("no {s}"));
    let (one, four) = (at(&h, "L1"), at(&h, "L4"));
    assert_eq!(four - one, egui::vec2(0.0, 90.0));
    assert_eq!(at(&h, "t132").x - at(&h, "t131").x, 100.0);
    // Its right end, beyond the designed one, is the field's.
    press(&mut h, four + egui::vec2(4.0, 4.0));
    h.run_steps(2);
    retype(&mut h, "Four");
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2", "L3", "Four"]);
    press(&mut h, one + egui::vec2(136.0 + 100.0 + dx, 124.0));
    h.run_steps(2);
    typed(&mut h, "9");
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Lines", "Item").len(), 5);
    assert_eq!(values(&h, "Lines", "Qty")[4], "9");
    let kept = &h.state().doc.as_ref().unwrap().layouts[h.state().layout];
    let bounds = |l: &Layout| -> Vec<_> { l.objects.iter().map(|o| o.bounds.clone()).collect() };
    assert_eq!(bounds(kept), bounds(&same));
    assert_eq!(
        kept.objects
            .iter()
            .find(|o| o.id == 110)
            .unwrap()
            .portal
            .unwrap()
            .1,
        2
    );
}

/// LAY-06 v1.11 §2.6: List view's objects stretch with the window; a click
/// on one beyond the layout's width makes its row's record the current one.
#[test]
fn list_view_rows_follow_the_window() {
    use fmp12::layouts::anchor::{LEFT, RIGHT, TOP};
    let mut app = no_portal(bills(3, 1, 1));
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    l.width = 540.0;
    let text = LayoutObject {
        id: 140,
        kind: K::TEXT,
        options: RIGHT | TOP,
        text: Some("far".into()),
        ..l.objects[0].clone()
    };
    let text = LayoutObject {
        field: None,
        ..text
    };
    l.objects.push(text);
    l.objects[1].options = LEFT | RIGHT | TOP;
    // Placed beyond the layout: not shown, however wide the window.
    let mut off = l.objects.last().unwrap().clone();
    (off.id, off.options, off.text) = (141, LEFT | TOP, Some("off".into()));
    (off.bounds.left, off.bounds.right) = (600.0, 700.0);
    l.objects.push(off);
    let mut h = run(app);
    h.state_mut().set_view(View::List);
    h.set_size(egui::vec2(1300.0, 700.0));
    h.run_steps(3);
    assert_eq!(h.state_mut().current_record(), Some(0));
    let far = painted_at(&h, "far").unwrap();
    let row = painted_at(&h, "B2").unwrap() - painted_at(&h, "B1").unwrap();
    assert!(far.x - painted_at(&h, "B1").unwrap().x > 540.0);
    assert_eq!(painted_at(&h, "off"), None);
    press(&mut h, far + row + egui::vec2(2.0, 2.0));
    h.run_steps(3);
    assert_eq!(h.state_mut().current_record(), Some(1));
}

/// Preview draws a portal's rows, those the PDF prints: as many as it
/// has rows, by its sort, each object at its place in the row.
#[test]
fn preview_draws_portal_rows() {
    let mut app = bills(1, 3, 2);
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let qty = d.db.tables.iter().find(|t| t.name == "Lines").unwrap();
    let qty = qty.field_by_name("Qty").unwrap().id;
    let portal = d.layouts[i].objects.iter_mut().find(|o| o.id == 110);
    let portal = portal.unwrap();
    let to = (portal.portal.unwrap().0 & 0xFFF) as u32;
    let key = fmp12::graph::SortKey::new(to, qty, fmp12::scripts::SortOrder::Descending);
    portal.portal_sort = vec![key];
    let mut h = run(app);
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    let at = |s| painted_at(&h, s);
    let (three, two) = (at("L3").expect("row 1"), at("L2").expect("row 2"));
    assert_eq!(at("L1"), None, "two rows only");
    assert_eq!(two - three, egui::vec2(0.0, 30.0));
    assert!(at("3").expect("Qty").x > three.x + 100.0);
}

/// In a portal row, Preview and the PDF show another table's field through
/// its relationship from the row's record (not that table's record of the
/// same rank), and replace a text's merge fields and a button's label
/// calculation for the row.
#[test]
fn portal_rows_print_their_own_records_values() {
    let mut app = bills(3, 3, 3);
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let nom = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let nom = nom.field_by_name("Nom").unwrap().id;
    let names = script::text::Names {
        db: &d.db,
        scripts: &[],
    };
    let label = names.compile_typed("\"b\" & Lines::Item").unwrap().0;
    let l = &mut d.layouts[i];
    let bto = l.objects[0].field.unwrap().0;
    let parent = l.objects.iter_mut().find(|o| o.id == 112).unwrap();
    parent.field = Some((bto, u64::from(nom), 1));
    let own = |id, kind, left| LayoutObject {
        id,
        kind,
        bounds: Bounds {
            top: 4.0,
            left,
            bottom: 26.0,
            right: left + 60.0,
        },
        parent: Some(110),
        ..Default::default()
    };
    l.objects.push(LayoutObject {
        text: Some("m<<Item>>".into()),
        ..own(113, K::TEXT, 180.0)
    });
    l.objects.push(LayoutObject {
        label: Some(label),
        ..own(114, K::BUTTON, 240.0)
    });
    let (id, objects) = (l.id, l.objects.clone());
    let kept = d.db.layouts.iter_mut().find(|x| x.id == id).unwrap();
    kept.objects = objects;
    let mut h = run(app);
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    let y = |s: &str| painted_at(&h, s).unwrap_or_else(|| panic!("no {s}")).y;
    let painted = |s: &str| {
        let shapes = h.output().shapes.iter();
        let same = shapes.filter(|c| match &c.shape {
            egui::Shape::Text(t) => t.galley.text() == s,
            _ => false,
        });
        same.count()
    };
    // Each bill's own field, and bill 1's three rows.
    assert_eq!([painted("B1"), painted("B2")], [4, 1]);
    assert_eq!([painted("bL1"), painted("bL3")], [1, 1]);
    for s in ["m", "b"] {
        assert_eq!(y(&format!("{s}L3")) - y(&format!("{s}L1")), 60.0);
    }
}

/// A popover button's label wraps.
#[test]
fn a_popover_buttons_label_wraps() {
    let mut app = bills(1, 0, 1);
    let i = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[i];
    let text = "Show all the members";
    l.objects = vec![LayoutObject {
        id: 120,
        kind: K::POPOVER_BUTTON,
        bounds: Bounds {
            top: 20.0,
            left: 10.0,
            bottom: 90.0,
            right: 70.0,
        },
        text: Some(text.into()),
        ..Default::default()
    }];
    l.tab_order.clear();
    let h = run(app);
    // (Each line is a text of its own.)
    let line = |c: &egui::epaint::ClippedShape| match &c.shape {
        egui::Shape::Text(t) if t.galley.text().len() > 1 && text.contains(t.galley.text()) => {
            Some(t.pos.y.round())
        }
        _ => None,
    };
    let mut lines: Vec<_> = h.output().shapes.iter().filter_map(line).collect();
    lines.dedup();
    assert!(lines.len() > 1 && lines.is_sorted(), "{lines:?}");
}

/// An open popover is drawn in one piece beside its button, also where its
/// button's anchors take it level with the place the bottom navigation part
/// has in the layout.
#[test]
fn anchored_popover_stays_in_one_piece() {
    use fmp12::layouts::{Part, anchor, part};
    let mut app = bills(1, 0, 1);
    let i = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[i];
    let p = |kind, top, height| Part {
        kind,
        top,
        height,
        ..Default::default()
    };
    l.parts = vec![
        p(part::BODY, 0.0, 400.0),
        p(part::BOTTOM_NAVIGATION, 400.0, 40.0),
    ];
    let o = |id, kind, top, height, text: Option<&str>| LayoutObject {
        id,
        kind,
        bounds: Bounds {
            top,
            left: 10.0,
            bottom: top + height,
            right: 110.0,
        },
        text: text.map(Into::into),
        options: anchor::LEFT | anchor::TOP,
        ..Default::default()
    };
    let inside = |o| LayoutObject {
        parent: Some(121),
        ..o
    };
    l.objects = vec![
        LayoutObject {
            popover: Some(121),
            options: anchor::LEFT | anchor::BOTTOM,
            ..o(120, K::POPOVER_BUTTON, 20.0, 22.0, Some("More"))
        },
        LayoutObject {
            popover: Some(120),
            popover_side: 1,
            flags: fmp12::layouts::popover::NO_TITLE_BAR,
            ..o(121, K::POPOVER, 60.0, 150.0, None)
        },
        inside(o(122, K::TEXT, 1.0, 20.0, Some("upper"))),
        inside(o(123, K::TEXT, 61.0, 20.0, Some("lower"))),
    ];
    l.tab_order.clear();
    let mut h = run(app);
    // The content area 820 pt high: the button at 400.
    h.set_size(egui::vec2(1000.0, 1000.0));
    h.run_steps(3);
    let high = h.state().seen.content.unwrap().1 as f32;
    h.set_size(egui::vec2(1000.0, 1820.0 - high));
    h.run_steps(3);
    let button = h.get_by_label("More").rect();
    press(&mut h, button.center());
    h.run_steps(3);
    assert_eq!(h.state().objs.popover, Some(121));
    let at = |s| painted_at(&h, s).unwrap_or_else(|| panic!("no {s}"));
    let (upper, lower) = (at("upper"), at("lower"));
    assert_eq!(lower - upper, egui::vec2(0.0, 60.0), "{upper} {lower}");
    let gap = upper.y - button.bottom();
    assert!((0.0..40.0).contains(&gap), "{gap}: beside its button");
}

/// APP-09 §2.10.1: in an open popover Tab goes round its own fields, and
/// Escape closes it.
#[test]
fn tab_goes_round_an_open_popover() {
    let mut app = no_portal(bills(1, 0, 1));
    let i = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[i];
    for (n, o) in l.objects.iter_mut().enumerate() {
        if matches!(o.id, 101 | 102) {
            o.parent = Some(121);
            let top = 30.0 * n as f64;
            (o.bounds.top, o.bounds.left) = (top, 5.0);
            (o.bounds.bottom, o.bounds.right) = (top + 20.0, 95.0);
        }
    }
    let o = |id, kind, top, height| LayoutObject {
        id,
        kind,
        bounds: Bounds {
            top,
            left: 10.0,
            bottom: top + height,
            right: 110.0,
        },
        ..Default::default()
    };
    l.objects.push(LayoutObject {
        popover: Some(121),
        text: Some("More".into()),
        ..o(120, K::POPOVER_BUTTON, 60.0, 22.0)
    });
    l.objects.push(LayoutObject {
        popover: Some(120),
        popover_side: 1,
        ..o(121, K::POPOVER, 90.0, 150.0)
    });
    let mut h = run(app);
    let at = h.get_by_label("More").rect().center();
    press(&mut h, at);
    h.run_steps(3);
    let now = |h: &Harness<'_, App>| (h.state().objs.popover, h.state().objs.focus);
    assert_eq!(now(&h), (Some(121), None));
    for id in [101, 102, 101, 102] {
        key(&mut h, Key::Tab);
        assert_eq!(now(&h), (Some(121), Some(id)));
    }
    key(&mut h, Key::Escape);
    assert_eq!(now(&h).0, None);
}

/// Bills with `Ville` (101) and Lines::Item (111) as drop-down lists on
/// `Colours` (Red, Blue, Black) and `Id` (102) on `Bills`, the bills' Id
/// shown by their Nom; `Ville` a member of `Colours`, with field flags
/// `flags` added.
fn drop_downs(flags: u64) -> App {
    use fmp12::valuelists::Source;
    let mut app = bills(2, 1, 2);
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let f = |n: &str| b.field_by_name(n).unwrap().id;
    let (t, id, nom, ville) = (b.id, f("Id"), f("Nom"), f("Ville"));
    let to = d.db.occurrences.iter().find(|o| o.name == "Bills").unwrap();
    let names = Source::Field {
        to: to.id,
        field: id,
        second: Some((to.id, nom)),
        second_only: true,
        sort_by_second: true,
        related_from: None,
        resort: None,
    };
    let colours = Source::Custom("Red\rBlue\rBlack".into());
    let colours = (d.db.add_value_list(&mut d.file, "Colours", &colours)).unwrap();
    let names = d.db.add_value_list(&mut d.file, "Bills", &names).unwrap();
    let ed = fmp12::schema_edit::Editor::open(&d.file).unwrap();
    let mut spec = ed.field_spec(t, ville).unwrap();
    spec.validation.value_list = Some(colours);
    d.db.set_field(&mut d.file, t, ville, &spec).unwrap();
    d.db.set_values(t, 0, &[(ville, "Red".into())]);
    let l = &mut d.layouts[li];
    for (o, list) in [(101, colours), (102, names), (111, colours)] {
        let o = l.objects.iter_mut().find(|x| x.id == o).unwrap();
        o.display = 1;
        o.value_list = Some(list);
        o.field_flags |= flags;
        if o.id == 102 {
            o.field.as_mut().unwrap().1 = u64::from(id);
        }
    }
    app
}

/// LAY-15 §2's value list.
const LISTE: [&str; 20] = [
    "Un",
    "Deux",
    "Trois",
    "Quatre",
    "Cinq",
    "Six",
    "Sept",
    "Huit",
    "Neuf",
    "Dix",
    "Onze",
    "Douze",
    "Treize",
    "Quatorze",
    "Quinze",
    "Seize",
    "Une",
    "Deuxième",
    "Trente",
    "Quarante",
];

/// [`drop_downs`] with `Ville` (101) on the list `Liste`, control style
/// `display`, field flags `flags` added, its value `value`.
fn liste(display: u64, flags: u64, value: &str) -> App {
    let mut app = drop_downs(0);
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let source = fmp12::valuelists::Source::Custom(LISTE.join("\r"));
    let vl = (d.db.add_value_list(&mut d.file, "Liste", &source)).unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (t, ville) = (b.id, b.field_by_name("Ville").unwrap().id);
    let ed = fmp12::schema_edit::Editor::open(&d.file).unwrap();
    let mut spec = ed.field_spec(t, ville).unwrap();
    spec.validation.value_list = None;
    d.db.set_field(&mut d.file, t, ville, &spec).unwrap();
    d.db.set_values(t, 0, &[(ville, value.into())]);
    let o = d.layouts[li].objects.iter_mut().find(|x| x.id == 101);
    let o = o.unwrap();
    (o.display, o.value_list) = (display, Some(vl));
    o.field_flags |= flags;
    app
}

fn ville(h: &Harness<'_, App>) -> String {
    values(h, "Bills", "Ville")[0].clone()
}

/// The rows drawn of the open list, top to bottom, and the highlighted one.
fn rows(h: &Harness<'_, App>) -> (Vec<String>, Option<String>) {
    let more = ["Red", "Blue", "Black", "Vingt", "Edit…", "Other…"];
    let known = |l: &str| LISTE.contains(&l) || more.contains(&l);
    let mut all: Vec<_> = (h.query_all_by_role(Role::Button))
        .filter_map(|n| Some((n.accesskit_node().label()?, n)))
        .filter(|(l, _)| known(l))
        .collect();
    all.sort_by(|a, b| a.1.rect().top().total_cmp(&b.1.rect().top()));
    let on = |n: &egui_kittest::Node<'_>| {
        n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
    };
    let hand = all.iter().find(|(_, n)| on(n)).map(|x| x.0.clone());
    (all.into_iter().map(|x| x.0).collect(), hand)
}

fn at_hand(h: &Harness<'_, App>) -> String {
    rows(h).1.unwrap_or_default()
}

fn is_open(h: &Harness<'_, App>) -> bool {
    !rows(h).0.is_empty()
}

/// A click on the arrow of the first list.
fn arrow(h: &mut Harness<'_, App>) {
    let all = h.get_all_by_label(controls::t("Show List"));
    let at = all.map(|n| n.rect().center());
    let at = at.min_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap());
    press(h, at.unwrap());
    h.run_steps(3);
}

/// The selection of the field entered: its start, its length.
fn selected(h: &Harness<'_, App>) -> (usize, usize) {
    let f = toolbar::last_focus(&h.ctx).unwrap();
    editing::selection(&h.ctx, f.id)
}

fn click_row(h: &mut Harness<'_, App>, label: &str) {
    h.get_by_role_and_label(Role::Button, label).click();
    h.run_steps(5);
}

/// LAY-15 L01–L14, L30: the open list. Typing moves the highlight, Return
/// and a click take it and leave the field, Tab and Escape do not take it.
#[test]
fn an_open_drop_down_list() {
    let mut h = run(liste(1, ff::ARROW, ""));
    enter(&mut h, 101, 0);
    assert_eq!(editor(&h).as_deref(), Some(""), "L01");
    assert!(!is_open(&h), "L01");
    arrow(&mut h);
    let all = rows(&h);
    assert_eq!(
        (all.0, all.1),
        (LISTE.map(String::from).to_vec(), None),
        "L02"
    );
    assert!(crate::webview::covered(&h.ctx), "no web viewer over it");
    // 🔸 Nothing highlighted: Return only closes the list.
    key(&mut h, Key::Enter);
    assert_eq!((ville(&h).as_str(), is_open(&h)), ("", false));
    assert_eq!(h.state().m8.focus, Some(101));
    assert!(!crate::webview::covered(&h.ctx));
    arrow(&mut h);
    typed(&mut h, "D");
    assert_eq!(
        (at_hand(&h).as_str(), ville(&h).as_str()),
        ("Deux", ""),
        "L03"
    );
    h.run_steps(5);
    typed(&mut h, "o");
    assert_eq!(at_hand(&h), "Onze", "L04");
    key(&mut h, Key::Enter);
    assert_eq!((ville(&h).as_str(), is_open(&h)), ("Onze", false), "L05");
    assert_eq!(h.state().m8.focus, Some(102), "L05");
    key(&mut h, Key::Escape);

    arrow(&mut h);
    assert_eq!((at_hand(&h).as_str(), selected(&h)), ("Onze", (0, 4)));
    for c in ["D", "o"] {
        h.event(egui::Event::Text(c.into()));
    }
    h.run_steps(3);
    assert_eq!(at_hand(&h), "Douze", "L06");
    // What would change the text does not.
    key(&mut h, Key::Backspace);
    key(&mut h, Key::Escape);
    assert_eq!((ville(&h).as_str(), is_open(&h)), ("Onze", false), "L07");
    assert_eq!(editor(&h).as_deref(), Some("Onze"), "L07");
    assert_eq!(selected(&h), (0, 4), "L07");
    key(&mut h, Key::ArrowDown);
    assert!(!is_open(&h), "L14");
    arrow(&mut h);
    typed(&mut h, "Z");
    key(&mut h, Key::Enter);
    assert_eq!(ville(&h), "Quarante", "L08");
    arrow(&mut h);
    for (c, want) in [
        ("A", "Cinq"),
        ("E", "Huit"),
        ("R", "Seize"),
        ("P", "Quarante"),
        ("Q", "Quarante"),
        ("T", "Treize"),
    ] {
        h.run_steps(5);
        typed(&mut h, c);
        assert_eq!(at_hand(&h), want, "L09 {c}");
    }

    let mut h = run(liste(1, ff::ARROW, "Six"));
    arrow(&mut h);
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::ArrowDown);
    assert_eq!(at_hand(&h), "Huit", "L10");
    key(&mut h, Key::Tab);
    assert_eq!((ville(&h).as_str(), is_open(&h)), ("Six", false), "L11");
    assert_eq!(h.state().m8.focus, Some(102), "L11");
    key(&mut h, Key::Escape);
    arrow(&mut h);
    key(&mut h, Key::ArrowUp);
    key(&mut h, Key::Enter);
    assert_eq!(ville(&h), "Cinq", "L12");
    arrow(&mut h);
    click_row(&mut h, "Trois");
    assert_eq!(ville(&h), "Trois", "L13");
    assert_eq!(h.state().m8.focus, Some(102), "L13");
    assert!(editor(&h).is_some(), "L13");
    // *Bas* on the last row stays there; the arrow closes the list.
    arrow(&mut h);
    key(&mut h, Key::End);
    key(&mut h, Key::ArrowDown);
    assert_eq!(at_hand(&h), "Quarante");
    arrow(&mut h);
    assert!(!is_open(&h));

    let mut h = run(liste(1, 0, "Six"));
    enter(&mut h, 101, 0);
    assert_eq!((at_hand(&h).as_str(), selected(&h)), ("Six", (0, 3)), "L30");
    let arrows = h.query_all_by_label(controls::t("Show List"));
    assert_eq!(arrows.count(), 0, "L30");
}

/// LAY-15 L15–L20: typing in a closed list.
#[test]
fn a_closed_drop_down_list() {
    let mut h = run(liste(1, ff::ARROW, "Six"));
    enter(&mut h, 101, 0);
    retype(&mut h, "Tr");
    assert_eq!(ville(&h), "Tr");
    key(&mut h, Key::Enter);
    assert_eq!((ville(&h).as_str(), is_open(&h)), ("Tr\r", false), "L15");

    let auto = || run(liste(1, ff::ARROW | ff::AUTO_COMPLETE, "Six"));
    let mut h = auto();
    enter(&mut h, 101, 0);
    retype(&mut h, "T");
    assert_eq!((ville(&h).as_str(), selected(&h)), ("Trois", (1, 4)), "L16");
    typed(&mut h, "r");
    assert_eq!((ville(&h).as_str(), selected(&h)), ("Trois", (2, 3)), "L16");
    typed(&mut h, "e");
    assert_eq!(
        (ville(&h).as_str(), selected(&h)),
        ("Treize", (3, 3)),
        "L16"
    );
    assert!(!is_open(&h));
    key(&mut h, Key::Tab);
    assert_eq!(ville(&h), "Treize", "L17");
    assert_eq!(h.state().m8.focus, Some(102), "L17");

    enter(&mut h, 101, 0);
    retype(&mut h, "q");
    assert_eq!(editor(&h).as_deref(), Some("quatre"), "L18");
    key(&mut h, Key::Enter);
    assert_eq!(ville(&h), "Quatre", "L18");
    assert_eq!(editor(&h).as_deref(), Some("Quatre"), "L18: still in it");
    // Backspace takes the completion away; Tab gives it its own case.
    retype(&mut h, "q");
    key(&mut h, Key::Backspace);
    assert_eq!(ville(&h), "q");
    retype(&mut h, "q");
    key(&mut h, Key::Tab);
    assert_eq!(ville(&h), "Quatre");
    for (text, want) in [("Z", "Z"), ("Deux", "Deux")] {
        enter(&mut h, 101, 0);
        retype(&mut h, text);
        key(&mut h, Key::Tab);
        assert_eq!(ville(&h), want, "L19, L20");
    }
}

/// LAY-15 L21–L25: « Edit… » and its dialog, in Browse and Find mode; the
/// account's right to the list. A pick in Find mode goes on as Tab does.
#[test]
fn a_value_list_edited_from_its_field() {
    let mut h = run(liste(1, ff::ARROW | ff::EDIT_VALUES, "Six"));
    arrow(&mut h);
    assert_eq!(rows(&h).0.last().unwrap(), "Edit…", "L21");
    click_row(&mut h, "Edit…");
    assert!(sees(&h, "Edit Value List \"Liste\""), "L22");
    assert_eq!(editor(&h), Some(LISTE.join("\n")), "L22");
    typed(&mut h, "\nVingt");
    h.get_by_label("OK").click();
    h.run_steps(4);
    assert_eq!(ville(&h), "Six", "L23");
    // By the keyboard, and cancelled.
    arrow(&mut h);
    let all = rows(&h).0;
    assert_eq!(all[all.len() - 3..], ["Quarante", "Vingt", "Edit…"], "L23");
    key(&mut h, Key::End);
    key(&mut h, Key::Enter);
    typed(&mut h, "x");
    h.get_by_label("Cancel").click();
    h.run_steps(4);
    assert_eq!(ville(&h), "Six");

    ctrl(&mut h, Key::F);
    assert_eq!(h.state().mode(), Mode::Find);
    arrow(&mut h);
    assert_eq!(rows(&h), (all, None), "L24");
    click_row(&mut h, "Edit…");
    assert!(sees(&h, "Edit Value List \"Liste\""), "L24");
    h.get_by_label("Cancel").click();
    h.run_steps(4);
    arrow(&mut h);
    click_row(&mut h, "Trois");
    let request = |h: &Harness<'_, App>| h.state().request.values().cloned().collect::<Vec<_>>();
    let filled = |h: &Harness<'_, App>| {
        let r = request(h);
        r.into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>()
    };
    assert_eq!(filled(&h), ["Trois"], "L25");
    assert!(!is_open(&h) || at_hand(&h).is_empty());
    let next = crate::focused_object(&h.ctx);
    assert_eq!(next, Some(102), "L25");
    assert!(editor(&h).is_some(), "L25: in the next field");

    // Only seen, or not at all: no « Edit… ».
    use fmp12::security::{NO_ACCESS, VALUE_LISTS, VIEW_ONLY};
    for (access, n) in [(VIEW_ONLY, 20), (NO_ACCESS, 0)] {
        let mut app = liste(1, ff::ARROW | ff::EDIT_VALUES, "Six");
        let lists = &app.doc.as_ref().unwrap().db.value_lists;
        let vl = lists.iter().find(|v| v.name == "Liste").unwrap().id;
        crate::ui_tests::restrict(&mut app, |s| {
            s.set_item(VALUE_LISTS, Some(vl), access, 0);
            for t in s.tables.values_mut() {
                t.access = fmp12::security::RecordAccess::ALL;
            }
        });
        let mut h = run(app);
        ctrl(&mut h, Key::F);
        arrow(&mut h);
        assert_eq!(rows(&h).0.len(), n);
    }
}

/// LAY-15 L26–L28: a pop-up menu over its field, with « Other… » and its
/// dialog, in Browse and Find mode; it keeps the focus.
#[test]
fn a_pop_up_menu_with_other_values() {
    let mut h = run(liste(2, ff::ARROW | ff::OTHER, "Deux"));
    let field = |h: &Harness<'_, App>| {
        let all = h.query_all_by_role(Role::ComboBox);
        let mut all = all.filter(|n| n.rect().width() < 130.0 && n.rect().width() > 100.0);
        let n = all.next().unwrap();
        (n.rect(), n.accesskit_node().is_focused())
    };
    enter(&mut h, 101, 0);
    let (r, _) = field(&h);
    assert_eq!(at_hand(&h), "Deux", "L26");
    let first = h.get_by_role_and_label(Role::Button, "Un").rect();
    assert!(r.contains(first.center()), "L26: {first:?} over {r:?}");
    key(&mut h, Key::End);
    assert_eq!(rows(&h).0.last().unwrap(), "Other…", "L26");
    click_row(&mut h, "Other…");
    assert_eq!(editor(&h).as_deref(), Some("Deux"), "L28");
    h.key_press_modifiers(M::COMMAND, Key::A);
    typed(&mut h, "Hors liste");
    h.get_by_label("OK").click();
    h.run_steps(4);
    assert_eq!(
        (ville(&h).as_str(), field(&h).1),
        ("Hors liste", true),
        "L28"
    );
    // Tab goes on from it.
    key(&mut h, Key::Tab);
    assert_eq!(h.state().m8.focus, Some(102));

    assert_eq!(h.state().objs.focus, Some(102));

    ctrl(&mut h, Key::F);
    enter(&mut h, 101, 0);
    assert_eq!(at_hand(&h), "");
    // Return picks there, it does not find.
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::Enter);
    assert_eq!(h.state().mode(), Mode::Find);
    assert!(h.state().request.values().any(|s| s == "Un"));
    h.state_mut().request.clear();
    h.run_steps(2);
    enter(&mut h, 101, 0);
    key(&mut h, Key::End);
    click_row(&mut h, "Other…");
    assert_eq!(editor(&h).as_deref(), Some(""), "L27");
    typed(&mut h, "Tr*");
    h.get_by_label("OK").click();
    h.run_steps(4);
    let r = h.state().request.values().any(|s| s == "Tr*");
    assert_eq!((r, field(&h).1), (true, true), "L27");
}

/// The list gets shorter while its menu is open (a script, another
/// window): Return on a row no longer there picks nothing.
#[test]
fn a_list_shortened_while_open() {
    let mut h = run(liste(2, ff::ARROW, "Six"));
    enter(&mut h, 101, 0);
    key(&mut h, Key::End);
    assert_eq!(at_hand(&h), "Quarante");
    let d = h.state_mut().doc.as_mut().unwrap();
    let vl = d.db.value_lists.iter().find(|v| v.name == "Liste").unwrap();
    let (id, short) = (vl.id, fmp12::valuelists::Source::Custom("Un\rDeux".into()));
    (d.db.set_value_list(&mut d.file, id, "Liste", &short)).unwrap();
    d.related_cache.refresh(&d.db);
    key(&mut h, Key::Enter);
    assert_eq!(ville(&h), "Six");
}

/// LAY-15 L29, L31, L32: the options in the Inspector.
#[test]
fn list_options_in_the_inspector() {
    let mut h = run(liste(1, 0, ""));
    ctrl(&mut h, Key::L);
    let designer = |h: &mut Harness<'_, App>, display: u64, flags: u64| {
        let ds = h.state_mut().designer.as_mut().unwrap();
        ds.select([101]);
        let o = ds.layout.objects.iter_mut().find(|o| o.id == 101).unwrap();
        (o.display, o.field_flags) = (display, flags);
        h.run_steps(2);
    };
    designer(&mut h, 1, 0x20);
    h.get_by_label(tr("Data")).click();
    h.run_steps(2);
    h.get_by_label(design::panes::t("Field")).click();
    h.run_steps(2);
    let on = |h: &Harness<'_, App>, label: &str| {
        let n = h.get_by_label(design::panes::t(label.to_string().leak()));
        n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
    };
    let arrow = "Include arrow to show and hide list";
    for (flags, want) in [(0x80020, false), (0x420, true), (0x20, false)] {
        designer(&mut h, 1, flags);
        assert_eq!(on(&h, arrow), want, "L29 {flags:#x}");
    }
    let tick = |h: &mut Harness<'_, App>, label: &str| {
        h.get_by_label(label).click();
        h.run_steps(2);
        let ds = h.state().designer.as_ref().unwrap();
        let o = ds.layout.objects.iter().find(|o| o.id == 101).unwrap();
        o.field_flags
    };
    designer(&mut h, 1, 0x80420);
    assert_eq!(
        tick(&mut h, "Auto-complete using value list"),
        0x80C20,
        "L31"
    );
    assert_eq!(tick(&mut h, "Allow editing of value list"), 0x80C28, "L31");
    designer(&mut h, 2, 0x80420);
    assert_eq!(tick(&mut h, "Allow entry of other values"), 0x80421, "L32");
}

/// A layout left with its list open does not keep the web viewers hidden.
#[test]
fn a_drop_down_list_gone_with_its_layout() {
    let mut h = run(drop_downs(0));
    enter(&mut h, 101, 0);
    assert_eq!(rows(&h).0.len(), 3);
    let app = h.state_mut();
    let l = app.layout;
    app.doc.as_mut().unwrap().layouts[l].objects.clear();
    h.run_steps(4);
    assert!(!crate::webview::covered(&h.ctx));
}

/// The triggers of a field left by a pick: each once, in order; a keystroke
/// refused leaves the highlight, a refused save the field.
#[test]
fn a_drop_down_list_and_its_triggers() {
    use crate::trigger_tests::{on_object, script, trigger};
    let mut app = drop_downs(ff::FO_NEXT_RETURN);
    let keys = "Get ( TriggerKeystroke ) <> \"b\"";
    script(&mut app, 90, "k", "1", Some(keys));
    for (id, ev, letter) in [
        (91, event::OBJECT_MODIFY, "M"),
        (92, event::OBJECT_VALIDATE, "V"),
        (94, event::OBJECT_EXIT, "X"),
    ] {
        script(&mut app, id, "log", &format!("$$log & \"{letter}\""), None);
        on_object(&mut app, 101, trigger(ev, id));
    }
    script(&mut app, 93, "log", "$$log & \"S\"", Some("$$stop <> 1"));
    on_object(&mut app, 101, trigger(event::OBJECT_SAVE, 93));
    on_object(&mut app, 101, trigger(event::OBJECT_KEYSTROKE, 90));
    let mut h = run(app);
    let set = |h: &mut Harness<'_, App>, n: i64| {
        let g = &mut h.state_mut().engine.as_mut().unwrap().session.globals;
        g.insert(("$$stop".into(), 1), calc::Value::int(n));
        g.remove(&("$$log".into(), 1));
    };
    let log = |h: &Harness<'_, App>| {
        let g = &h.state().engine.as_ref().unwrap().session.globals;
        g.get(&("$$log".into(), 1)).map(|v| v.to_text())
    };
    enter(&mut h, 101, 0);
    typed(&mut h, "b");
    assert_eq!(at_hand(&h), "Red", "refused");
    set(&mut h, 1);
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::Enter);
    assert_eq!(log(&h).as_deref(), Some("MVS"));
    assert_eq!((ville(&h).as_str(), is_open(&h)), ("Blue", false));
    assert_eq!(editor(&h).as_deref(), Some("Blue"), "kept");
    assert_eq!(h.state().m8.focus, Some(101));
    set(&mut h, 0);
    key(&mut h, Key::Tab);
    assert_eq!(h.state().m8.focus, Some(102));
    key(&mut h, Key::Escape);
    set(&mut h, 0);
    enter(&mut h, 101, 0);
    click_row(&mut h, "Black");
    assert_eq!(log(&h).as_deref(), Some("MVSX"));
    assert_eq!(h.state().m8.focus, Some(102));
}

/// A field not modifiable shows its list; a pick is refused.
#[test]
fn a_drop_down_list_not_modifiable() {
    let mut app = locked();
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let colours = fmp12::valuelists::Source::Custom("Red\rBlue".into());
    let vl = (d.db.add_value_list(&mut d.file, "Colours", &colours)).unwrap();
    let o = d.layouts[li].objects.iter_mut().find(|o| o.id == 101);
    let o = o.unwrap();
    (o.display, o.value_list) = (1, Some(vl));
    let mut h = run(app);
    enter(&mut h, 101, 0);
    typed(&mut h, "r");
    told(&mut h, 0);
    assert_eq!(at_hand(&h), "Red");
    key(&mut h, Key::Enter);
    told(&mut h, 1);
    assert_eq!(values(&h, "Bills", "Lock")[0], "abc");
}

/// What a field shows follows its control and its list, on screen as on
/// paper (FileMaker Pro 26): an edit box and a drop-down list show the value
/// they hold, a pop-up menu and a set the list's second field, alone or after
/// the value. Fields nobody can enter show the same.
#[test]
fn fields_show_what_their_lists_show() {
    // Every text below the toolbar, once.
    let texts = |h: &Harness<'_, App>| {
        let shapes = h.output().shapes.iter();
        let texts = shapes.filter_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.pos.y > 100.0 => Some(t.galley.text().to_string()),
            _ => None,
        });
        texts.collect::<BTreeSet<_>>()
    };
    for (display, second_only, shown) in [
        (0, true, &["1"][..]),
        (1, true, &["1"]),
        (1, false, &["1"]),
        (2, true, &["B1"]),
        (2, false, &["1 B1"]),
        (3, true, &["B1", "B2"]),
        (3, false, &["1 B1", "2 B2"]),
        (4, true, &["B1", "B2"]),
        (4, false, &["1 B1", "2 B2"]),
    ] {
        let case = format!("display {display}, second only: {second_only}");
        let shown: BTreeSet<_> = shown.iter().map(ToString::to_string).collect();
        for entry in [true, false] {
            let mut app = drop_downs(0);
            let li = app.layout;
            let d = app.doc.as_mut().unwrap();
            let list = d.db.value_lists.iter_mut().find(|v| v.name == "Bills");
            match &mut list.unwrap().source {
                fmp12::valuelists::Source::Field { second_only: s, .. } => *s = second_only,
                _ => unreachable!(),
            }
            let l = &mut d.layouts[li];
            l.objects.retain(|o| o.id == 102);
            let o = &mut l.objects[0];
            (o.display, o.bounds.bottom) = (display, o.bounds.top + 60.0);
            if !entry {
                let view = fmstore::layouts::FieldEntry::ViewOnly;
                o.field_flags = view.store(o.field_flags, false);
            }
            let id = o.field.unwrap().1 as u32;
            let mut h = run(app);
            assert_eq!(texts(&h), shown, "{case}, entry: {entry}");
            if !entry {
                continue;
            }
            h.state_mut().set_view(View::Table);
            h.run_steps(4);
            assert!(texts(&h).is_superset(&shown), "{case}, in a table");
            h.state_mut().set_view(View::Form);
            h.run_steps(4);
            // (A drop-down list opens in the first field of a request.)
            ctrl(&mut h, Key::F);
            h.state_mut().request.insert(id, "1".into());
            h.run_steps(4);
            assert!(texts(&h).is_superset(&shown), "{case}, in Find mode");
            if display > 2 {
                ctrl(&mut h, Key::B);
                ctrl(&mut h, Key::L);
                h.run_steps(4);
                assert!(texts(&h).is_superset(&shown), "{case}, in Layout mode");
            }
        }
    }
}

/// A pop-up menu's open list shows what the closed menu shows, both fields of
/// its list too, on rows wide enough; a pick stores the first field's value.
#[test]
fn an_open_pop_up_menu_of_two_fields() {
    let mut app = drop_downs(0);
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let list = d.db.value_lists.iter_mut().find(|v| v.name == "Bills");
    match &mut list.unwrap().source {
        fmp12::valuelists::Source::Field { second_only, .. } => *second_only = false,
        _ => unreachable!(),
    }
    let bills = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (t, nom) = (bills.id, bills.field_by_name("Nom").unwrap().id);
    let long = "The second bill, with a name wider than the field";
    d.db.set_values(t, 1, &[(nom, long.into())]);
    let l = &mut d.layouts[li];
    l.objects.retain(|o| o.id == 102);
    l.objects[0].display = 2;
    let mut h = run(app);
    enter(&mut h, 102, 0);
    let row = |h: &Harness<'_, App>, v: &str| h.get_by_role_and_label(Role::Button, v).rect();
    let second = format!("2 {long}");
    let (a, b) = (row(&h, "1 B1"), row(&h, &second));
    assert!(a.width() == b.width() && a.width() > 200.0, "{a:?}, {b:?}");
    click_row(&mut h, &second);
    assert_eq!(values(&h, "Bills", "Id")[0], "2");
}

/// SCH-06 V32: « Edit… » keeps the empty lines of a list, and its OK with
/// nothing changed does not write the file.
#[test]
fn editing_a_list_keeps_its_empty_lines() {
    let mut app = liste(1, ff::ARROW | ff::EDIT_VALUES, "Six");
    let d = app.doc.as_mut().unwrap();
    let id = d.db.value_lists.iter().find(|v| v.name == "Liste");
    let id = id.unwrap().id;
    let source = fmp12::valuelists::Source::Custom("\rUn\r\rDeux".into());
    (d.db.set_value_list(&mut d.file, id, "Liste", &source)).unwrap();
    let mut h = run(app);
    let bytes = |h: &Harness<'_, App>| h.state().doc.as_ref().unwrap().file.bytes().to_vec();
    let before = bytes(&h);
    for (text, want) in [
        ("", "\rUn\r\rDeux"),
        ("\n\nTrois\n", "\rUn\r\rDeux\r\rTrois"),
    ] {
        arrow(&mut h);
        click_row(&mut h, "Edit…");
        if !text.is_empty() {
            typed(&mut h, text);
        }
        h.get_by_label("OK").click();
        h.run_steps(4);
        let d = h.state().doc.as_ref().unwrap();
        assert_eq!(d.db.value_list_values(id).join("\r"), want);
        assert_eq!(bytes(&h) == before, text.is_empty(), "{text:?}");
    }
}

/// SCH-06 §2.3: two records with the same first field's value are two rows
/// of the list, each with its own second value.
#[test]
fn a_list_shows_each_second_value() {
    for (display, second_only, want) in [
        (1, true, ["B1", "B2"]),
        (2, true, ["B1", "B2"]),
        (2, false, ["1 B1", "1 B2"]),
    ] {
        let mut app = drop_downs(0);
        let li = app.layout;
        let d = app.doc.as_mut().unwrap();
        let list = d.db.value_lists.iter_mut().find(|v| v.name == "Bills");
        match &mut list.unwrap().source {
            fmp12::valuelists::Source::Field { second_only: s, .. } => *s = second_only,
            _ => unreachable!(),
        }
        let bills = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let (t, id) = (bills.id, bills.field_by_name("Id").unwrap().id);
        d.db.set_values(t, 1, &[(id, "1".into())]);
        let l = &mut d.layouts[li];
        l.objects.retain(|o| o.id == 102);
        l.objects[0].display = display;
        let mut h = run(app);
        enter(&mut h, 102, 0);
        for v in want {
            let n = h.query_all_by_role_and_label(Role::Button, v).count();
            assert_eq!(n, 1, "display {display}: {v}");
        }
    }
}

/// SCH-06 v1.6 (V45 to V48): of two rows of one value, the menu opens on the
/// one the field shows, its first record's, wherever it stands.
#[test]
fn a_menu_opens_on_the_row_the_field_shows() {
    let mut app = drop_downs(0);
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let bills = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let of = |n: &str| bills.field_by_name(n).unwrap().id;
    let (t, id, nom) = (bills.id, of("Id"), of("Nom"));
    d.db.set_values(t, 0, &[(id, "1".into()), (nom, "Vingt".into())]);
    d.db.set_values(t, 1, &[(id, "1".into()), (nom, "Black".into())]);
    let l = &mut d.layouts[li];
    l.objects.retain(|o| o.id == 102);
    l.objects[0].display = 2;
    let mut h = run(app);
    enter(&mut h, 102, 0);
    assert_eq!(
        rows(&h),
        (vec!["Black".into(), "Vingt".into()], Some("Vingt".into()))
    );
}

/// AE02: in a portal's empty last row, what is typed into the match field makes
/// the line, which keeps the bill's own number.
#[test]
fn a_match_field_typed_in_a_new_line_keeps_the_bills() {
    for typed_in in ["9", "91"] {
        let mut app = bills(2, 1, 3);
        let d = app.doc.as_mut().unwrap();
        let lines = d.db.tables.iter().find(|t| t.name == "Lines").unwrap();
        let key = lines.field_by_name("BillId").unwrap().id;
        let objects = &mut d.layouts[app.layout].objects;
        let o = objects.iter_mut().find(|o| o.id == 111).unwrap();
        o.field.as_mut().unwrap().1 = u64::from(key);
        let mut h = run(app);
        enter(&mut h, 111, 1);
        for c in typed_in.chars() {
            typed(&mut h, &c.to_string());
        }
        assert_eq!(editor(&h).as_deref(), Some(typed_in));
        key_tab(&mut h);
        assert_eq!(values(&h, "Lines", "BillId"), ["1", "1"]);
        // A line there already takes what is typed.
        enter(&mut h, 111, 1);
        retype(&mut h, "2");
        key_tab(&mut h);
        assert_eq!(values(&h, "Lines", "BillId"), ["1", "2"]);
    }
}

fn key_tab(h: &mut Harness<'_, App>) {
    key(h, Key::Tab);
    h.run_steps(3);
}

/// A list showing only its second field: the field shows the value it holds,
/// the list the second one's, and a pick stores the first one's.
#[test]
fn a_drop_down_list_of_second_values() {
    let mut h = run(drop_downs(0));
    let named = |h: &Harness<'_, App>, v: &str| {
        h.query_all_by_role_and_label(Role::Button, v)
            .next()
            .is_some()
    };
    enter(&mut h, 102, 0);
    assert_eq!(editor(&h).as_deref(), Some("1"));
    assert!(named(&h, "B1") && named(&h, "B2"));
    typed(&mut h, "b2");
    key(&mut h, Key::Enter);
    assert_eq!(values(&h, "Bills", "Id")[0], "2");
    assert_eq!(h.state().m8.focus, Some(103));
}

/// In a portal, its empty last row too: a pick makes the line and goes to
/// its next field; completed there as elsewhere.
#[test]
fn drop_down_lists_in_portals() {
    let mut h = run(drop_downs(ff::AUTO_COMPLETE));
    enter(&mut h, 111, 0);
    assert_eq!(rows(&h).0.len(), 3);
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::Enter);
    assert_eq!(values(&h, "Lines", "Item"), ["Blue"]);
    assert_eq!(h.state().m8.focus, Some(112));
    enter(&mut h, 111, 1);
    assert_eq!(rows(&h).0.len(), 3, "the creation row");
    click_row(&mut h, "Red");
    h.run_steps(3);
    assert_eq!(values(&h, "Lines", "Item"), ["Blue", "Red"]);
    assert!(!is_open(&h));
    assert_eq!(h.state().m8.focus, Some(112));
    retype(&mut h, "7");
    assert_eq!(values(&h, "Lines", "Qty"), ["1", "7"], "the same row's");
    // A formatted value entered by a click (Qty) is left as another.
    enter(&mut h, 100, 0);
    enter(&mut h, 112, 0);
    assert_eq!(h.state().m8.focus, Some(112));
}

/// [`run`] in Table view.
fn as_table(app: App) -> Harness<'static, App> {
    let mut h = run(app);
    h.state_mut().set_view(View::Table);
    h.run_steps(4);
    h
}

/// A click in the first of Table view's cells of `role` that holds `v`.
fn click_cell(h: &mut Harness<'_, App>, role: Role, v: &str) {
    let all = h.query_all_by_role(role);
    let all = all.filter(|n| n.accesskit_node().value().as_deref() == Some(v));
    // (The toolbar has the record's number.)
    let at = all.map(|n| n.rect().center()).filter(|p| p.y > 100.0);
    let at = at.min_by(|a, b| (a.y, a.x).partial_cmp(&(b.y, b.x)).unwrap());
    press(h, at.unwrap_or_else(|| panic!("no cell {v}")));
    h.run_steps(4);
}

/// The record and the field of the cell entered in Table view.
fn cell_entered(h: &Harness<'_, App>) -> (usize, String) {
    let f = toolbar::last_focus(&h.ctx).filter(|f| h.ctx.memory(|m| m.has_focus(f.id)));
    let (t, r, f) = f.unwrap().record.unwrap();
    let t = h.state().doc.as_ref().unwrap().db.table(t).unwrap();
    (r, t.field(f).unwrap().name.clone())
}

/// The cell being edited in Table view shows all its lines over the next rows,
/// which stay where they are and get no click through it, and it grows while
/// it is typed in. Several lines pasted stay so. Left, it shows its first line.
#[test]
fn an_entered_cell_shows_all_its_lines() {
    let mut app = bills(4, 1, 1);
    let db = &mut app.doc.as_mut().unwrap().db;
    let bill = &db.tables[0];
    let (t, r) = (bill.id, 0);
    let name = bill.field_by_name("Nom").unwrap().id;
    db.set_values(t, r, &[(name, "one\rtwo\rthree".into())]);
    let mut h = as_table(app);
    // Where a line with the text `s` is seen, and how late it is drawn.
    let drawn = |h: &Harness<'_, App>, s: &str| {
        h.output().shapes.iter().enumerate().find_map(|(i, c)| {
            let egui::Shape::Text(t) = &c.shape else {
                return None;
            };
            let seen = t.galley.job.sections[0].format.color != egui::Color32::TRANSPARENT;
            let row = t.galley.rows.iter().find(|r| seen && r.text() == s)?;
            let at = t.pos + row.rect().center().to_vec2();
            c.clip_rect.contains(at).then_some((at, i))
        })
    };
    let line = |h: &Harness<'_, App>, s: &str| drawn(h, s).map(|x| x.0);
    let (first, next) = (line(&h, "one").unwrap(), line(&h, "B2").unwrap());
    let high = line(&h, "B3").unwrap().y - next.y;
    click_cell(&mut h, Role::TextInput, "one\rtwo\rthree");
    let [a, b, c] = ["one", "two", "three"].map(|s| line(&h, s).unwrap());
    assert!((a.y - first.y).abs() < 1.5, "{a} {first}");
    let step = b.y - a.y;
    assert!(step > 8.0 && (c.y - b.y - step).abs() < 1.1, "{a} {b} {c}");
    assert_eq!(line(&h, "B2"), Some(next));
    // The last line is over another record's row, and drawn after it.
    assert!(c.y > first.y + high, "{c} {first} {high}");
    let [over, under] = ["three", "B4"].map(|s| drawn(&h, s).unwrap().1);
    assert!(over > under);
    press(&mut h, c);
    h.run_steps(4);
    assert_eq!(cell_entered(&h), (r, "Nom".into()));
    key(&mut h, Key::End);
    h.event(egui::Event::Paste("!\nfour\nfive".into()));
    h.run_steps(4);
    assert!(line(&h, "five").unwrap().y > c.y + 1.5 * step);
    let all = "one\rtwo\rthree!\rfour\rfive";
    assert_eq!(values(&h, "Bills", "Nom")[0], all);
    key(&mut h, Key::Tab);
    assert_eq!(cell_entered(&h), (r, "Ville".into()));
    assert!(line(&h, "one").is_some() && line(&h, "three!").is_none());
    assert_eq!(values(&h, "Bills", "Nom")[0], all);
}

/// A field's drop-down list in its column of Table view, as in a form: it
/// opens under the cell, a pick goes into that row's record and on to the
/// next cell, Escape takes nothing; closed, the typing is completed.
#[test]
fn drop_down_lists_in_table_view() {
    let mut h = as_table(liste(1, ff::AUTO_COMPLETE, "Six"));
    assert!(!is_open(&h));
    click_cell(&mut h, Role::TextInput, "V1");
    assert_eq!((rows(&h).0.len(), at_hand(&h).as_str()), (20, ""));
    assert_eq!(cell_entered(&h), (1, "Ville".into()));
    typed(&mut h, "Tro");
    assert_eq!(at_hand(&h), "Trois");
    key(&mut h, Key::Enter);
    assert!(!is_open(&h));
    assert_eq!(values(&h, "Bills", "Ville"), ["Six", "Trois"]);
    assert_eq!(cell_entered(&h), (1, "Id".into()));

    click_cell(&mut h, Role::TextInput, "Six");
    assert_eq!(at_hand(&h), "Six");
    click_row(&mut h, "Neuf");
    assert_eq!(values(&h, "Bills", "Ville"), ["Neuf", "Trois"]);
    assert_eq!(cell_entered(&h), (0, "Id".into()));

    click_cell(&mut h, Role::TextInput, "Neuf");
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::Escape);
    assert_eq!((ville(&h).as_str(), is_open(&h)), ("Neuf", false));
    retype(&mut h, "Qua");
    assert_eq!(editor(&h).as_deref(), Some("Quatre"));
    key(&mut h, Key::Tab);
    assert_eq!(ville(&h), "Quatre");

    // With its arrow, only the arrow opens it.
    let mut h = as_table(liste(1, ff::ARROW, "Six"));
    click_cell(&mut h, Role::TextInput, "Six");
    assert_eq!((editor(&h).as_deref(), is_open(&h)), (Some("Six"), false));
    arrow(&mut h);
    assert_eq!(at_hand(&h), "Six");
    click_row(&mut h, "Un");
    assert_eq!(values(&h, "Bills", "Ville"), ["Un", "V1"]);
}

/// A field's pop-up menu fills its cell in Table view, « Other… » included.
#[test]
fn pop_up_menus_in_table_view() {
    let mut h = as_table(liste(2, ff::OTHER, "Deux"));
    click_cell(&mut h, Role::ComboBox, "V1");
    assert_eq!(rows(&h).0[..2], ["Un", "Deux"]);
    click_row(&mut h, "Cinq");
    assert_eq!(values(&h, "Bills", "Ville"), ["Deux", "Cinq"]);
    assert_eq!(shown(&mut h).1, "B2", "the row's record is the current one");
    click_cell(&mut h, Role::ComboBox, "Deux");
    key(&mut h, Key::End);
    click_row(&mut h, "Other…");
    h.key_press_modifiers(M::COMMAND, Key::A);
    typed(&mut h, "Hors liste");
    h.get_by_label("OK").click();
    h.run_steps(4);
    assert_eq!(values(&h, "Bills", "Ville"), ["Hors liste", "Cinq"]);
    // The keyboard is in the menu's cell: Tab goes on from it.
    key(&mut h, Key::Tab);
    assert_eq!(cell_entered(&h), (0, "Id".into()));
}

/// In Table view the arrows of lists and menus show only in the current
/// record's row, once one of its fields is entered (FileMaker Pro 26). A
/// list's opens it from any row.
#[test]
fn arrows_show_in_the_row_being_edited() {
    // How far down each arrow is drawn.
    let arrows = |h: &Harness<'_, App>| {
        let line = egui::Stroke::new(1.5, egui::Color32::from_gray(100));
        let shapes = h.output().shapes.iter();
        let lines = shapes.filter_map(|c| match &c.shape {
            egui::Shape::LineSegment { points, stroke } if *stroke == line => Some(points[0].y),
            _ => None,
        });
        // (Two lines each.)
        lines.step_by(2).collect::<Vec<f32>>()
    };
    for (display, role) in [(1, Role::TextInput), (2, Role::ComboBox)] {
        let mut h = as_table(liste(display, ff::ARROW, "Six"));
        assert_eq!(arrows(&h), [0.0; 0], "{display}");
        // Another field of the second row, then the first row's own.
        for (entered, clicked, row) in [(Role::TextInput, "B2", "V1"), (role, "Six", "Six")] {
            click_cell(&mut h, entered, clicked);
            let cells = h.query_all_by_role(role);
            let mut cells = cells.filter(|n| n.accesskit_node().value().as_deref() == Some(row));
            let cell = cells.next().unwrap().rect();
            let at = arrows(&h);
            assert_eq!(at.len(), 1, "{display} {clicked}");
            assert!(cell.y_range().contains(at[0]), "{display} {clicked}");
        }
    }
    let mut h = as_table(liste(1, ff::ARROW, "Six"));
    arrow(&mut h);
    assert_eq!(at_hand(&h), "Six");
}

/// The checkboxes or radio buttons (`role`) named `label`, top to bottom:
/// where each is, and whether it is on.
fn buttons(h: &Harness<'_, App>, role: Role, label: &str) -> Vec<(egui::Pos2, bool)> {
    let on = Some(egui::accesskit::Toggled::True);
    let mut all: Vec<_> = (h.query_all_by_role(role))
        .filter(|n| n.accesskit_node().label().as_deref() == Some(label))
        .map(|n| (n.rect().center(), n.accesskit_node().toggled() == on))
        .collect();
    all.sort_by(|a, b| a.0.y.total_cmp(&b.0.y));
    all
}

/// A field's checkboxes or radio buttons fill its cell in Table view, on
/// paper too: a click changes that row's record, which becomes the current
/// one.
#[test]
fn checkboxes_and_radio_buttons_in_table_view() {
    let both = [
        (3, Role::CheckBox, ["Deux\rUn", "V1\rUn"]),
        (4, Role::RadioButton, ["Un", "Un"]),
    ];
    for (display, role, want) in both {
        let mut h = as_table(liste(display, 0, "Deux"));
        let on = |h: &Harness<'_, App>, label| -> Vec<bool> {
            buttons(h, role, label).iter().map(|b| b.1).collect()
        };
        assert_eq!(on(&h, "Un"), [false, false]);
        assert_eq!(on(&h, "Deux"), [true, false]);
        for (row, name) in [(0, "B1"), (1, "B2")] {
            let at = buttons(&h, role, "Un")[row].0;
            press(&mut h, at);
            h.run_steps(4);
            assert_eq!(shown(&mut h).1, name);
        }
        assert_eq!(values(&h, "Bills", "Ville"), want);
        assert_eq!(on(&h, "Un"), [true, true]);
        let pdf = h.state_mut().pdf_bytes_as(None, &Default::default());
        let text = fmstore::pdf::text::text(&pdf.unwrap());
        assert_eq!(text.matches("Un Deux").count(), 2, "{text}");
    }
}

/// A theme that says where the boxes stand spreads a set's columns on a form
/// on a Mac, not in a table's cells (FileMaker Pro 26.0.1).
#[test]
fn a_sets_columns_in_table_view_keep_their_gap() {
    use fmp12::theme::{ICON, Length, NORMAL, TEXT, Theme, Unit, Value, prop, with_local_prop};
    let mut app = liste(3, 0, "Deux");
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    d.db.themes = vec![Theme {
        number: d.layouts[li].theme,
        ..Default::default()
    }];
    let o = d.layouts[li].objects.iter_mut().find(|o| o.id == 101);
    let o = o.unwrap();
    o.style_raw = fmp12::theme::with_object_type(&o.style_raw, 64);
    for (element, value) in [(ICON, 6.0), (TEXT, 22.0)] {
        let unit = Unit::Pt;
        let left = Value::Length(Length { value, unit });
        o.style_raw = with_local_prop(&o.style_raw, element, NORMAL, prop::LEFT, Some(&left));
    }
    let gap = |h: &Harness<'_, App>| {
        let at = |l| h.query_all_by_role_and_label(Role::CheckBox, l).next();
        at("Deux").unwrap().rect().left() - at("Un").unwrap().rect().right()
    };
    let mut h = run(app);
    let form = if cfg!(any(windows, target_os = "macos")) {
        24.0
    } else {
        8.0
    };
    assert_eq!(gap(&h).round(), form);
    h.state_mut().set_view(View::Table);
    h.run_steps(4);
    assert_eq!(gap(&h).round(), 8.0);
}

/// A drop-down calendar's month opens under its cell in Table view, from
/// its icon too: the day picked goes into that row's record, in the file's
/// form.
#[test]
fn a_calendar_in_table_view() {
    let mut app = no_portal(bills(2, 0, 1));
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (b, ne) = (b.id, b.field_by_name("Ne").unwrap().id);
    for r in [0, 1] {
        d.db.set_values(b, r, &[(ne, "4/3/2026".into())]);
    }
    let o = d.layouts[li].objects.iter_mut().find(|o| o.id == 102);
    let o = o.unwrap();
    o.display = 6;
    o.field_flags |= ff::ARROW;
    let mut h = as_table(app);
    for system in [false, true] {
        calc::functions::set_use_system_formats(system);
        h.run_steps(3);
        let day = if system { "03/04/2026" } else { "4/3/2026" };
        let cells = h.query_all_by_role(Role::TextInput);
        let cells = cells.filter(|n| n.accesskit_node().value().as_deref() == Some(day));
        let cell = cells
            .map(|n| n.rect())
            .max_by(|a, b| a.top().total_cmp(&b.top()));
        let cell = cell.unwrap();
        let row = usize::from(!system);
        let icon = cell.right_center() - egui::vec2(8.0, 0.0);
        press(&mut h, if system { icon } else { cell.center() });
        h.run_steps(4);
        assert_eq!(cell_entered(&h), (row, "Ne".into()));
        h.get_by_label("April 2026");
        h.get_by_label("5").click();
        h.run_steps(4);
        assert_eq!(values(&h, "Bills", "Ne")[row], "4/5/2026");
        assert!(h.query_by_label("April 2026").is_none());
    }
    calc::functions::set_use_system_formats(false);
}

/// Find mode from Table view: the table stays, with a row for each request.
/// Each is typed in, the row entered is the current request, and a new one's
/// first cell takes the insertion point.
#[test]
fn a_tables_find_requests() {
    let mut h = as_table(liste(1, ff::AUTO_COMPLETE, "Six"));
    // The cells typed in, by row: where they are and their texts.
    let rows = |h: &Harness<'_, App>| {
        let mut all: BTreeMap<i32, Vec<(egui::Pos2, String)>> = BTreeMap::new();
        for n in h.query_all_by_role(Role::TextInput) {
            let (r, v) = (n.rect(), n.accesskit_node().value().unwrap_or_default());
            if r.top() > 100.0 {
                let row = all.entry(r.center().y as i32).or_default();
                row.push((r.center(), v));
            }
        }
        all.into_values().collect::<Vec<_>>()
    };
    let texts = |h: &Harness<'_, App>| -> Vec<Vec<String>> {
        let row = |r: Vec<(egui::Pos2, String)>| r.into_iter().map(|c| c.1).collect();
        rows(h).into_iter().map(row).collect()
    };
    // The current request, and the field entered.
    let entered = |h: &Harness<'_, App>| {
        let f = toolbar::last_focus(&h.ctx).filter(|f| h.ctx.memory(|m| m.has_focus(f.id)));
        let t = (h.state().doc.as_ref().unwrap().db.tables.iter()).find(|t| t.name == "Bills");
        let name = |f: u32| t.unwrap().field(f).unwrap().name.clone();
        (h.state().req, f.and_then(|f| f.find).map(name))
    };
    let at = |field: &str| Some(field.to_string());
    h.state_mut().enter_find();
    h.run_steps(4);
    assert_eq!(texts(&h), [[""; 6]]);
    assert_eq!(entered(&h), (0, at("Nom")));
    // A field's list opens under its cell, and a pick goes on to the next.
    let cell = rows(&h)[0][1].0;
    press(&mut h, cell);
    h.run_steps(4);
    assert!(is_open(&h));
    typed(&mut h, "Six");
    key(&mut h, Key::Enter);
    assert_eq!(entered(&h), (0, at("Id")));
    h.key_press_modifiers(M::COMMAND, Key::N);
    h.run_steps(4);
    let first = ["", "Six", "", "", "", ""];
    assert_eq!(texts(&h), [first, [""; 6]]);
    assert_eq!(entered(&h), (1, at("Nom")));
    typed(&mut h, "B2");
    let cell = rows(&h)[0][3].0;
    press(&mut h, cell);
    h.run_steps(4);
    assert_eq!(entered(&h).0, 0);
    assert_eq!(texts(&h), [first, ["B2", "", "", "", "", ""]]);
    h.state_mut().perform_find();
    h.run_steps(4);
    assert_eq!(shown(&mut h).0, ["B1", "B2"]);
    assert_eq!(rows(&h).len(), 2);
}

/// In Table view too, a drop-down list showing only its second field stores
/// the first one's value; the cell has that value on screen and on paper.
#[test]
fn a_list_of_second_values_in_table_view() {
    let mut app = drop_downs(0);
    let li = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[li];
    l.objects.retain(|o| matches!(o.id, 101 | 102));
    let mut h = as_table(app);
    let pdf = h.state_mut().pdf_bytes_as(None, &Default::default());
    let text = fmstore::pdf::text::text(&pdf.unwrap());
    assert_eq!(text, "Ville Id\rRed 1\rV1 2");
    click_cell(&mut h, Role::TextInput, "1");
    assert_eq!(editor(&h).as_deref(), Some("1"));
    typed(&mut h, "b2");
    key(&mut h, Key::Enter);
    assert_eq!(values(&h, "Bills", "Id"), ["2", "2"]);
}

/// New Record enters the tab order's first field, a picture's too, as in
/// FileMaker Pro 26. Tab goes on from it.
#[test]
fn a_new_record_enters_a_picture() {
    for first in [true, false] {
        let mut app = no_portal(bills(2, 0, 1));
        let li = app.layout;
        let d = app.doc.as_mut().unwrap();
        let t = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
        let photo = FieldSpec::new("Photo", DataType::Container);
        let photo = d.db.add_field(&mut d.file, t, &photo).unwrap();
        let l = &mut d.layouts[li];
        let mut o = l.objects.iter().find(|o| o.id == 103).unwrap().clone();
        o.id = 200;
        o.field.as_mut().unwrap().1 = u64::from(photo);
        l.objects.retain(|o| o.id != 103);
        l.objects.push(o);
        l.tab_order = match first {
            true => vec![200, 100, 101, 102],
            false => vec![100, 200, 101, 102],
        };
        let mut h = run(app);
        h.state_mut().new_record();
        h.run_steps(4);
        let cell = Some((t, 2, photo, 1));
        assert_eq!(container::active(&h.ctx), cell.filter(|_| first));
        if first {
            key(&mut h, Key::Tab);
            assert_eq!(container::active(&h.ctx), None);
        }
        typed(&mut h, "x");
        assert_eq!(values(&h, "Bills", "Nom")[2], "x");
    }
}

/// Insert › Picture and Export Field Contents work on a container of the
/// current record: once a key or the toolbar makes another one current, on
/// its container, as in FileMaker 26, not on the one last clicked. In
/// another mode or layout, on none until one is clicked.
#[test]
fn insert_goes_on_with_the_current_record() {
    let next: [fn(&mut Harness<'_, App>); 3] = [
        |h| ctrl(h, Key::ArrowDown),
        |h| ctrl(h, Key::N),
        |h| real_click(h, tr("Next record")),
    ];
    for (view, next) in [View::Form, View::List, View::Table]
        .iter()
        .flat_map(|v| next.map(|n| (*v, n)))
    {
        let mut app = no_portal(bills(2, 0, 1));
        let li = app.layout;
        let d = app.doc.as_mut().unwrap();
        let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
        let photo = FieldSpec::new("Photo", DataType::Container);
        let photo = d.db.add_field(&mut d.file, b, &photo).unwrap();
        let o = d.layouts[li].objects.iter_mut().find(|o| o.id == 100);
        o.unwrap().field.as_mut().unwrap().1 = u64::from(photo);
        let other = d.layouts[li].clone();
        d.layouts.push(other);
        let mut h = run(app);
        h.state_mut().set_view(view);
        h.run_steps(4);
        let first = container::shown(&h.ctx)[0];
        press(&mut h, first.0.center());
        h.run_steps(4);
        assert_eq!(container::active(&h.ctx), Some(first.1), "{view:?}");
        next(&mut h);
        h.run_steps(4);
        let r = h.state_mut().current_record().unwrap();
        assert_ne!(r, first.1.1, "{view:?}");
        let own = (b, r, photo, 1);
        assert_eq!(container::active(&h.ctx), Some(own), "{view:?}");
        // Clicked in the record left, which is current again then.
        let shown = container::shown(&h.ctx);
        if let Some(c) = shown.iter().find(|c| c.1 == first.1) {
            press(&mut h, c.0.center());
            h.run_steps(4);
            assert_eq!(container::active(&h.ctx), Some(first.1), "{view:?}");
        }

        h.state_mut().mode = Some(Mode::Preview);
        h.run_steps(4);
        h.state_mut().mode = None;
        h.run_steps(4);
        assert_eq!(container::active(&h.ctx), None, "{view:?}");
        let last = *container::shown(&h.ctx).last().unwrap();
        press(&mut h, last.0.center());
        h.run_steps(4);
        assert_eq!(container::active(&h.ctx), Some(last.1), "{view:?}");
        h.state_mut().layout += 1;
        h.run_steps(4);
        assert_eq!(container::active(&h.ctx), None, "{view:?}");
    }
}

/// A container in a portal row belongs to a related record: Insert fills it
/// once it is clicked, also when that click makes its row's record the
/// current one, and no longer when a key has left that record.
#[test]
fn insert_fills_a_container_in_a_portal_row() {
    let clicks: [fn(&mut Harness<'_, App>, egui::Pos2); 2] = [press, real_click_at];
    for (view, click) in [View::Form, View::List]
        .iter()
        .flat_map(|v| clicks.map(|c| (*v, c)))
    {
        let mut app = bills(2, 2, 2);
        let li = app.layout;
        let d = app.doc.as_mut().unwrap();
        let lines = d.db.tables.iter().find(|t| t.name == "Lines").unwrap().id;
        let photo = FieldSpec::new("Photo", DataType::Container);
        let photo = d.db.add_field(&mut d.file, lines, &photo).unwrap();
        let o = d.layouts[li].objects.iter_mut().find(|o| o.id == 111);
        o.unwrap().field.as_mut().unwrap().1 = u64::from(photo);
        let mut h = run(app);
        h.state_mut().set_view(view);
        h.run_steps(4);
        if view == View::List {
            ctrl(&mut h, Key::ArrowDown);
            assert_eq!(h.state_mut().current_record(), Some(1));
        }
        let (r, target) = container::shown(&h.ctx)[1];
        assert_eq!(target, (lines, 1, photo, 1), "{view:?}");
        click(&mut h, r.center());
        h.run_steps(4);
        assert_eq!(h.state_mut().current_record(), Some(0), "{view:?}");
        assert_eq!(container::active(&h.ctx), Some(target), "{view:?}");
        ctrl(&mut h, Key::ArrowDown);
        assert_eq!(h.state_mut().current_record(), Some(1), "{view:?}");
        assert_eq!(container::active(&h.ctx), None, "{view:?}");
    }
}

/// A container's cell in Table view shows what it holds, as a form does:
/// nothing typed takes its place, Tab goes on from it, no longer the one
/// Insert fills, and a file dropped on it goes into that row's record.
#[test]
fn a_container_in_table_view_keeps_its_file() {
    let mut app = no_portal(bills(2, 0, 1));
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
    let photo = FieldSpec::new("Photo", DataType::Container);
    let photo = d.db.add_field(&mut d.file, b, &photo).unwrap();
    let png = include_bytes!("../../../assets/icon/basecraft-16.png");
    d.db.insert_file(b, 0, photo, 1, "p.png", png.to_vec());
    let o = d.layouts[li].objects.iter_mut().find(|o| o.id == 100);
    o.unwrap().field.as_mut().unwrap().1 = u64::from(photo);
    let mut h = as_table(app);
    let cells = container::shown(&h.ctx);
    let targets: Vec<_> = cells.iter().map(|c| c.1).collect();
    assert_eq!(targets, [(b, 0, photo, 1), (b, 1, photo, 1)]);
    let held = |h: &Harness<'_, App>, r| {
        let v = h.state().doc.as_ref().unwrap().db.value(b, r, photo);
        match v {
            calc::Value::Container(c) => (c.name, c.data.len()),
            v => (v.to_text(), 0),
        }
    };
    press(&mut h, cells[1].0.center());
    h.run_steps(4);
    assert_eq!(shown(&mut h).1, "B2", "the row's record is the current one");
    press(&mut h, cells[0].0.center());
    ctrl(&mut h, Key::ArrowDown);
    assert_eq!(
        shown(&mut h).1,
        "B2",
        "the entered cell brings its row back"
    );
    press(&mut h, cells[0].0.center());
    typed(&mut h, "x");
    assert_eq!(container::active(&h.ctx), Some(targets[0]));
    key(&mut h, Key::Tab);
    assert_eq!(held(&h, 0), ("p.png".into(), png.len()));
    assert_eq!(h.state().editing, None, "no record opened");
    assert_eq!(cell_entered(&h), (0, "Ville".into()));
    assert_eq!(container::active(&h.ctx), None);
    h.hover_at(cells[1].0.center());
    h.run_steps(1);
    let file = ui_tests::Dropped("note.txt".into(), b"hello".to_vec());
    h.input_mut().dropped_files.push(std::sync::Arc::new(file));
    h.run_steps(3);
    assert_eq!(held(&h, 1), ("note.txt".into(), 5));
    // The row is too low for the name under the icon: it stands beside it.
    let seen = |s: &str| {
        let text = |c: &egui::epaint::ClippedShape| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == s => {
                Some((t.visual_bounding_rect(), c.clip_rect))
            }
            _ => None,
        };
        h.output().shapes.iter().find_map(text).unwrap()
    };
    let ((icon, _), (name, clip)) = (seen("📄"), seen("note.txt"));
    assert!(icon.right() <= name.left(), "{icon} {name}");
    assert!(clip.contains_rect(name), "{name} cut by {clip}");
    press(&mut h, cells[1].0.center());
    ctrl(&mut h, Key::N);
    assert_eq!(h.state_mut().current_record(), Some(2), "the new record");
}

/// On a Mac a photo from an iPhone shows in the container it is dropped on,
/// which keeps the photo itself.
#[cfg(target_os = "macos")]
#[test]
fn a_photo_dropped_on_a_container_shows() {
    let mut app = no_portal(bills(1, 0, 1));
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
    let photo = FieldSpec::new("Photo", DataType::Container);
    let photo = d.db.add_field(&mut d.file, b, &photo).unwrap();
    let o = d.layouts[li].objects.iter_mut().find(|o| o.id == 100);
    o.unwrap().field.as_mut().unwrap().1 = u64::from(photo);
    let mut h = run(app);
    // Its menus leave the window: the fields move up.
    crate::mac::started(&h.ctx);
    h.run_steps(2);
    let icon = |h: &Harness<'_, App>| {
        let text = |c: &egui::epaint::ClippedShape| match &c.shape {
            egui::Shape::Text(t) => t.galley.text() == "📄",
            _ => false,
        };
        h.output().shapes.iter().any(text)
    };
    let heic = crate::mac::tests::heic();
    // (The second is cut short: no one can read it.)
    for (name, data, shows) in [
        ("IMG_1.HEIC", heic.clone(), true),
        ("IMG_2.HEIC", heic[..200].to_vec(), false),
    ] {
        h.hover_at(container::shown(&h.ctx)[0].0.center());
        h.run_steps(1);
        let file = ui_tests::Dropped(name.into(), data.clone());
        h.input_mut().dropped_files.push(std::sync::Arc::new(file));
        h.run_steps(3);
        let held = h.state().doc.as_ref().unwrap().db.value(b, 0, photo);
        let calc::Value::Container(c) = held else {
            panic!("{held:?}");
        };
        assert_eq!((c.name.as_str(), &c.data), (name, &data));
        assert_eq!(c.picture() != data, shows, "{name}");
        assert_eq!(icon(&h), !shows, "{name}");
    }
}

/// Table view's cell of a field not modifiable shows its list, checkboxes
/// or calendar and refuses a pick, once.
#[test]
fn a_table_views_list_not_modifiable() {
    let mut app = locked();
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let o = d.layouts[li].objects.iter_mut().find(|o| o.id == 103);
    let o = o.unwrap();
    o.display = 6;
    let day = o.field.unwrap().1 as u32;
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
    d.db.set_values(b, 0, &[(day, "4/3/2026".into())]);
    let mut h = as_table(app);
    click_cell(&mut h, Role::TextInput, "4/3/2026");
    h.get_by_label("5").click();
    h.run_steps(4);
    told(&mut h, 1);
    assert_eq!(values(&h, "Bills", "Day")[0], "4/3/2026");
    for display in [1, 2, 3] {
        let mut app = locked();
        let li = app.layout;
        let d = app.doc.as_mut().unwrap();
        let colours = fmp12::valuelists::Source::Custom("Red\rBlue".into());
        let vl = (d.db.add_value_list(&mut d.file, "Colours", &colours)).unwrap();
        let o = d.layouts[li].objects.iter_mut().find(|o| o.id == 101);
        let o = o.unwrap();
        (o.display, o.value_list) = (display, Some(vl));
        let mut h = as_table(app);
        if display == 3 {
            let at = buttons(&h, Role::CheckBox, "Red")[0].0;
            press(&mut h, at);
            h.run_steps(4);
        } else {
            let role = [Role::TextInput, Role::ComboBox][display as usize - 1];
            click_cell(&mut h, role, "abc");
            told(&mut h, 0);
            click_row(&mut h, "Red");
        }
        told(&mut h, 1);
        assert_eq!(values(&h, "Bills", "Lock")[0], "abc");
    }
}

/// A field that shows a formatted value (Qty), or has a list of second
/// values (Id), is left as another: its triggers run each time, and Tab goes
/// on from it when it is entered again.
#[test]
fn a_formatted_field_is_left_each_time() {
    use crate::trigger_tests::{on_object, script, trigger};
    for (object, typed, want) in [(112, Some("5"), "EVX"), (102, None, "EX")] {
        let mut app = drop_downs(ff::ARROW);
        let li = app.layout;
        let mut os = app.doc.as_mut().unwrap().layouts[li].objects.iter_mut();
        os.find(|o| o.id == 112).unwrap().format = Some(fmp12::formats::Format::new_default());
        for (id, ev, letter) in [
            (91, event::OBJECT_ENTER, "E"),
            (92, event::OBJECT_VALIDATE, "V"),
            (93, event::OBJECT_EXIT, "X"),
        ] {
            script(&mut app, id, "log", &format!("$$log & \"{letter}\""), None);
            on_object(&mut app, object, trigger(ev, id));
        }
        let mut h = run(app);
        for n in 1..3 {
            enter(&mut h, object, 0);
            assert_eq!(h.state().objs.focus, Some(object));
            if let Some(s) = typed {
                retype(&mut h, s);
            }
            enter(&mut h, 101, 0);
            let g = &h.state().engine.as_ref().unwrap().session.globals;
            let log = g.get(&("$$log".into(), 1)).map(|v| v.to_text());
            assert_eq!(log, Some(want.repeat(n)), "object {object}");
        }
    }
}

/// The creation row, its list closed: the first key is completed.
#[test]
fn a_creation_row_completes() {
    let mut h = run(drop_downs(ff::ARROW | ff::AUTO_COMPLETE));
    enter(&mut h, 111, 1);
    typed(&mut h, "b");
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "blue"]);
    typed(&mut h, "la");
    assert_eq!(editor(&h).as_deref(), Some("black"));
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "Black"]);
}

/// Value list `name` of `Table::Field` `of`, only the values related from
/// occurrence `from`, on object `on` with control style `display`.
fn related_list(app: &mut App, name: &str, of: (&str, &str), from: &str, on: (u64, u64)) {
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let to = |n: &str| d.db.occurrences.iter().find(|o| o.name == n).unwrap().id;
    let (at, from) = (to(of.0), to(from));
    let field = d.db.table_of(at).unwrap().field_by_name(of.1).unwrap().id;
    let source = fmp12::valuelists::Source::Field {
        to: at,
        field,
        second: None,
        second_only: false,
        sort_by_second: false,
        related_from: Some(from),
        resort: None,
    };
    let list = d.db.add_value_list(&mut d.file, name, &source).unwrap();
    let mut os = d.layouts[li].objects.iter_mut();
    let o = os.find(|o| o.id == on.0).unwrap();
    (o.display, o.value_list) = (on.1, Some(list));
}

/// The values of `known` that a list or a set offers, each as many times.
fn offered(h: &Harness<'_, App>, known: &[&str]) -> Vec<usize> {
    let n = |v: &&str| h.query_all_by_role_and_label(Role::Button, v).count();
    known.iter().map(n).collect()
}

/// SCH-06 §2.3 on a field: a list of related values only is the current
/// record's, what was just typed in the match field included; none on a
/// new record, nor (🔸) in a find request.
#[test]
fn a_list_of_related_values_follows_the_record() {
    const LINES: [&str; 2] = ["L1", "L2"];
    let app = |display| {
        let mut app = no_portal(bills(2, 2, 1));
        let li = app.layout;
        related_list(
            &mut app,
            "Items",
            ("Lines", "Item"),
            "Bills",
            (101, display),
        );
        let d = app.doc.as_mut().unwrap();
        let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let id = b.field_by_name("Id").unwrap().id;
        let o = &mut d.layouts[li].objects;
        o[2].field.as_mut().unwrap().1 = u64::from(id);
        app
    };
    let mut h = run(app(1));
    enter(&mut h, 101, 0);
    assert_eq!(offered(&h, &LINES), [1, 1]);
    h.state_mut().go_to(1);
    h.run_steps(3);
    enter(&mut h, 101, 0);
    assert_eq!(offered(&h, &LINES), [0, 0], "bill 2 has no lines");
    // Bill 2 takes bill 1's Id: its list follows before the commit.
    enter(&mut h, 102, 0);
    retype(&mut h, "1");
    enter(&mut h, 101, 0);
    assert_eq!(offered(&h, &LINES), [1, 1], "typed, not committed");
    enter(&mut h, 102, 0);
    retype(&mut h, "7");
    enter(&mut h, 101, 0);
    assert_eq!(offered(&h, &LINES), [0, 0]);
    ctrl(&mut h, Key::N);
    enter(&mut h, 101, 0);
    assert_eq!(offered(&h, &LINES), [0, 0], "a new record");
    enter(&mut h, 102, 0);
    retype(&mut h, "1");
    enter(&mut h, 101, 0);
    assert_eq!(offered(&h, &LINES), [1, 1], "a new record's key");
    // Checkbox sets in List view, each row its record's; as printed.
    let mut h = run(app(3));
    let drawn = |h: &Harness<'_, App>| painted(h, "L1") + painted(h, "L2");
    assert_eq!(drawn(&h), 2);
    h.state_mut().set_view(View::List);
    h.run_steps(3);
    assert_eq!(drawn(&h), 2, "bill 1's row only");
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    assert_eq!(drawn(&h), 2, "Preview");
    let mut h = run(app(3));
    ctrl(&mut h, Key::F);
    assert_eq!(drawn(&h), 0, "no record behind a request");
    // SCH-06 v1.4 R22: a pop-up menu says so, in an entry that is no value.
    let mut h = run(app(2));
    ctrl(&mut h, Key::F);
    enter(&mut h, 101, 0);
    let none = controls::t("<no values defined>");
    assert!(h.get_by_label(none).accesskit_node().is_disabled());
    h.get_by_label(none).click();
    key(&mut h, Key::ArrowDown);
    key(&mut h, Key::Enter);
    assert!(h.state().request.values().all(String::is_empty));
}

/// In a portal row (LAY-02 §2.12): a list from the portal's occurrence is
/// the row's, one from the layout's is the current record's, in every row
/// and in the empty last one.
#[test]
fn a_list_of_related_values_in_a_portal_row() {
    let mut app = far_fields();
    related_list(
        &mut app,
        "Products",
        ("Products", "Name"),
        "Lines",
        (113, 4),
    );
    let h = run(app);
    // (112 shows each product too, twice.)
    let n = ["P1", "P2"].map(|s| painted(&h, s));
    assert_eq!(n, [4 + 2, 2 + 1], "lines 1 and 3, line 2");

    let mut app = twin_bills();
    related_list(&mut app, "Own", ("Lines", "Item"), "Bills", (113, 1));
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (b, id) = (b.id, b.field_by_name("Id").unwrap().id);
    // The current bill, 2, has line 4 alone; the rows are bill 1's no more.
    d.db.set_values(b, 1, &[(id, "2".into())]);
    let l = d.db.tables.iter().find(|t| t.name == "Lines").unwrap();
    let (l, bill) = (l.id, l.field_by_name("BillId").unwrap().id);
    d.db.set_values(l, 3, &[(bill, "2".into())]);
    let mut h = run(app);
    for row in 0..2 {
        // (An open list would hang over the next row.)
        key(&mut h, Key::Escape);
        enter(&mut h, 113, row);
        let n = offered(&h, &["L1", "L2", "L3", "L4"]);
        assert_eq!(n, [0, 0, 0, 1], "row {row}");
    }
    // The cursor stays in the empty row on bill 1: not bill 2's list.
    h.state_mut().go_to(0);
    h.run_steps(3);
    assert_eq!(offered(&h, &["L4"]), [0]);
}

/// Bill 1's four lines in a portal showing, before each line's Item
/// (113), fields of other tables: Bills::Nom (111) and, through Lines::Qty,
/// Products::Name (112). Lines 1 and 3 are of product P1, line 2 of P2,
/// line 4 of none. Every field has the same id as one of Lines.
fn far_fields() -> App {
    let mut app = bills(2, 4, 4);
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let p = d.db.add_table(&mut d.file, "Products").unwrap();
    let mut add = |n: &str, ty| {
        let f = FieldSpec::new(n, ty);
        d.db.add_field(&mut d.file, p, &f).unwrap()
    };
    let id = add("Id", DataType::Number);
    let name = add("Name", DataType::Text);
    let to = |n: &str| d.db.occurrences.iter().find(|o| o.name == n).unwrap().id;
    let (lto, pto) = (to("Lines"), to("Products"));
    let lines = d.db.table_of(lto).unwrap();
    let field = |n: &str| lines.field_by_name(n).unwrap().id;
    let (l, qty, item) = (lines.id, field("Qty"), field("Item"));
    assert!(lines.field(name).is_some(), "a field of that id in Lines");
    let rel = RelationshipSpec::equal(lto, qty, pto, id);
    d.db.add_relationship(&mut d.file, &rel).unwrap();
    for n in 1..=2 {
        let r = d.db.new_record(p).unwrap();
        let v = [(id, n.to_string()), (name, format!("P{n}"))];
        d.db.set_values(p, r, &v);
    }
    for (r, n) in ["1", "2", "1", "9"].iter().enumerate() {
        d.db.set_values(l, r, &[(qty, n.to_string())]);
    }
    let lay = &mut d.layouts[i];
    let nom = lay.objects[0].field;
    for o in &mut lay.objects {
        match o.id {
            110 => o.bounds.right = 450.0,
            111 => o.field = nom,
            112 => o.field = Some((u64::from(pto), u64::from(name), 1)),
            _ => {}
        }
    }
    let mut last = lay.objects.last().unwrap().clone();
    (last.id, last.bounds.left, last.bounds.right) = (113, 280.0, 400.0);
    last.field = Some((u64::from(lto), u64::from(item), 1));
    lay.objects.push(last);
    lay.tab_order.push(113);
    app
}

/// How many times text `s` is painted.
fn painted(h: &Harness<'_, App>, s: &str) -> usize {
    let same = |c: &&egui::epaint::ClippedShape| match &c.shape {
        egui::Shape::Text(t) => t.galley.text() == s,
        _ => false,
    };
    h.output().shapes.iter().filter(same).count()
}

/// Every value of Lines.
fn all_lines(h: &Harness<'_, App>) -> Vec<Vec<String>> {
    let fields = ["BillId", "Item", "Qty", "Quand"];
    fields.iter().map(|f| values(h, "Lines", f)).collect()
}

/// A portal row's field of another table shows that table's record related
/// to the row's.
#[test]
fn portal_rows_read_other_tables_through_their_relationship() {
    let h = run(far_fields());
    let n = ["B1", "P1", "P2", "L1", "L2", "L3", "L4"].map(|s| painted(&h, s));
    // Each text twice, drawn and, unseen, in its editor. B1: the bill's
    // own field and the four rows.
    assert_eq!(n, [10, 4, 2, 2, 2, 2, 2]);
}

/// Typing in it goes to that record, never to the row's; with no related
/// record it takes nothing. The rows of a same product stay apart.
#[test]
fn portal_rows_write_other_tables_through_their_relationship() {
    let mut h = run(far_fields());
    let before = all_lines(&h);
    // A field of the layout's own occurrence.
    enter(&mut h, 111, 1);
    retype(&mut h, "Top");
    assert_eq!(all_lines(&h), before);
    assert_eq!(values(&h, "Bills", "Nom"), ["Top", "B2"]);
    // One of a third occurrence, in the second of its product's rows.
    enter(&mut h, 112, 2);
    retype(&mut h, "Pen");
    assert_eq!(all_lines(&h), before);
    assert_eq!(values(&h, "Products", "Name"), ["Pen", "P2"]);
    let row = h.state().portal_row().map(|r| r.1);
    assert_eq!(row, Some(2), "the row typed in is the active one");
    // Tab stays in that row, there and back.
    key(&mut h, Key::Tab);
    retype(&mut h, "x3");
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2", "x3", "L4"]);
    h.key_press_modifiers(M::SHIFT, Key::Tab);
    h.run_steps(4);
    retype(&mut h, "Ink");
    assert_eq!(values(&h, "Products", "Name"), ["Ink", "P2"]);
    assert_eq!(h.state().portal_row().map(|r| r.1), Some(2));
    // No product: nowhere to type it.
    let before = all_lines(&h);
    enter(&mut h, 112, 3);
    typed(&mut h, "zz");
    assert_eq!(all_lines(&h), before);
    assert_eq!(values(&h, "Products", "Name"), ["Ink", "P2"]);
    // They are part of the bill's edit.
    h.state_mut().revert_record();
    h.run_steps(3);
    assert_eq!(values(&h, "Products", "Name"), ["P1", "P2"]);
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B2"]);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2", "L3", "L4"]);
}

/// The field's calculations and its name for screen readers are the row's.
#[test]
fn portal_rows_tell_their_own_fields() {
    let mut app = far_fields();
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let c = |s: &str| Some(design::objects::compile(d, s).unwrap());
    let (title, hide) = (c("\"of \" & Lines::Item"), c("Lines::Item = \"L2\""));
    let o = d.layouts[i].objects.iter_mut().find(|o| o.id == 112);
    let o = o.unwrap();
    (o.acc_title, o.hide) = (title, hide);
    let mut h = run(app);
    h.run_steps(2);
    let told = |n: &str| h.query_all_by_role_and_label(Role::TextInput, n).count();
    assert_eq!(["of L1", "of L2", "of L3"].map(told), [1, 0, 1]);
    // APP-13 v1.4 §2.6.2: a row's field without a label nor a title has no
    // name.
    let name = |s: &str| {
        let mut all = h.query_all_by_role(Role::TextInput);
        let n = all.find(|n| n.accesskit_node().value().as_deref() == Some(s));
        n.unwrap().accesskit_node().label()
    };
    assert_eq!(["L1", "L2"].map(name), [None, None]);
    assert_eq!([painted(&h, "P1"), painted(&h, "P2")], [4, 0]);
}

/// A radio button set and a container there: the related record's too.
#[test]
fn portal_rows_radio_buttons_and_containers_of_other_tables() {
    use fmp12::valuelists::Source;
    let mut app = far_fields();
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let names = Source::Custom("Pen\rP1\rP2".into());
    let list = d.db.add_value_list(&mut d.file, "Names", &names).unwrap();
    let p =
        d.db.tables
            .iter()
            .find(|t| t.name == "Products")
            .unwrap()
            .id;
    let pic = FieldSpec::new("Pic", DataType::Container);
    let pic = d.db.add_field(&mut d.file, p, &pic).unwrap();
    let l = &mut d.layouts[i];
    let o = l.objects.iter_mut().find(|o| o.id == 112).unwrap();
    (o.display, o.value_list) = (4, Some(list));
    let to = o.field.unwrap().0;
    let o = l.objects.iter_mut().find(|o| o.id == 113).unwrap();
    o.field = Some((to, u64::from(pic), 1));
    let mut h = run(app);
    let targets = container::shown(&h.ctx).into_iter().map(|x| (x.1.0, x.1.1));
    let mut targets: Vec<_> = targets.collect();
    targets.sort_unstable();
    assert_eq!(targets, [(p, 0), (p, 0), (p, 1)]);
    let before = all_lines(&h);
    // The lowest « Pen »: the third row's.
    let at = h.query_all_by_label("Pen").map(|n| n.rect().center());
    let at = at.max_by(|a, b| a.y.total_cmp(&b.y)).expect("Pen");
    press(&mut h, at);
    h.run_steps(3);
    assert_eq!(values(&h, "Products", "Name"), ["Pen", "P2"]);
    assert_eq!(all_lines(&h), before);
}

/// In Find mode a portal's field of another table is a criterion on that
/// table's.
#[test]
fn portal_criteria_on_other_tables() {
    for (id, text, found) in [(111, "B2", "B2"), (112, "P2", "B1")] {
        let mut h = run(far_fields());
        ctrl(&mut h, Key::F);
        enter(&mut h, id, 0);
        typed(&mut h, text);
        h.state_mut().perform_find();
        h.run_steps(3);
        assert_eq!(shown(&mut h).0, [found], "{id}");
    }
}

/// List view's rows showing one related record: the typing and Tab stay in
/// the row entered.
#[test]
fn list_view_rows_sharing_a_related_record() {
    let mut app = no_portal(far_fields());
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let at = |n: &str, f: &str| {
        let to = d.db.occurrences.iter().find(|o| o.name == n).unwrap().id;
        let f = d.db.table_of(to).unwrap().field_by_name(f).unwrap().id;
        Some((u64::from(to), u64::from(f), 1))
    };
    let (name, item) = (at("Products", "Name"), at("Lines", "Item"));
    let l = &mut d.layouts[i];
    l.table_occurrence = item.unwrap().0 as _;
    l.objects.retain(|o| o.id < 102);
    (l.objects[0].field, l.objects[1].field) = (name, item);
    l.tab_order = vec![100, 101];
    let mut h = run(app);
    h.state_mut().set_view(View::List);
    h.run_steps(3);
    enter(&mut h, 100, 2);
    retype(&mut h, "Pen");
    assert_eq!(values(&h, "Products", "Name"), ["Pen", "P2"]);
    key(&mut h, Key::Tab);
    retype(&mut h, "x3");
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2", "x3", "L4"]);
}

/// [`far_fields`] on bill 2, which has bill 1's Id: its rows are the same
/// lines, whose first related bill is bill 1.
fn twin_bills() -> App {
    let mut app = far_fields();
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (b, id) = (b.id, b.field_by_name("Id").unwrap().id);
    d.db.set_values(b, 1, &[(id, "1".into())]);
    app.go_to(1);
    app
}

/// LAY-02 §2.12: a field of the layout's own occurrence in a portal row is
/// the current record's, not the first one the row is related to: shown,
/// in calculations, printed, and typed in.
#[test]
fn the_layouts_own_field_in_a_portal_row() {
    let mut app = twin_bills();
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let c = |s: &str| Some(design::objects::compile(d, s).unwrap());
    let (title, hide) = (
        c("\"of \" & Bills::Nom & Lines::Item"),
        c("Bills::Nom = \"B1\" or Lines::Item = \"L2\""),
    );
    let o = d.layouts[i].objects.iter_mut().find(|o| o.id == 113);
    let o = o.unwrap();
    (o.acc_title, o.hide) = (title, hide);
    let mut h = run(app);
    assert_eq!(["B1", "B2"].map(|s| painted(&h, s)), [0, 10]);
    let told = |n: &str| h.query_all_by_role_and_label(Role::TextInput, n).count();
    assert_eq!(["of B2L1", "of B2L2", "of B2L3"].map(told), [1, 0, 1]);
    let before = all_lines(&h);
    enter(&mut h, 111, 1);
    retype(&mut h, "Top");
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "Top"]);
    assert_eq!(h.state().portal_row().map(|r| r.1), Some(1), "row 2 active");
    assert_eq!(all_lines(&h), before);
    key(&mut h, Key::Tab);
    assert_eq!([painted(&h, "Top"), painted(&h, "B1")], [10, 0]);
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    // Each of the two bills has its own name only, and as often.
    assert_eq!([painted(&h, "Top"), painted(&h, "B1")], [5, 5]);
}

/// The rows Save Records as Excel writes, its names row first, an absent
/// cell at the end of a row empty.
fn excel_rows(app: &mut App, current: bool) -> Vec<Vec<String>> {
    let bytes = app.excel_bytes(current, Default::default()).unwrap();
    let mut rows = engine::import::read_rows(engine::export::Format::Xlsx, &bytes).unwrap();
    let width = rows[0].len();
    rows.iter_mut().for_each(|r| r.resize(width, String::new()));
    rows
}

/// IO-02 v1.5 X25: fields in portals are columns too, by top then left.
/// A portal gives every related record, with a scroll bar or (🔸 not as
/// FileMaker, X26) without one, whatever its rows and initial row; two
/// portals go side by side; in a row the layout's own field is repeated,
/// another table's is the row's. A related field outside gives one value.
#[test]
fn excel_writes_the_rows_of_portals() {
    let mut app = far_fields();
    let i = app.layout;
    let objects = &mut app.doc.as_mut().unwrap().layouts[i].objects;
    objects.retain(|o| ![101, 102, 103].contains(&o.id));
    let at = |id: u64| objects.iter().position(|o| o.id == id).unwrap();
    let (portal, item) = (at(110), at(113));
    objects[portal].portal_flags = portal_flags::SCROLL_BAR;
    objects[portal].portal.as_mut().unwrap().1 = 1;
    let (mut second, mut field) = (objects[portal].clone(), objects[item].clone());
    (second.id, second.bounds.top, second.bounds.bottom) = (120, 400.0, 460.0);
    second.portal_flags = portal_flags::NEW;
    second.portal = second.portal.map(|p| (p.0, 2, 3));
    (field.id, field.parent) = (121, Some(120));
    // Outside a portal: the first related record's.
    let mut out = field.clone();
    (out.id, out.parent, out.bounds.top) = (122, None, 900.0);
    // Stored first: the stacking order plays no part.
    objects.splice(0..0, [out, second, field]);
    let rows = excel_rows(&mut app, false);
    let want = [
        [
            "Nom",
            "Nom",
            "Products::Name",
            "Lines::Item",
            "Lines::Item",
            "Lines::Item",
        ],
        ["B1", "B1", "P1", "L1", "L1", "L1"],
        ["", "B1", "P2", "L2", "L2", ""],
        ["", "B1", "P1", "L3", "L3", ""],
        ["", "B1", "", "L4", "L4", ""],
        ["B2", "", "", "", "", ""],
    ];
    assert_eq!(rows, want);
    assert_eq!(excel_rows(&mut app, true), want[..5], "the current record");
}

/// A summary field in a portal's row, saved as Excel, printed and
/// exported: as on screen, the lines' is that of the record's own lines and
/// the layout's that of the found set, not of every record of the table.
#[test]
fn a_summary_in_a_portal_is_the_records_own() {
    use fmp12::schema::SummaryOp;
    let mut app = far_fields();
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let find = |n: &str| d.db.tables.iter().find(|t| t.name == n).unwrap();
    let (l, b) = (find("Lines"), find("Bills"));
    let f = |t: &engine::Table, n: &str| t.field_by_name(n).unwrap().id;
    let (bill, qty, nom) = (f(l, "BillId"), f(l, "Qty"), f(b, "Nom"));
    let (l, b) = (l.id, b.id);
    // Bill 2's own line, of 9; bill 1's are 1, 2 and 1.
    d.db.set_values(l, 3, &[(bill, "2".into())]);
    let mut add = |t, n, op, of| {
        let s = FieldSpec::summary(n, op, of);
        u64::from(d.db.add_field(&mut d.file, t, &s).unwrap())
    };
    let total = add(l, "Tot", SummaryOp::Total, qty);
    let count = add(b, "Nb", SummaryOp::Count, nom);
    let objects = &mut d.layouts[i].objects;
    objects.retain(|o| [100, 110, 111, 113].contains(&o.id));
    for (id, f) in [(111, count), (113, total)] {
        let o = objects.iter_mut().find(|o| o.id == id).unwrap();
        o.field = o.field.map(|x| (x.0, f, 1));
    }
    let rows = excel_rows(&mut app, false);
    let want = [
        ["Nom", "Nb", "Lines::Tot"],
        ["B1", "2", "4"],
        ["", "2", "4"],
        ["", "2", "4"],
        ["B2", "2", "9"],
    ];
    assert_eq!(rows, want);
    let d = app.doc.as_ref().unwrap();
    let lay = &d.layouts[i];
    let to = (lay.table_occurrence & 0xFFF) as u32;
    let o = engine::export::Options {
        fields: vec!["Nom".into(), "Lines::Tot".into()],
        ..Default::default()
    };
    let csv = engine::export::export(&d.db, to, &[1], None, "", &o).unwrap();
    assert_eq!(String::from_utf8(csv).unwrap(), "\"B2\",\"9\"\r\n");
    // A merge field in the row, in Browse mode.
    let objects = &mut app.doc.as_mut().unwrap().layouts[i].objects;
    let o = objects.iter_mut().find(|o| o.id == 113).unwrap();
    (o.kind, o.field) = (K::TEXT, None);
    o.text = Some("T<<Lines::Tot>>".into());
    let mut h = run(app);
    assert_eq!([painted(&h, "T4"), painted(&h, "T13")], [3, 0]);
    // Printed: the found set's bills, only the first one here.
    let on = h.state().on(b);
    h.state_mut().found.insert(on, vec![0]);
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    // (The toolbar's page number and number of pages are a "1" too.)
    assert_eq!(["1", "2", "T4"].map(|s| painted(&h, s)), [5, 0, 3]);
}

/// 🔸 A portal on the layout's own occurrence lists the found set: each
/// record exported gives itself there, once; the current record alone, the
/// list.
#[test]
fn excel_of_a_portal_on_the_found_set() {
    let mut app = bills(3, 0, 1);
    let i = app.layout;
    let objects = &mut app.doc.as_mut().unwrap().layouts[i].objects;
    let own = objects[0].field;
    objects.retain(|o| [100, 110, 111].contains(&o.id));
    objects[1].portal.as_mut().unwrap().0 = own.unwrap().0 & 0xFFF;
    objects[1].portal_flags = portal_flags::SCROLL_BAR;
    objects[2].field = own;
    let all = [["Nom", "Nom"], ["B1", "B1"], ["B2", "B2"], ["B3", "B3"]];
    assert_eq!(excel_rows(&mut app, false), all);
    let one = [["Nom", "Nom"], ["B1", "B1"], ["", "B2"], ["", "B3"]];
    assert_eq!(excel_rows(&mut app, true), one);
}

/// `Self` in a row's « hide object when »: what its field shows.
#[test]
fn self_in_a_portal_row_is_the_value_shown() {
    let mut app = twin_bills();
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let hide = design::objects::compile(d, "Self = \"B1\" or Self = \"P2\"").unwrap();
    for o in &mut d.layouts[i].objects {
        if matches!(o.id, 111 | 112) {
            o.hide = Some(hide.clone());
        }
    }
    let h = run(app);
    assert_eq!(["B2", "P1", "P2"].map(|s| painted(&h, s)), [10, 4, 0]);
}

/// Script 90, as chosen in the Scripts menu: what it sees goes to `$$r`.
fn seen_by_a_script(h: &mut Harness<'_, App>) -> String {
    h.state_mut().pending_script = Some(90);
    h.run_steps(3);
    let g = &h.state().engine.as_ref().unwrap().session.globals;
    g.get(&("$$r".into(), 1)).unwrap().to_text()
}

const SEEN: &str = "Get ( ActivePortalRowNumber ) & \" \" & Bills::Nom & \" \" & \
                    Lines::Item & \" \" & Products::Name";

/// The empty last row shows the layout's own fields; typing in one edits
/// the current record and creates nothing (P45), in a field of the
/// portal's table creates a record (P44). The cursor there makes it the
/// active row: a script does not write in the first one.
#[test]
fn the_creation_row() {
    use crate::trigger_tests::script;
    let mut app = far_fields();
    script(&mut app, 90, "r", SEEN, None);
    let mut h = run(app);
    h.state_mut().go_to(1);
    h.run_steps(3);
    assert_eq!(painted(&h, "B2"), 4);
    enter(&mut h, 111, 0);
    assert_eq!(seen_by_a_script(&mut h), "1 B2  ");
    retype(&mut h, "Neuf");
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "Neuf"]);
    assert_eq!(values(&h, "Lines", "Item").len(), 4, "none created");
    enter(&mut h, 113, 0);
    typed(&mut h, "x");
    assert_eq!(values(&h, "Lines", "BillId"), ["1", "1", "1", "1", "2"]);
    assert_eq!(values(&h, "Lines", "Item")[4], "x");
    assert_eq!(seen_by_a_script(&mut h), "1 Neuf x ");
    // The new empty row, after the record's.
    enter(&mut h, 113, 1);
    assert_eq!(seen_by_a_script(&mut h), "2 Neuf  ");
    assert_eq!(painted(&h, "Neuf"), 6);
}

/// P41, P42: a script sees the active row, whatever its field the cursor is
/// in, or the row of its button; a trigger's parameter too. Without one,
/// the first related record.
#[test]
fn a_script_sees_the_active_portal_row() {
    use crate::trigger_tests::{on_object, script, trigger};
    let mut app = twin_bills();
    script(&mut app, 90, "r", SEEN, None);
    script(&mut app, 91, "p", "Get ( ScriptParameter )", None);
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let mut t = trigger(event::OBJECT_ENTER, 91);
    let param = design::objects::compile(d, "Lines::Item").unwrap();
    t.parameter = Some(fmp12::scripts::Calc(param));
    let mut b = d.layouts[i].objects.last().unwrap().clone();
    (b.id, b.kind, b.field) = (114, K::BUTTON, None);
    (b.bounds.left, b.bounds.right) = (405.0, 435.0);
    let mut step = fmp12::scripts::Step::new(fmp12::scripts::id::SET_VARIABLE);
    step.params = fmp12::scripts::StepParams::SetVariable {
        name: "$$r".into(),
        value: Some(fmp12::scripts::Calc(
            design::objects::compile(d, SEEN).unwrap(),
        )),
        repetition: None,
    };
    b.button = Some(step);
    d.layouts[i].objects.push(b);
    on_object(&mut app, 113, t);
    let mut h = run(app);
    assert_eq!(seen_by_a_script(&mut h), "0 B2 L1 P1");
    let global = |h: &Harness<'_, App>, n: &str| {
        let g = &h.state().engine.as_ref().unwrap().session.globals;
        g.get(&(n.to_string(), 1)).map(|v| v.to_text())
    };
    for id in [111, 112, 113] {
        enter(&mut h, id, 1);
        assert_eq!(seen_by_a_script(&mut h), "2 B2 L2 P2", "{id}");
    }
    assert_eq!(global(&h, "$$p").as_deref(), Some("L2"));
    // The button of another row than the cursor's.
    enter(&mut h, 114, 2);
    assert_eq!(global(&h, "$$r").as_deref(), Some("3 B2 L3 P1"));
}

/// P43: a field whose related record does not exist, and is not created:
/// the typing shows until the commit, which drops it without a message.
#[test]
fn typing_without_a_related_record_is_dropped() {
    use crate::trigger_tests::script;
    let mut app = far_fields();
    script(&mut app, 90, "r", SEEN, None);
    let mut h = run(app);
    let before = all_lines(&h);
    enter(&mut h, 112, 3);
    typed(&mut h, "Neu");
    assert!(painted(&h, "Neu") > 0);
    assert_eq!(h.state().portal_row().map(|r| r.1), Some(3));
    key(&mut h, Key::Tab);
    assert!(painted(&h, "Neu") > 0, "until the commit");
    assert!(h.state_mut().commit());
    h.run_steps(3);
    assert_eq!(painted(&h, "Neu"), 0);
    assert!(h.state().messages.is_empty() && h.state().alert.is_none());
    assert_eq!(all_lines(&h), before);
    assert_eq!(values(&h, "Products", "Name"), ["P1", "P2"]);
}

/// Records › Replace Field Contents proposes a global field's value, and
/// writes the repetition the cursor is in, not the first one.
#[test]
fn replace_a_global_field_or_a_repetition() {
    let mut app = no_portal(bills(2, 0, 1));
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
    let mut glob = FieldSpec::new("G", DataType::Text);
    glob.storage.global = true;
    let mut rep = FieldSpec::new("R", DataType::Text);
    rep.storage.repetitions = 2;
    let g = d.db.add_field(&mut d.file, b, &glob).unwrap();
    let r = d.db.add_field(&mut d.file, b, &rep).unwrap();
    let second = engine::rep_key(r, 2);
    d.db.set_values(b, 0, &[(g, "keep".into()), (r, "a1".into())]);
    d.db.set_values(b, 0, &[(second, "a2".into())]);
    d.db.set_values(b, 1, &[(r, "b1".into()), (second, "b2".into())]);
    let objects = &mut d.layouts[i].objects;
    for (o, f, n) in [(100, g, 1), (101, r, 2)] {
        let o = objects.iter_mut().find(|x| x.id == o).unwrap();
        o.field = o.field.map(|x| (x.0, u64::from(f), n));
    }
    let mut h = run(app);
    for (o, value) in [(100, "keep"), (101, "a2")] {
        enter(&mut h, o, 0);
        h.state_mut().open_replace_contents();
        h.run_steps(3);
        assert!(sees(&h, &format!("Replace with: \"{value}\"")), "{value}");
        h.get_by_label("Replace").click();
        h.run_steps(3);
    }
    let t = h.state().doc.as_ref().unwrap().db.table(b).unwrap();
    let raw = |rec, key| t.raw(rec, key).cloned().unwrap_or_default();
    assert_eq!(raw(0, g), "keep");
    assert_eq!([raw(0, r), raw(1, r)], ["a1", "b1"]);
    assert_eq!([raw(0, second), raw(1, second)], ["a2", "a2"]);
}

/// P46: Replace Field Contents with the cursor in a portal row asks about
/// the layout's found set and changes every record related to it.
#[test]
fn replace_from_a_portal_row() {
    let mut app = far_fields();
    let d = app.doc.as_mut().unwrap();
    let l = d.db.tables.iter().find(|t| t.name == "Lines").unwrap();
    let f = |n: &str| l.field_by_name(n).unwrap().id;
    let (l, bill, item) = (l.id, f("BillId"), f("Item"));
    // Line 4 is bill 2's, line 5 nobody's.
    d.db.set_values(l, 3, &[(bill, "2".into())]);
    let r = d.db.new_record(l).unwrap();
    d.db.set_values(l, r, &[(bill, "7".into()), (item, "L5".into())]);
    let mut h = run(app);
    let nom = values(&h, "Bills", "Nom");
    enter(&mut h, 113, 1);
    retype(&mut h, "R2");
    h.state_mut().open_replace_contents();
    h.run_steps(3);
    assert!(sees(&h, "contents of the field \"Item\" in the 2 records"));
    assert!(sees(&h, "Replace with: \"R2\""));
    h.get_by_label("Replace").click();
    h.run_steps(3);
    assert_eq!(values(&h, "Lines", "Item"), ["R2", "R2", "R2", "R2", "L5"]);
    // Not the layout's field of the same id.
    assert_eq!(values(&h, "Bills", "Nom"), nom);
    // Two hops away, by a calculation: each product once.
    enter(&mut h, 112, 1);
    h.state_mut().open_replace_contents();
    h.run_steps(3);
    let st = h.state_mut().m8.replace.as_mut().unwrap();
    (st.kind, st.calc) = (2, "Products::Name & \"!\"".into());
    h.run_steps(2);
    h.get_by_label("Replace").click();
    h.run_steps(3);
    assert_eq!(values(&h, "Products", "Name"), ["P1!", "P2!"]);
    // The layout's own field, from a row.
    enter(&mut h, 111, 1);
    h.state_mut().open_replace_contents();
    h.run_steps(3);
    assert!(sees(&h, "contents of the field \"Nom\""));
    h.get_by_label("Replace").click();
    h.run_steps(3);
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B1"]);
}

/// Tab out of a portal's field of another table validates that table's
/// record, and OK goes back to the row left.
#[test]
fn portal_rows_validate_other_tables_on_tab() {
    let mut app = far_fields();
    let d = app.doc.as_mut().unwrap();
    let p = d.db.tables.iter().find(|t| t.name == "Products").unwrap();
    let (p, name) = (p.id, p.field_by_name("Name").unwrap().id);
    let ed = fmp12::schema_edit::Editor::open(&d.file).unwrap();
    let mut spec = ed.field_spec(p, name).unwrap();
    spec.validation.max_chars = Some(3);
    spec.validation.allow_override = false;
    d.db.set_field(&mut d.file, p, name, &spec).unwrap();
    let mut h = run(app);
    enter(&mut h, 112, 2);
    retype(&mut h, "Penny");
    key(&mut h, Key::Tab);
    assert!(h.state().alert.is_some(), "at once");
    click(&mut h, "OK");
    retype(&mut h, "Ink");
    assert_eq!(values(&h, "Products", "Name"), ["Ink", "P2"]);
    assert_eq!(h.state().portal_row().map(|r| r.1), Some(2));
}

/// A field of a related occurrence of the layout's own table: Preview
/// shows the related record's, a criterion in it is on the related record.
#[test]
fn a_self_joins_field_in_preview_and_find_mode() {
    let app = || {
        let mut app = no_portal(bills(2, 0, 1));
        let i = app.layout;
        let d = app.doc.as_mut().unwrap();
        let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let id = |n: &str| b.field_by_name(n).unwrap().id;
        let (t, nom, ville) = (b.id, id("Nom"), id("Ville"));
        let bto = d.db.occurrences.iter().find(|o| o.name == "Bills");
        let bto = bto.unwrap().id;
        let next = d.db.add_occurrence(&mut d.file, t, "Next").unwrap();
        let rel = RelationshipSpec::equal(bto, ville, next, nom);
        d.db.add_relationship(&mut d.file, &rel).unwrap();
        d.db.set_values(t, 0, &[(ville, "B2".into())]);
        d.layouts[i].objects[1].field = Some((u64::from(next), u64::from(nom), 1));
        app
    };
    let mut h = run(app());
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    assert_eq!([painted(&h, "B1"), painted(&h, "B2")], [1, 2]);
    let mut h = run(app());
    ctrl(&mut h, Key::F);
    enter(&mut h, 101, 0);
    typed(&mut h, "B2");
    h.state_mut().perform_find();
    h.run_steps(3);
    assert_eq!(shown(&mut h).0, ["B1"]);
}

/// Table view: a column of another occurrence of the layout's own table
/// shows the related record's value and takes no typing; the own column's
/// typing goes to the record of its row.
#[test]
fn a_self_joins_column_in_table_view() {
    let app = |own: bool| {
        let mut app = no_portal(bills(2, 0, 1));
        let i = app.layout;
        let d = app.doc.as_mut().unwrap();
        let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let id = |n: &str| b.field_by_name(n).unwrap().id;
        let (t, nom, ville) = (b.id, id("Nom"), id("Ville"));
        let bto = d.db.occurrences.iter().find(|o| o.name == "Bills");
        let bto = bto.unwrap().id;
        let next = d.db.add_occurrence(&mut d.file, t, "Next").unwrap();
        let rel = RelationshipSpec::equal(bto, ville, next, nom);
        d.db.add_relationship(&mut d.file, &rel).unwrap();
        d.db.set_values(t, 0, &[(ville, "B2".into())]);
        let l = &mut d.layouts[i];
        l.objects[1].field = Some((u64::from(next), u64::from(nom), 1));
        let kept: &[u64] = if own { &[100, 101] } else { &[101] };
        l.objects.retain(|o| kept.contains(&o.id));
        l.tab_order.retain(|o| kept.contains(o));
        app
    };
    let inputs = |h: &Harness<'_, App>, v: &str| {
        let all = h.query_all_by_role(Role::TextInput);
        all.filter(|n| n.accesskit_node().value().as_deref() == Some(v))
            .count()
    };
    let mut h = as_table(app(true));
    // (An editor's own text is painted too, but clear.)
    assert_eq!((painted(&h, "B1"), painted(&h, "B2")), (2, 3));
    assert_eq!((inputs(&h, "B1"), inputs(&h, "B2")), (1, 1));
    click_cell(&mut h, Role::TextInput, "B1");
    retype(&mut h, "X");
    assert!(h.state_mut().commit_record());
    assert_eq!(values(&h, "Bills", "Nom"), ["X", "B2"]);
    // Alone, it is not taken for the record's own field.
    let mut h = as_table(app(false));
    assert_eq!((painted(&h, "B1"), painted(&h, "B2")), (0, 1));
    assert_eq!(inputs(&h, "B2"), 0);
    let at = painted_at(&h, "B2").unwrap() + egui::vec2(4.0, 4.0);
    press(&mut h, at);
    h.run_steps(3);
    typed(&mut h, "Z");
    assert!(h.state_mut().commit_record());
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B2"]);
}

/// A column's total is the exact sum, as a summary field's.
#[test]
fn a_columns_total_is_exact() {
    let mut app = no_portal(bills(2, 0, 1));
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (t, id) = (b.id, b.field_by_name("Id").unwrap().id);
    for (r, v) in [(0, "0.1"), (1, "0.2")] {
        d.db.set_values(t, r, &[(id, v.into())]);
    }
    d.layouts[i].objects[1].field.as_mut().unwrap().1 = u64::from(id);
    let mut h = as_table(app);
    h.get_by_label("Id").click_secondary();
    h.run_steps(2);
    h.get_by_label(views::tv("Show Total")).click();
    h.run_steps(3);
    let total = format!("{} ", views::tv("Total"));
    let all = h.query_all_by_label_contains(&total);
    // (The toolbar has « Total » too.)
    let total = all.max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    let total = total.unwrap().accesskit_node();
    let total = total.value().or_else(|| total.label()).unwrap();
    assert!(total.ends_with(" .3") || total.ends_with(" 0.3"), "{total}");
}

/// Two new lines committed together are checked with the numbers each will
/// get: the second one's is taken, so nothing is saved, and the next commit
/// tries others.
#[test]
fn two_new_rows_are_checked_with_their_own_serials() {
    let mut app = bills(1, 1, 4);
    let d = app.doc.as_mut().unwrap();
    let l = d.db.tables.iter().find(|t| t.name == "Lines").unwrap();
    let (l, ser) = (l.id, l.field_by_name("Ser").unwrap().id);
    let ed = fmp12::schema_edit::Editor::open(&d.file).unwrap();
    let mut spec = ed.field_spec(l, ser).unwrap();
    spec.validation.unique = true;
    spec.validation.allow_override = false;
    d.db.set_field(&mut d.file, l, ser, &spec).unwrap();
    d.db.set_values(l, 0, &[(ser, "8".into())]);
    let mut h = run(app);
    for row in [1, 2] {
        enter(&mut h, 111, row);
        typed(&mut h, "a");
    }
    key(&mut h, Key::Tab);
    assert!(!h.state_mut().commit_record(), "7 is free, 8 is taken");
    h.run_steps(2);
    click(&mut h, "OK");
    assert!(h.state_mut().commit_record());
    assert_eq!(values(&h, "Lines", "Ser"), ["8", "9", "10"]);
}

/// Set Field [ Nom ; `value` ] when the user changes Nom (object 100).
fn sets_nom(app: &mut App, value: &str) {
    use crate::trigger_tests::{on_object, trigger};
    use fmp12::scripts::{FieldRef, Script, Step, StepParams, id};
    let d = app.doc.as_ref().unwrap();
    let to = d.layouts[app.layout].objects[0].field.unwrap();
    let names = script::text::Names {
        db: &d.db,
        scripts: &[],
    };
    let mut set = Step::new(id::SET_FIELD);
    set.params = StepParams::SetField {
        field: Some(FieldRef {
            to: (to.0 & 0xFFF) as u32,
            field: to.1 as u32,
            repetition: 1,
        }),
        value: Some(names.compile_typed(value).unwrap()),
        repetition: None,
    };
    app.engine.as_mut().unwrap().scripts.push(Script {
        id: 90,
        name: "Sets".into(),
        options: 0,
        steps: vec![set],
    });
    on_object(app, 100, trigger(event::OBJECT_MODIFY, 90));
}

/// The field being typed in, set meanwhile by its OnObjectModify script,
/// then emptied: the calculation that read the script's value is emptied.
#[test]
fn a_field_a_script_set_then_emptied_empties_what_follows_it() {
    // The script still there, or gone, when the field is emptied; its value
    // may be the very text typed.
    for (stays, letter) in [(true, "a"), (false, "a"), (false, "A")] {
        let mut app = with_autos(no_portal(bills(1, 0, 1)));
        let d = app.doc.as_mut().unwrap();
        let t = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let (t, nom) = (t.id, t.field_by_name("Nom").unwrap().id);
        d.db.set_values(t, 0, &[(nom, String::new())]);
        sets_nom(&mut app, "Upper ( Bills::Nom )");
        let mut h = run(app);
        let now = |h: &Harness<'_, App>| ["Nom", "nR"].map(|f| values(h, "Bills", f).remove(0));
        enter(&mut h, 100, 0);
        typed(&mut h, letter);
        assert_eq!(now(&h), ["A", "A|x"], "the script's");
        if !stays {
            h.state_mut().doc.as_mut().unwrap().triggers.objects.clear();
        }
        h.key_press_modifiers(M::COMMAND, Key::A);
        h.run_steps(1);
        key(&mut h, Key::Delete);
        key(&mut h, Key::Tab);
        assert_eq!(now(&h), ["", ""], "{stays} {letter}");
    }
}

/// Revert Field gives back that field alone: a value typed before over a
/// calculation that follows it, and one typed since, are not lost.
#[test]
fn revert_field_keeps_what_was_typed_over_a_calculation() {
    let start = || {
        let mut app = with_range(false, false);
        let li = app.layout;
        let d = app.doc.as_mut().unwrap();
        let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
        for (o, n) in [(103, "Free"), (101, "Calc")] {
            let mut f = FieldSpec::new(n, DataType::Text);
            f.auto_enter.calculation = Some("\"n\" & Note".into());
            f.auto_enter.replace_existing = true;
            let f = d.db.add_field(&mut d.file, b, &f).unwrap();
            d.db.set_values(b, 0, &[(f, "n5".into())]);
            let o = d.layouts[li].objects.iter_mut().find(|x| x.id == o);
            o.unwrap().field.as_mut().unwrap().1 = u64::from(f);
        }
        run(app)
    };
    let now =
        |h: &Harness<'_, App>| ["Note", "Free", "Calc"].map(|f| values(h, "Bills", f).remove(0));
    // Typed before.
    let mut h = start();
    enter(&mut h, 103, 0);
    retype(&mut h, "mine");
    enter(&mut h, 102, 0);
    retype(&mut h, "50");
    key(&mut h, Key::Tab);
    assert_eq!(now(&h), ["50", "n50", "n50"]);
    click(&mut h, "Revert Field");
    assert_eq!(now(&h), ["5", "mine", "n5"]);
    // Typed since.
    let mut h = start();
    enter(&mut h, 102, 0);
    retype(&mut h, "50");
    enter(&mut h, 103, 0);
    retype(&mut h, "late");
    ctrl(&mut h, Key::ArrowDown);
    assert!(h.state().alert.is_some());
    click(&mut h, "Revert Field");
    assert_eq!(now(&h), ["5", "late", "n5"]);
}

/// Records › Replace Field Contents from a portal's empty last row has no
/// value to give: it writes nothing, where it emptied the field of every
/// related record.
#[test]
fn replace_from_an_empty_portal_row_writes_nothing() {
    let mut h = run(bills(1, 2, 4));
    enter(&mut h, 111, 0);
    enter(&mut h, 111, 2);
    h.state_mut().open_replace_contents();
    h.run_steps(3);
    h.get_by_label("Replace").click();
    h.run_steps(3);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2"]);
    let told: Vec<_> = h.state().messages.iter().map(|m| m.1.as_str()).collect();
    assert_eq!(told, ["Record is missing"]);
}

/// `bills` with system formats on, the system's French (LOC-01 §2.4.1), in
/// an English file; the line's Qty is `2.5`.
fn french_typing(rows: u32) -> Harness<'static, App> {
    let mut app = bills(2, 1, rows);
    let d = app.doc.as_mut().unwrap();
    let l = d.db.tables.iter().find(|t| t.name == "Lines").unwrap();
    let (l, qty) = (l.id, l.field_by_name("Qty").unwrap().id);
    d.db.set_values(l, 0, &[(qty, "2.5".into())]);
    let h = run(app);
    calc::functions::set_use_system_formats(true);
    h
}

/// LOC-01 §3.4 (DE02): `1,5` typed or pasted on a French computer is 1.5 in
/// an English file, not 15; its edit box shows `1,5` again, and leaving it
/// changes nothing. So in a portal's creation row and in Table view.
#[test]
fn a_decimal_comma_is_stored_as_the_files() {
    let mut h = french_typing(3);
    h.run_steps(2);
    enter(&mut h, 112, 0);
    assert_eq!(editor(&h).as_deref(), Some("2,5"));
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Lines", "Qty"), ["2.5"]);
    enter(&mut h, 112, 0);
    retype(&mut h, "1,5");
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Lines", "Qty"), ["1.5"]);
    // The creation row, typed then pasted at once.
    enter(&mut h, 112, 1);
    typed(&mut h, "3,5");
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Lines", "Qty"), ["1.5", "3.5"]);
    enter(&mut h, 112, 2);
    h.event(egui::Event::Paste("4,5".into()));
    h.run_steps(3);
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Lines", "Qty"), ["1.5", "3.5", "4.5"]);
    calc::functions::set_use_system_formats(false);
}

/// On a computer whose formats are not known `1.5` and `1,5` are both one
/// and a half, in a US file as in a new one, and show as they are read.
#[test]
#[ignore = "run alone: the computer's formats are one for the process"]
fn either_decimal_separator_on_an_unknown_computer() {
    let mut h = french_typing(1);
    calc::functions::set_computer_locale(None);
    h.run_steps(2);
    for typed in ["1,5", "2.5", "1.5", "3,5"] {
        enter(&mut h, 112, 0);
        retype(&mut h, typed);
        key(&mut h, Key::Tab);
        assert_eq!(values(&h, "Lines", "Qty"), [typed.replace(',', ".")]);
    }
    let new = fmp12::schema_edit::new_file("New").unwrap();
    let new = Database::load(&fmp12::File::from_bytes(new).unwrap()).unwrap();
    assert_eq!(
        new.file_locale().date_order,
        calc::functions::system_locale().date_order
    );
    calc::functions::set_use_system_formats(false);
}

/// LAY-03 V66: what is typed in a drop-down calendar's edit box is read as
/// in any other, and a day picked from it too.
#[test]
fn a_date_typed_in_a_calendar_field_is_the_systems() {
    let mut app = bills(2, 0, 1);
    let l = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[l];
    let o = l.objects.iter_mut().find(|o| o.id == 102).unwrap();
    o.display = 6;
    o.field_flags |= ff::ARROW;
    let mut h = run(app);
    calc::functions::set_use_system_formats(true);
    enter(&mut h, 102, 0);
    retype(&mut h, "03/04/2026");
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Bills", "Ne")[0], "4/3/2026");
    enter(&mut h, 102, 0);
    assert_eq!(editor(&h).as_deref(), Some("03/04/2026"));
    h.get_by_label("April 2026");
    h.get_by_label("5").click();
    h.run_steps(3);
    assert_eq!(values(&h, "Bills", "Ne")[0], "4/5/2026");
    calc::functions::set_use_system_formats(false);
}

/// A request is read in the system's form (LOC-01 §2.4.1): today inserted
/// in one finds today's record, not another day's or none.
#[test]
fn a_date_inserted_in_a_request_is_read_as_that_day() {
    let mut app = no_portal(bills(2, 0, 1));
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (b, ne) = (b.id, b.field_by_name("Ne").unwrap().id);
    let today = d.db.eval_source("Get ( CurrentDate )", b, 0, Some(0));
    let day = today.to_date().unwrap();
    let mut h = run(app);
    calc::functions::set_use_system_formats(true);
    ctrl(&mut h, Key::F);
    enter(&mut h, 102, 0);
    ctrl(&mut h, Key::Minus);
    let (y, m, d) = calc::value::civil(day);
    let want = format!("{d:02}/{m:02}/{y}");
    assert_eq!(
        h.state().request.get(&ne).map(|s| s.trim()),
        Some(want.as_str())
    );
    calc::functions::set_use_system_formats(false);
}

/// *Use System Formats* is a file's (LOC-01 §2.2): a second file opened
/// under its own formats does not change how the first reads what is typed.
#[test]
fn a_second_file_keeps_its_formats_to_itself() {
    use fmstore::file_options::{TextEntry, set_data_entry_choice};
    let mut second = fmp12::schema_edit::new_file("Other").unwrap();
    let own = set_data_entry_choice(&mut second, TextEntry::File, Default::default());
    assert!(own.unwrap());
    let mut h = french_typing(1);
    h.state_mut().open_more("Other".into(), second);
    h.run_steps(4);
    assert_eq!(h.state().others.len(), 1);
    // (The other's window is drawn over this one here: no click.)
    h.ctx
        .data_mut(|x| x.insert_temp(objects::focus_id(), 102u64));
    h.run_steps(3);
    retype(&mut h, "03/04/2026");
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Bills", "Ne")[0], "4/3/2026");
    calc::functions::set_use_system_formats(false);
}

/// A Table view shows a value as its cell will once entered.
#[test]
fn table_view_in_the_system_form() {
    let mut h = french_typing(1);
    let a = h.state_mut();
    let d = a.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (b, ne) = (b.id, b.field_by_name("Ne").unwrap().id);
    d.db.set_values(b, 0, &[(ne, "4/3/2026".into())]);
    a.set_view(View::Table);
    h.run_steps(4);
    let cells = |h: &Harness<'_, App>| -> Vec<String> {
        let all = h.get_all_by_role(Role::TextInput);
        all.filter_map(|n| n.accesskit_node().value()).collect()
    };
    assert!(
        cells(&h).contains(&"03/04/2026".to_string()),
        "{:?}",
        cells(&h)
    );
    calc::functions::set_use_system_formats(false);
    h.run_steps(4);
    assert!(cells(&h).contains(&"4/3/2026".to_string()));
}

/// A date of a value list goes into a request in the form requests are
/// read in, and finds its record.
#[test]
fn a_listed_date_picked_in_a_request() {
    let mut app = no_portal(bills(2, 0, 1));
    let n = app.layout;
    let d = app.doc.as_mut().unwrap();
    let dates = fmp12::valuelists::Source::Custom("4/3/2026".into());
    let list = d.db.add_value_list(&mut d.file, "Dates", &dates).unwrap();
    d.db.locale = fmp12::schema::Locale::default();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (b, ne) = (b.id, b.field_by_name("Ne").unwrap().id);
    d.db.set_values(b, 1, &[(ne, "4/3/2026".into())]);
    let l = &mut d.layouts[n];
    let o = l.objects.iter_mut().find(|o| o.id == 102).unwrap();
    (o.display, o.value_list) = (1, Some(list));
    let mut h = run(app);
    calc::functions::set_use_system_formats(true);
    ctrl(&mut h, Key::F);
    enter(&mut h, 102, 0);
    h.get_by_label("03/04/2026").click();
    h.run_steps(3);
    assert_eq!(
        h.state().request.get(&ne).map(String::as_str),
        Some("03/04/2026")
    );
    key(&mut h, Key::Enter);
    assert_eq!(shown(&mut h).0, ["B2"]);
    calc::functions::set_use_system_formats(false);
}

/// Preview is drawn again when *Use System Formats* changes.
#[test]
fn preview_follows_use_system_formats() {
    let mut app = no_portal(bills(1, 0, 1));
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (b, ne) = (b.id, b.field_by_name("Ne").unwrap().id);
    d.db.set_values(b, 0, &[(ne, "4/3/2026".into())]);
    let l = &mut d.layouts[app.layout];
    let o = l.objects.iter_mut().find(|o| o.id == 102).unwrap();
    o.format = Some(fmp12::formats::Format::new_default());
    app.mode = Some(Mode::Preview);
    let mut h = run(app);
    let drawn = |h: &Harness<'_, App>, s: &str| {
        let is = |c: &egui::epaint::ClippedShape| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == s);
        h.output().shapes.iter().any(is)
    };
    assert!(drawn(&h, "4/3/2026"));
    calc::functions::set_use_system_formats(true);
    h.run_steps(3);
    assert!(drawn(&h, "03/04/2026"), "still the file's form");
    calc::functions::set_use_system_formats(false);
}

/// A click under the one line of a tall field enters that field, in the
/// row clicked; Tab goes on from it in the tab order; a field without
/// entry stays closed.
#[test]
fn a_click_low_in_a_tall_field_enters_it() {
    let mut app = no_portal(bills(3, 0, 1));
    let l = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[l];
    for o in &mut l.objects {
        o.bounds.bottom += 50.0;
    }
    let closed = l.objects.iter_mut().find(|o| o.id == 101);
    closed.unwrap().field_flags |= ff::FO_BROWSE_VIEW;
    l.parts.iter_mut().find(|p| p.kind == 4).unwrap().height = 100.0;
    let mut h = run(app);
    h.state_mut().set_view(View::List);
    h.run_steps(3);
    let low = |h: &mut Harness<'_, App>, id: u64, row: f64| {
        let l = layout(h);
        let b = l.absolute(l.objects.iter().find(|o| o.id == id).unwrap());
        let origin = egui::Id::NULL.with("bc_browse_origin");
        let origin: egui::Pos2 = h.ctx.data(|d| d.get_temp(origin)).unwrap();
        let at = egui::vec2(b.left as f32 + 30.0, (b.bottom - 5.0 + 100.0 * row) as f32);
        press(h, origin + at);
        h.run_steps(3);
    };
    low(&mut h, 100, 1.0);
    retype(&mut h, "low");
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "low", "B3"]);
    low(&mut h, 101, 1.0);
    typed(&mut h, "no");
    assert_eq!(values(&h, "Bills", "Ville"), ["V3", "V2", "V1"]);
}

/// LOC-01 §2.4: a merge field shows a date as the field beside it, in an
/// English and in a French file.
#[test]
fn a_merged_date_is_in_the_active_form() {
    let mut app = no_portal(bills(1, 0, 1));
    let to = app.occ().unwrap().0;
    let mut merged = |french: bool, stored: &str| {
        let d = app.doc.as_mut().unwrap();
        d.db.locale = if french {
            french_file()
        } else {
            Default::default()
        };
        let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let (b, ne) = (b.id, b.field_by_name("Ne").unwrap().id);
        d.db.set_values(b, 0, &[(ne, stored.into())]);
        let found = engine::FoundSet {
            table: b,
            records: &[0],
            sort: &[],
        };
        let found = (found, &[][..], SumOver::Record);
        // LAY-D4 R23: a variable too, and in the text's own formats.
        let day = calc::Value::Date(calc::value::day_number(2026, 4, 3));
        let vars: Globals = [("$$d", day), ("$$n", calc::Value::int(-12))]
            .map(|(n, v)| ((n.to_string(), 1), v))
            .into();
        let mut own = fmp12::formats::Format::new_default();
        own.fmt.number.style = fmp12::formats::NumberStyle::Percent;
        let merge = |s, f| merge_fields(d, &vars, s, (true, f), to, Some(0), found);
        assert_eq!(merge("on <<$$D>>", None), merge("on <<Ne>>", None));
        assert_eq!(merge("on <<$$d>>", Some(&own)), merge("on <<Ne>>", None));
        assert!(merge("<<$$n>>", Some(&own)).contains("1200"));
        merge("on <<Ne>>", None)
    };
    calc::functions::set_use_system_formats(true);
    assert_eq!(merged(false, "4/3/2026"), "on 03/04/2026");
    assert_eq!(merged(true, "03/04/2026"), "on 03/04/2026");
    calc::functions::set_use_system_formats(false);
    assert_eq!(merged(false, "4/3/2026"), "on 4/3/2026");
    assert_eq!(merged(true, "03/04/2026"), "on 03/04/2026");
}

/// A field or table deleted since is named in Browse and Preview, in a text
/// and in a field object, as in FileMaker. In Find mode a text leaves out its
/// fields, these and others, and keeps its variables.
#[test]
fn missing_fields_are_named() {
    for mode in [Mode::Browse, Mode::Preview, Mode::Find] {
        let mut app = no_portal(bills(1, 0, 1));
        let to = app.occ().unwrap().0;
        let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
        l.objects.truncate(4);
        for (i, (to, f)) in [(to, 99), (900, 1)].into_iter().enumerate() {
            let text = format!("A <<{}>> b", fmp12::layouts::merge_ref_text(to, f, false));
            let o = &mut l.objects[i];
            (o.kind, o.field, o.text) = (K::TEXT, None, Some(text));
            l.objects[i + 2].field = Some((to.into(), f.into(), 1));
        }
        let mut h = run(app);
        match mode {
            Mode::Find => h.state_mut().enter_find(),
            _ => h.state_mut().mode = Some(mode),
        }
        h.run_steps(3);
        let drawn = |s: &str| {
            let shapes = h.output().shapes.iter();
            let same = |c: &&egui::epaint::ClippedShape| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == s);
            shapes.filter(same).count()
        };
        if mode == Mode::Find {
            assert_eq!(drawn("A  b"), 2);
            continue;
        }
        for what in ["<Field Missing>", "<Table Missing>"] {
            assert_eq!(drawn(&format!("A {what} b")), 1, "{mode:?} {what}");
            assert_eq!(drawn(what), 1, "{mode:?} {what}");
        }
    }
}

/// LAY-09 v1.13 §2.4.1: `<<Nom[2]>>` shows the second repetition, in Browse
/// and Preview.
#[test]
fn a_merge_field_shows_its_repetition() {
    for mode in [Mode::Browse, Mode::Preview] {
        let mut app = no_portal(bills(1, 0, 1));
        let to = app.occ().unwrap().0;
        let d = app.doc.as_mut().unwrap();
        let b = d.db.tables.iter_mut().find(|t| t.name == "Bills").unwrap();
        let f = b.fields.iter_mut().find(|f| f.name == "Nom").unwrap();
        f.def.options[25] = 3;
        let f = f.id;
        for (rep, v) in [(1, "n1"), (2, "n2"), (3, "n3")] {
            (b.records[0].values).insert(engine::rep_key(f, rep), v.to_string());
        }
        let r = |rep| fmp12::layouts::merge_rep_text(to, f, rep, false);
        let o = &mut d.layouts[app.layout].objects;
        o.truncate(1);
        let text = format!("A<<{}>>B<<{}>>C<<{}>>", r(2), r(3), r(1));
        (o[0].kind, o[0].field, o[0].text) = (K::TEXT, None, Some(text));
        let mut h = run(app);
        h.state_mut().mode = Some(mode);
        h.run_steps(3);
        let drawn =
            h.output().shapes.iter().any(
                |c| matches!(&c.shape, egui::Shape::Text(t) if t.galley.text() == "An2Bn3Cn1"),
            );
        assert!(drawn, "{mode:?}");
    }
}

/// An empty merge field that is by itself on its line leaves no blank line
/// in Browse and Preview, in a plain text and in one with styles; filled in,
/// it has its line. A line left blank in the layout stays.
#[test]
fn an_empty_merge_field_leaves_no_blank_line() {
    use fmstore::styled::{ParaStyle, align, encode_runs};
    // How far under a label's first line its last one is drawn.
    let last = |text: &str, second: &str, styled: bool, mode: Mode| {
        let mut app = no_portal(bills(1, 0, 1));
        let i = app.layout;
        let d = app.doc.as_mut().unwrap();
        let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let [f1, f2] = ["F1", "F2"].map(|n| b.field_by_name(n).unwrap().id);
        let b = b.id;
        d.db.set_values(b, 0, &[(f1, second.into()), (f2, "last".into())]);
        let l = &mut d.layouts[i];
        l.parts.iter_mut().find(|p| p.kind == 4).unwrap().height = 120.0;
        let o = &mut l.objects[0];
        (o.kind, o.field, o.text) = (K::TEXT, None, Some(text.into()));
        o.bounds.bottom = o.bounds.top + 90.0;
        if styled {
            let mut middle = ParaStyle::new(0, 1.0, align::LEFT);
            middle.set_align(align::CENTER);
            o.text_runs = vec![(2, encode_runs(&[(0, middle.0)]))];
        }
        let mut h = run(app);
        h.state_mut().mode = Some(mode);
        h.run_steps(3);
        let y = |s: &str| {
            let mut shapes = h.output().shapes.iter();
            let y = shapes.find_map(|c| match &c.shape {
                egui::Shape::Text(t) if t.galley.text() == s => Some(t.pos.y),
                _ => None,
            });
            y.unwrap_or_else(|| panic!("{s} in {text:?}"))
        };
        y("last") - y("B1")
    };
    let (three, two) = ("<<Nom>>\r<<F1>>\r<<F2>>", "<<Nom>>\r<<F2>>");
    for mode in [Mode::Browse, Mode::Preview] {
        for styled in [false, true] {
            let (one, full) = (last(two, "", styled, mode), last(three, "x", styled, mode));
            assert!(full > one * 1.5, "{mode:?} {styled}: {full} and {one}");
            assert_eq!(last(three, "", styled, mode), one, "{mode:?} {styled}");
            let blank = last("<<Nom>>\r\r<<F2>>", "", styled, mode);
            assert_eq!(blank, full, "{mode:?} {styled}");
        }
    }
}

/// What follows a tab stands at the same place in Preview as in Browse: at
/// the next half inch after the words before it.
#[test]
fn a_tab_leads_to_its_stop_in_preview() {
    let text = "Elderberry\t2 trees\tNorth";
    let after_tabs = |styled: bool, mode: Mode| {
        let mut app = no_portal(bills(1, 0, 1));
        let i = app.layout;
        let o = &mut app.doc.as_mut().unwrap().layouts[i].objects[0];
        (o.kind, o.field, o.text) = (K::TEXT, None, Some(text.into()));
        o.bounds.right = o.bounds.left + 300.0;
        if styled {
            let red = fmstore::styled::CharStyle::new(4, 0, 0, 0, [200, 0, 0, 255]);
            o.text_runs = vec![(1, fmstore::styled::encode_runs(&[(0, red.0)]))];
        }
        let mut h = run(app);
        h.state_mut().mode = Some(mode);
        h.run_steps(3);
        let line = h.output().shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.galley.clone()),
            _ => None,
        });
        let line = line.unwrap();
        let two = line.rows[0].glyphs.windows(2);
        let after = two.filter(|two| two[0].chr == '\t').map(|two| two[1].pos.x);
        after.collect::<Vec<_>>()
    };
    for styled in [false, true] {
        let [browse, preview] = [Mode::Browse, Mode::Preview].map(|m| after_tabs(styled, m));
        assert_eq!(browse.len(), 2, "{styled}");
        for (a, b) in browse.iter().zip(&preview) {
            assert!((a - b).abs() < 1.1, "{styled}: {browse:?} and {preview:?}");
        }
    }
}

/// The lines under and through a text and the color behind it stand at the
/// same places in Preview as in Browse.
#[test]
fn lines_stand_in_preview_as_in_browse() {
    use fmstore::styled::{CharStyle, attr, mask};
    let text = "Two words";
    let marks = |mode: Mode| {
        let mut app = no_portal(bills(1, 0, 1));
        let i = app.layout;
        let o = &mut app.doc.as_mut().unwrap().layouts[i].objects[0];
        (o.kind, o.field, o.text) = (K::TEXT, None, Some(text.into()));
        o.bounds.right = o.bounds.left + 300.0;
        let lines = mask::UNDERLINE | mask::STRIKE | mask::HIGHLIGHT;
        let mut all = CharStyle::new(lines, 0, 0, 0, [0; 4]);
        for a in [attr::DOUBLE_UNDERLINE, attr::STRIKE, attr::HIGHLIGHT] {
            all.set_attr(a, true);
        }
        o.text_runs = vec![(1, fmstore::styled::encode_runs(&[(0, all.0)]))];
        let mut h = run(app);
        h.state_mut().mode = Some(mode);
        h.run_steps(3);
        let line = h.output().shapes.iter().find_map(|c| match &c.shape {
            egui::Shape::Text(t) if t.galley.text() == text => Some(t.galley.clone()),
            _ => None,
        });
        let line = line.unwrap();
        let row = &line.rows[0];
        let first = row.glyphs[0].pos;
        let marks = crate::display::marks_of(row);
        let place = |(r, _): &(egui::Rect, _)| r.translate(-first.to_vec2());
        marks.iter().map(place).collect::<Vec<_>>()
    };
    let [browse, preview] = [Mode::Browse, Mode::Preview].map(marks);
    assert_eq!((browse.len(), preview.len()), (4, 4));
    for (a, b) in browse.iter().zip(&preview) {
        let apart = (a.min - b.min).abs().max((a.max - b.max).abs());
        assert!(apart.max_elem() < 1.1, "{browse:?} and {preview:?}");
    }
}

/// A French file's formats.
fn french_file() -> fmp12::schema::Locale {
    fmp12::schema::Locale {
        language: 24,
        date_order: fmp12::schema::DateOrder::Dmy,
        decimal: ',',
        am: String::new(),
        pm: String::new(),
        ..Default::default()
    }
}

/// APP-04 in a date edited in the system's form: undone and redone, by the
/// keys and by the Edit menu, it is one of the two days typed.
#[test]
fn a_typed_date_is_undone_as_that_date() {
    let (was, new) = ("4/3/2026", "4/5/2026");
    for (menus, redo, want) in [(false, false, was), (false, true, new), (true, false, was)] {
        let mut app = no_portal(bills(1, 0, 1));
        let d = app.doc.as_mut().unwrap();
        let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
        let (b, ne) = (b.id, b.field_by_name("Ne").unwrap().id);
        d.db.set_values(b, 0, &[(ne, was.into())]);
        let mut h = run(app);
        calc::functions::set_use_system_formats(true);
        enter(&mut h, 102, 0);
        retype(&mut h, "05/04/2026");
        for (step, k) in [("Undo", Key::Z), ("Redo", Key::Y)] {
            if step == "Undo" || redo {
                match menus {
                    true => menu(&mut h, tr("Edit"), step),
                    false => ctrl(&mut h, k),
                }
            }
        }
        key(&mut h, Key::Tab);
        assert_eq!(values(&h, "Bills", "Ne"), [want], "{menus} {redo}");
        calc::functions::set_use_system_formats(false);
    }
}

/// Insert › From Last Visited Record in a French file: the same day.
#[test]
fn the_last_visited_date_is_the_same_in_a_french_file() {
    let mut app = no_portal(bills(2, 0, 1));
    let d = app.doc.as_mut().unwrap();
    d.db.locale = french_file();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    let (b, ne) = (b.id, b.field_by_name("Ne").unwrap().id);
    d.db.set_values(b, 1, &[(ne, "04/03/2026".into())]);
    let mut h = run(app);
    calc::functions::set_use_system_formats(true);
    ctrl(&mut h, Key::ArrowDown);
    ctrl(&mut h, Key::ArrowUp);
    enter(&mut h, 102, 0);
    ctrl(&mut h, Key::Quote);
    key(&mut h, Key::Tab);
    assert_eq!(values(&h, "Bills", "Ne"), ["04/03/2026"; 2]);
    calc::functions::set_use_system_formats(false);
}

/// APP-12 §2.3: Find Selected takes the text selected in the edit box, and
/// Find/Replace works on that text.
#[test]
fn a_number_is_replaced_as_it_is_shown() {
    let mut h = french_typing(1);
    enter(&mut h, 112, 0);
    h.key_press_modifiers(M::COMMAND, Key::A);
    h.run_steps(3);
    let a = h.state_mut();
    a.find_selected();
    assert_eq!(a.find_texts().unwrap().0, "2,5");
    calc::functions::set_use_system_formats(false);
}

/// SCR-21 §2.3.2: a dialog's input is read as its field's edit box. A date
/// that is none for the computer and another day for the file is asked for
/// again, nothing stored.
#[test]
fn a_date_in_a_custom_dialog_is_the_systems() {
    use fmp12::scripts::{Calc, DialogButton, DialogInput, FieldRef, Step, StepParams, Target};
    let mut app = no_portal(bills(1, 0, 1));
    let d = app.doc.as_mut().unwrap();
    let to = d.db.occurrences.iter().find(|o| o.name == "Bills");
    let to = to.unwrap().id;
    let field = d.db.table_of(to).unwrap().field_by_name("Ne").unwrap().id;
    let lit = |s: &str| Some(Calc(fmp12::save::text_literal_tokens(s)));
    let button = |s, commit| DialogButton {
        label: lit(s),
        commit,
    };
    let mut ask = Step::new(fmp12::scripts::id::SHOW_CUSTOM_DIALOG);
    ask.params = StepParams::ShowCustomDialog {
        title: lit("Ask"),
        message: lit("When?"),
        buttons: vec![button("Set it", true), button("No", false)],
        inputs: [
            DialogInput {
                target: Target::Field(FieldRef {
                    to,
                    field,
                    repetition: 1,
                }),
                label: lit("Day"),
                password: false,
            },
            Default::default(),
            Default::default(),
        ],
    };
    let mut h = run(app);
    calc::functions::set_use_system_formats(true);
    h.state_mut().start_run(move |e, h| e.start_step(h, &ask));
    h.run_steps(3);
    let answer = |h: &mut Harness<'_, App>, text: &str| {
        h.state_mut().active.as_mut().unwrap().inputs[0] = text.into();
        h.run_steps(2);
        h.get_by_label("Set it").click();
        h.run_steps(4);
    };
    answer(&mut h, "12/25/26");
    assert!(h.state().active.is_some(), "the dialog stays");
    assert_eq!(h.state().messages.len(), 1);
    assert_eq!(values(&h, "Bills", "Ne"), [""]);
    h.state_mut().messages.clear();
    answer(&mut h, "03/04/2026");
    assert!(h.state().active.is_none());
    assert_eq!(values(&h, "Bills", "Ne"), ["4/3/2026"]);
    calc::functions::set_use_system_formats(false);
}

/// A script paused inside Open Transaction … Commit Transaction, and a
/// button's Perform Script (« current script: Resume ») clicked meanwhile:
/// once the paused script has gone on to its Commit Transaction, what it
/// set before the pause and after it is all there, or none of it. (Without
/// the button, all of it.)
#[test]
fn a_buttons_script_keeps_the_paused_scripts_transaction() {
    use fmp12::scripts::{FieldRef, Script, Step, StepParams, id};
    for button in [false, true] {
        let mut app = bills(1, 0, 1);
        let d = app.doc.as_mut().unwrap();
        let shown = d.layouts[app.layout].clone();
        let l = d.db.layouts.iter_mut().find(|l| l.id == shown.id).unwrap();
        *l = shown;
        let to = d.db.occurrences.iter().find(|o| o.name == "Bills").unwrap();
        let t = d.db.table(to.base_table).unwrap();
        let names = script::text::Names {
            db: &d.db,
            scripts: &[],
        };
        let set = |field: &str, value: &str| {
            let mut step = Step::new(id::SET_FIELD);
            step.params = StepParams::SetField {
                field: Some(FieldRef {
                    to: to.id,
                    field: t.field_by_name(field).unwrap().id,
                    repetition: 1,
                }),
                value: Some(names.compile(value).unwrap()),
                repetition: None,
            };
            step
        };
        let mut pause = Step::new(id::PAUSE_RESUME);
        pause.params = StepParams::Pause(None);
        let mut ran = Step::new(id::SET_VARIABLE);
        ran.params = StepParams::SetVariable {
            name: "$$ran".into(),
            value: Some(names.compile("1").unwrap()),
            repetition: None,
        };
        let a = vec![
            Step::new(id::OPEN_TRANSACTION),
            set("Nom", "\"before\""),
            pause,
            set("Ville", "\"after\""),
            Step::new(id::COMMIT_TRANSACTION),
        ];
        let script = |id, name: &str, steps| Script {
            id,
            name: name.into(),
            steps,
            ..Default::default()
        };
        app.engine.as_mut().unwrap().scripts = vec![script(1, "A", a), script(2, "B", vec![ran])];
        let mut h = run(app);
        h.state_mut().start_run(move |e, x| e.start(x, 1, None));
        h.run_steps(3);
        assert!(h.state().active.is_some(), "not paused");
        if button {
            // Perform Script [B], the current script resumed afterwards.
            let mut b = Step::new(id::PERFORM_SCRIPT);
            b.params = StepParams::PerformScript {
                script: Some(2),
                parameter: None,
            };
            b.arg = 3;
            h.state_mut().run_button(b, 0.0);
            let e = h.state().engine.as_ref().unwrap();
            let ran = e.session.globals.get(&("$$ran".to_string(), 1));
            assert_eq!(ran.map(|v| v.to_text()).as_deref(), Some("1"), "B ran");
        } else {
            h.state_mut().answer(script::Answer::Continue, 0.0);
        }
        h.run_steps(3);
        assert!(h.state().active.is_none(), "A has not ended");
        let got = [values(&h, "Bills", "Nom"), values(&h, "Bills", "Ville")].concat();
        assert!(
            got == ["before", "after"] || got == ["B1", "V1"],
            "button {button}: {got:?}"
        );
    }
}

/// `bills` with one more field of each kind that is typed in another form
/// than it is stored in, on the layout: a time (120), a decimal number
/// (121), a global date (122), a date's second repetition (123).
fn every_kind() -> App {
    let mut app = bills(3, 2, 3);
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let b = d.db.tables.iter().find(|t| t.name == "Bills").unwrap().id;
    let mut add = |id: u64, name: &str, ty, global: bool, rep: u16| {
        let mut f = FieldSpec::new(name, ty);
        f.storage.global = global;
        f.storage.repetitions = rep;
        let f = d.db.add_field(&mut d.file, b, &f).unwrap();
        let l = &mut d.layouts[li];
        let mut o = l.objects.iter().find(|o| o.id == 102).unwrap().clone();
        let left = 10.0 + 130.0 * (id - 120) as f64;
        (o.id, o.bounds.left, o.bounds.right) = (id, left, left + 120.0);
        let up = l.parts.iter().find(|p| p.kind == 4).unwrap().top;
        (o.bounds.top, o.bounds.bottom) = (up + 160.0, up + 182.0);
        let to = o.field.unwrap().0;
        o.field = Some((to, u64::from(f), u32::from(rep).into()));
        l.objects.push(o);
        l.tab_order.push(id);
    };
    add(120, "Heure", DataType::Time, false, 1);
    add(121, "Prix", DataType::Number, false, 1);
    add(122, "G", DataType::Date, true, 1);
    add(123, "Rep", DataType::Date, false, 2);
    app
}

/// A real click on `label`: moved to, pressed and released in one frame
/// each.
fn real_click(h: &mut Harness<'_, App>, label: &str) {
    let at = h.query_all_by_label(label).last();
    let at = at.unwrap_or_else(|| panic!("no {label}")).rect().center();
    real_click_at(h, at);
}

fn real_click_at(h: &mut Harness<'_, App>, at: egui::Pos2) {
    h.event(egui::Event::PointerMoved(at));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: M::NONE,
        });
        h.run_steps(1);
    }
    h.run_steps(4);
}

/// `every_kind` running, system formats on, the last bill not found (so
/// that Show All is on).
fn typing_kinds(app: App) -> Harness<'static, App> {
    let mut h = run(app);
    let a = h.state_mut();
    let t = a.table().unwrap();
    let o = a.on(t);
    a.found(o).pop();
    calc::functions::set_use_system_formats(true);
    h.run_steps(2);
    h
}

/// Finding 0 of the 2026-12-29 review: every button of the status toolbar
/// and of the layout bar leaves the field being typed in first.
#[test]
fn every_toolbar_button_ends_the_field_being_typed() {
    for label in [
        "Next record",
        "Show All",
        "New Record",
        "Delete Record",
        "Share",
        "Find",
        "Sort",
        "List View",
        "Table View",
        "Preview",
        "Edit Layout",
    ] {
        let mut h = typing_kinds(every_kind());
        enter(&mut h, 102, 0);
        retype(&mut h, "16/02/2021");
        real_click(&mut h, label);
        let got = values(&h, "Bills", "Ne")[0].clone();
        calc::functions::set_use_system_formats(false);
        assert_eq!(got, "2/16/2021", "{label}");
    }
}

/// The same for every kind of field, by a click, a script's button, the
/// close box and a call that knows of no field.
#[test]
fn every_kind_of_field_is_kept_when_the_record_is_left() {
    type Way = (&'static str, fn(&mut Harness<'_, App>));
    let ways: [Way; 5] = [
        ("toolbar", |h| real_click(h, "Next record")),
        ("layout", |h| {
            h.state_mut().new_record();
        }),
        ("quit", |h| {
            h.state_mut().quit();
        }),
        ("script", |h| {
            let step = fmp12::scripts::Step::new(fmp12::scripts::id::COMMIT);
            h.state_mut().run_button(step, 0.0);
        }),
        ("copy", |h| {
            h.state_mut().commit_record();
        }),
    ];
    for (id, table, field, text, want) in [
        (101, "Bills", "Ville", "Nice", "Nice"),
        (102, "Bills", "Ne", "16/02/2021", "2/16/2021"),
        (
            103,
            "Bills",
            "Quand",
            "16/02/2021 10:30",
            "2/16/2021 10:30 AM",
        ),
        (112, "Lines", "Qty", "1,5", "1.5"),
        (120, "Bills", "Heure", "10:30", "10:30"),
        (121, "Bills", "Prix", "2,75", "2.75"),
        (122, "Bills", "G", "16/02/2021", "2/16/2021"),
        (123, "Bills", "Rep", "16/02/2021", "2/16/2021"),
    ] {
        for (name, way) in &ways {
            let mut h = typing_kinds(every_kind());
            enter(&mut h, id, 0);
            retype(&mut h, text);
            assert_eq!(editor(&h).as_deref(), Some(text), "{field}");
            way(&mut h);
            h.run_steps(4);
            let db = &h.state().doc.as_ref().unwrap().db;
            let t = db.tables.iter().find(|t| t.name == table).unwrap();
            let f = t.field_by_name(field).unwrap().id;
            let mut got: Vec<_> = t.records[0].values.iter().collect();
            got.extend(&t.globals);
            let at = |k: &u32| engine::split_rep_key(*k).0 == f;
            got.retain(|(k, v)| at(k) && !v.is_empty());
            let got: Vec<_> = got.into_iter().map(|x| x.1.clone()).collect();
            // Seconds or not, as the file writes a time.
            let got = got.concat();
            let kept = got.trim_end_matches(":00") == want || got == format!("{want}:00 AM");
            calc::functions::set_use_system_formats(false);
            assert!(kept, "{field} by {name}: {got:?}, not {want}");
        }
    }
}

/// A click on the toolbar runs what leaving the field runs: what follows
/// it (lookups, auto-enter calculations) and its triggers, once each; the
/// False of OnObjectValidate keeps the field and the record.
#[test]
fn a_toolbar_click_runs_what_leaving_the_field_runs() {
    use crate::trigger_tests::{on_object, script, trigger};
    let mut app = with_autos(no_portal(bills(2, 0, 1)));
    for (id, ev, letter) in [(91, event::OBJECT_SAVE, "S"), (92, event::OBJECT_EXIT, "X")] {
        script(&mut app, id, "log", &format!("$$log & \"{letter}\""), None);
        on_object(&mut app, 100, trigger(ev, id));
    }
    script(&mut app, 93, "log", "$$log & \"V\"", Some("$$stop <> 1"));
    on_object(&mut app, 100, trigger(event::OBJECT_VALIDATE, 93));
    let mut h = run(app);
    fn globals<'a>(h: &'a mut Harness<'_, App>) -> &'a mut Globals {
        &mut h.state_mut().engine.as_mut().unwrap().session.globals
    }
    let log = |h: &mut Harness<'_, App>| {
        let v = globals(h).remove(&("$$log".to_string(), 1));
        v.map(|v| v.to_text()).unwrap_or_default()
    };
    globals(&mut h).insert(("$$stop".into(), 1), calc::Value::int(1));
    enter(&mut h, 100, 0);
    retype(&mut h, "C");
    for _ in 0..2 {
        real_click(&mut h, toolbar::tx("Next record"));
        assert_eq!(log(&mut h), "V", "asked once a click");
        assert_eq!(shown(&mut h).1, "C", "the record stays");
        assert_eq!(editor(&h).as_deref(), Some("C"), "so does the field");
    }
    globals(&mut h).remove(&("$$stop".into(), 1));
    real_click(&mut h, toolbar::tx("Next record"));
    assert_eq!(log(&mut h), "VSX");
    assert_eq!(shown(&mut h).1, "B2");
    assert_eq!(values(&h, "Bills", "nR")[0], "C|x");
}

/// An entry that is no date keeps the field and the record, whatever was
/// to leave them, and shows its alert; nothing is stored.
#[test]
fn a_refused_entry_stops_what_leaves_the_record() {
    let mut h = typing_kinds(every_kind());
    enter(&mut h, 102, 0);
    retype(&mut h, "12/25/26");
    real_click(&mut h, toolbar::tx("Next record"));
    let refused = crate::entry_refused(&h.ctx);
    let quit = h.state_mut().quit();
    let (ne, at) = (values(&h, "Bills", "Ne")[0].clone(), shown(&mut h).1);
    h.get_by_label("OK").click();
    h.run_steps(5);
    let back = editor(&h);
    retype(&mut h, "16/02/2021");
    real_click(&mut h, toolbar::tx("Next record"));
    let after = values(&h, "Bills", "Ne")[0].clone();
    calc::functions::set_use_system_formats(false);
    assert!(refused && !quit);
    assert_eq!((ne.as_str(), at.as_str()), ("", "B1"));
    assert_eq!(back.as_deref(), Some("12/25/26"));
    assert_eq!(after, "2/16/2021");
}

/// A timer's script that goes away while a date is typed: the date is in
/// its record. One that stays disturbs neither the typing nor its text; one
/// that sets the field has the last word until the next key.
#[test]
fn a_timers_script_keeps_what_is_typed() {
    use fmp12::scripts::{Step, id};
    let timer = |h: &mut Harness<'_, App>, steps: Vec<Step>| {
        let e = h.state_mut().engine.as_mut().unwrap();
        e.scripts = vec![fmp12::scripts::Script {
            id: 90,
            name: "Timer".into(),
            steps,
            ..Default::default()
        }];
        let queue = &mut h.state_mut().trigger_queue;
        queue.push_back((90, None, (0, None)));
        h.run_steps(4);
    };
    let ne = |h: &Harness<'_, App>| values(h, "Bills", "Ne")[0].clone();
    let mut h = typing_kinds(every_kind());
    enter(&mut h, 102, 0);
    retype(&mut h, "16/0");
    timer(&mut h, vec![Step::new(id::COMMIT)]);
    let during = (editor(&h), ne(&h), crate::entry_refused(&h.ctx));
    typed(&mut h, "2/2021");
    timer(&mut h, vec![Step::new(id::COMMIT)]);
    key(&mut h, Key::Tab);
    let (stayed, open) = (ne(&h), h.state().editing.is_some());
    // Goes to another layout, then to another record.
    let mut gone = Vec::new();
    for step in [to_new_record(), Step::new(id::ENTER_FIND_MODE)] {
        enter(&mut h, 102, 0);
        retype(&mut h, "17/03/2022");
        timer(&mut h, vec![step]);
        gone.push((ne(&h), h.state().dirty || h.state().editing.is_some()));
        h.state_mut().mode = Some(Mode::Browse);
        let t = h.state_mut().table().unwrap();
        let o = h.state().on(t);
        h.state_mut().current.insert(o, 0);
        let d = h.state_mut().doc.as_mut().unwrap();
        let f = d.db.table(t).unwrap().field_by_name("Ne").unwrap().id;
        d.db.set_values(t, 0, &[(f, String::new())]);
        h.run_steps(3);
    }
    calc::functions::set_use_system_formats(false);
    assert_eq!(during, (Some("16/0".into()), String::new(), false));
    assert_eq!((stayed.as_str(), open), ("2/16/2021", true));
    for (v, unsaved) in gone {
        assert_eq!((v.as_str(), unsaved), ("3/17/2022", true));
    }
}

fn to_new_record() -> fmp12::scripts::Step {
    fmp12::scripts::Step::new(fmp12::scripts::id::NEW_RECORD)
}

/// What was typed is not written a second time: coming back to the record
/// after its date was changed elsewhere shows and keeps the new one.
#[test]
fn nothing_typed_is_written_again_later() {
    let mut h = typing_kinds(every_kind());
    enter(&mut h, 102, 0);
    retype(&mut h, "16/02/2021");
    real_click(&mut h, toolbar::tx("Next record"));
    let a = h.state_mut();
    let t = a.table().unwrap();
    let d = a.doc.as_mut().unwrap();
    let f = d.db.table(t).unwrap().field_by_name("Ne").unwrap().id;
    d.db.set_values(t, 0, &[(f, "1/2/2023".into())]);
    ctrl(&mut h, Key::ArrowUp);
    let (at, back) = (shown(&mut h).1, values(&h, "Bills", "Ne")[0].clone());
    enter(&mut h, 102, 0);
    let boxed = editor(&h);
    key(&mut h, Key::Tab);
    let after = values(&h, "Bills", "Ne")[0].clone();
    // Nor is it after Revert Record.
    enter(&mut h, 102, 0);
    retype(&mut h, "17/03/2022");
    h.state_mut().revert_record();
    h.run_steps(2);
    real_click(&mut h, toolbar::tx("Next record"));
    let reverted = values(&h, "Bills", "Ne")[0].clone();
    calc::functions::set_use_system_formats(false);
    assert_eq!((at.as_str(), back.as_str()), ("B1", "1/2/2023"));
    assert_eq!(boxed.as_deref(), Some("02/01/2023"));
    assert_eq!([after, reverted], ["1/2/2023"; 2]);
}

/// Table view's cells and another window: the date is in the record, and
/// open with the window left (FileMaker 26 keeps the record open there).
#[test]
fn a_table_cell_and_another_window_keep_the_date() {
    let mut h = typing_kinds(no_portal(bills(3, 0, 1)));
    h.state_mut().set_view(View::Table);
    h.run_steps(4);
    let cell = h.query_all_by_role(Role::TextInput).filter(|n| {
        let v = n.accesskit_node().value();
        crate::ui_tests::below_toolbar(n) && v.as_deref() == Some("")
    });
    let at = cell.map(|n| n.rect()).min_by(|a, b| {
        let of = |r: &egui::Rect| (r.top() as i32, r.left() as i32);
        of(a).cmp(&of(b))
    });
    press(&mut h, at.unwrap().center());
    h.run_steps(3);
    retype(&mut h, "16/02/2021");
    let typed_in = editor(&h);
    real_click(&mut h, toolbar::tx("Next record"));
    let cell = values(&h, "Bills", "Ne")[0].clone();
    // Another window.
    h.state_mut().set_view(View::Form);
    ctrl(&mut h, Key::ArrowUp);
    h.run_steps(3);
    let first = h.state().front_name();
    let mut w = h.state_mut().whole_window().unwrap();
    (w.id, w.name) = (w.id + 1, "Two".into());
    h.state_mut().engine.as_mut().unwrap().windows.push(w);
    h.run_steps(3);
    enter(&mut h, 102, 0);
    retype(&mut h, "17/03/2022");
    h.state_mut().select_window("Two");
    h.run_steps(3);
    let others = values(&h, "Bills", "Ne")[0].clone();
    h.state_mut().select_window(&first);
    h.run_steps(3);
    let back = values(&h, "Bills", "Ne")[0].clone();
    calc::functions::set_use_system_formats(false);
    assert_eq!(typed_in.as_deref(), Some("16/02/2021"));
    assert_eq!(cell, "2/16/2021");
    assert_eq!((others.as_str(), back.as_str()), ("2/16/2021", "3/17/2022"));
}

/// A find request keeps the date typed when a button of the toolbar is
/// clicked: another request, then back.
#[test]
fn a_request_keeps_the_date_typed() {
    let mut h = typing_kinds(every_kind());
    ctrl(&mut h, Key::F);
    enter(&mut h, 102, 0);
    typed(&mut h, "16/02/2021");
    real_click(&mut h, toolbar::tx("New Request"));
    let reqs = h.state().requests.clone();
    calc::functions::set_use_system_formats(false);
    let kept = |r: &(BTreeMap<u32, String>, bool)| r.0.values().any(|v| v == "16/02/2021");
    assert!(reqs.iter().any(kept), "{reqs:?}");
}

/// A second and a third window of the running file, behind the first.
fn more_windows(h: &mut Harness<'_, App>, names: &[&str]) {
    let w = h.state_mut().whole_window().unwrap();
    for (i, n) in names.iter().enumerate() {
        let mut w = w.clone();
        (w.id, w.name) = (w.id + 1 + i as u32, (*n).into());
        h.state_mut().engine.as_mut().unwrap().windows.push(w);
    }
    h.run_steps(3);
}

/// Finding 63: a background window with an open edit does not close while
/// the front one has an alert to answer: nothing typed is lost.
#[test]
fn a_background_window_waits_for_the_front_ones_alert() {
    let mut h = run(with_range(false, false));
    let first = h.state().front_name();
    more_windows(&mut h, &["Two"]);
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    h.state_mut().select_window("Two");
    h.run_steps(3);
    // A new record cannot stay open behind; this one is not valid.
    ctrl(&mut h, Key::N);
    enter(&mut h, 102, 0);
    typed(&mut h, "50");
    h.state_mut().close_named(&first);
    h.run_steps(3);
    assert!(h.state().alert.is_some());
    assert!(h.state().window_names().contains(&first), "still open");
    click(&mut h, "Revert Field");
    h.run_steps(3);
    assert!(!h.state().window_names().contains(&first), "closed now");
    assert!(!h.state().any_parked());
    assert_eq!(values(&h, "Bills", "Ville")[0], "Nice");
}

/// Finding 108: the open edit of a window that shares its name with a more
/// recent one is committed at the first attempt.
#[test]
fn windows_of_one_name_are_told_apart() {
    let mut h = run(no_portal(bills(2, 0, 1)));
    enter(&mut h, 101, 0);
    retype(&mut h, "Nice");
    more_windows(&mut h, &["Two"]);
    let own = h.state().win.id;
    h.state_mut().select_window("Two");
    h.run_steps(2);
    // The first window's name is the last one's too.
    let e = h.state_mut().engine.as_mut().unwrap();
    let mut w = e.windows[0].clone();
    (w.id, e.windows[0].name) = (99, "Same".into());
    w.name = "Same".into();
    e.windows.push(w);
    assert!(h.state().has_parked(own));
    assert!(h.state_mut().commit_windows());
    assert_eq!(values(&h, "Bills", "Ville")[0], "Nice");
}

/// Finding 109: a deletion whose relationship deletes a record open in
/// another window is refused, as that record's own deletion is.
#[test]
fn a_cascade_leaves_a_record_open_elsewhere() {
    let mut app = bills(1, 1, 2);
    let d = app.doc.as_mut().unwrap();
    let flags = d.db.relationships[0].raw.last_mut().unwrap();
    *flags |= fmp12::graph::RIGHT_DELETE;
    let mut h = run(app);
    let (lines, was) = {
        let db = &h.state().doc.as_ref().unwrap().db;
        let t = db.tables.iter().find(|t| t.name == "Lines").unwrap();
        (t.id, t.records[0].clone())
    };
    // Open in another window.
    let front = h.state().win.id;
    assert!(h.state_mut().park_new(front + 1, lines, 0));
    let bills = h.state_mut().table().unwrap();
    assert!(h.state_mut().remove_records(bills, &[0]).is_none());
    assert_eq!(values(&h, "Bills", "Nom"), ["B1"]);
    assert_eq!(values(&h, "Lines", "Item"), ["L1"]);
    assert_eq!(
        was.id,
        h.state()
            .doc
            .as_ref()
            .unwrap()
            .db
            .table(lines)
            .unwrap()
            .records[0]
            .id
    );
    assert_eq!(h.state().messages.len(), 1);
}

/// Two bills, the date on the first of a slide control's two panels.
fn on_a_slide() -> App {
    let mut app = bills(2, 0, 1);
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    let top = l.parts.iter().find(|p| p.kind == 4).unwrap().top;
    let bounds = Bounds {
        top: top + 100.0,
        left: 10.0,
        bottom: top + 190.0,
        right: 300.0,
    };
    let object = |id, kind, parent| LayoutObject {
        id,
        kind,
        parent,
        options: fmp12::layouts::anchor::LEFT | fmp12::layouts::anchor::TOP,
        bounds: match parent {
            None => bounds.clone(),
            Some(_) => Bounds {
                top: 0.0,
                left: 0.0,
                bottom: 90.0,
                right: 290.0,
            },
        },
        ..Default::default()
    };
    let slide = [
        object(200, K::SLIDE_CONTROL, None),
        object(201, K::SLIDE_PANEL, Some(200)),
        object(202, K::SLIDE_PANEL, Some(200)),
    ];
    // (Front to back: under its field.)
    l.objects.extend(slide);
    let o = l.objects.iter_mut().find(|o| o.id == 102).unwrap();
    o.parent = Some(201);
    (o.bounds.top, o.bounds.bottom) = (10.0, 32.0);
    (o.bounds.left, o.bounds.right) = (10.0, 130.0);
    app
}

/// A field left because its panel went behind, whose trigger asks: the
/// question comes once, and what was typed is kept.
#[test]
fn a_field_gone_behind_asks_once() {
    use crate::trigger_tests::{asker, on_object, trigger};
    use fmp12::triggers::event;
    let mut ends = Vec::new();
    for (ev, answer) in [
        (event::OBJECT_VALIDATE, "Yes"),
        (event::OBJECT_SAVE, "Yes"),
        (event::OBJECT_EXIT, "Yes"),
        (event::OBJECT_VALIDATE, "No"),
        (event::OBJECT_EXIT, "No"),
    ] {
        let mut app = on_a_slide();
        asker(&mut app, 90, "n");
        on_object(&mut app, 102, trigger(ev, 90));
        let mut h = run(app);
        calc::functions::set_use_system_formats(true);
        // The panel's place on the layout, as `enter` cannot tell it.
        let l = layout(&h);
        let b = l.absolute(l.objects.iter().find(|o| o.id == 102).unwrap());
        let origin: egui::Pos2 = (h.ctx)
            .data(|d| d.get_temp(egui::Id::NULL.with("bc_browse_origin")))
            .unwrap();
        press(
            &mut h,
            origin + egui::vec2(b.left as f32 + 30.0, b.top as f32 + 10.0),
        );
        h.run_steps(2);
        retype(&mut h, "16/02/2021");
        let was = editor(&h);
        real_click(&mut h, "Panel 2");
        let mut asked = 0;
        while h.state().active.is_some() && asked < 4 {
            asked += 1;
            h.get_by_label(answer).click();
            h.run_steps(5);
        }
        ctrl(&mut h, Key::ArrowDown);
        assert_eq!(shown(&mut h).1, "B2", "{ev} {answer}: the record is left");
        ends.push((
            (ev, answer),
            was,
            asked,
            values(&h, "Bills", "Ne")[0].clone(),
        ));
    }
    calc::functions::set_use_system_formats(false);
    for (ev, was, asked, date) in ends {
        assert_eq!(was.as_deref(), Some("16/02/2021"), "{ev:?}");
        assert_eq!((asked, date.as_str()), (1, "2/16/2021"), "{ev:?}");
    }
}

/// Zoomed, a press on a drop-down list's arrow is on the arrow: it opens
/// the list, then closes it, in the field entered.
#[test]
fn a_drop_down_arrow_when_zoomed() {
    use crate::trigger_tests::{on_object, script, trigger};
    for zoom in [50, 100, 200] {
        let mut app = liste(1, ff::ARROW, "Six");
        script(&mut app, 90, "x", "$$x & \"X\"", None);
        on_object(
            &mut app,
            101,
            trigger(fmp12::triggers::event::OBJECT_EXIT, 90),
        );
        app.win.zoom = zoom;
        let mut h = run(app);
        for open in [true, false, true] {
            let at = h.get_by_label(controls::t("Show List")).rect().center();
            let at = ui_tests::zoomed(&h.ctx) * at;
            h.event(egui::Event::PointerMoved(at));
            for pressed in [true, false] {
                h.event(egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: M::NONE,
                });
                h.run_steps(3);
            }
            h.run_steps(4);
            assert_eq!(is_open(&h), open, "{zoom} %");
            assert_eq!(h.state().m8.focus, Some(101), "{zoom} %");
        }
        let left = crate::trigger_tests::global(&h, "$$x");
        assert_eq!(left, "", "{zoom} %: the field was left");
    }
}

/// Undo and Redo after the field was left by a toolbar button do not bring
/// the text back in another record.
#[test]
fn undo_after_a_field_left_by_the_toolbar() {
    let mut h = typing_kinds(every_kind());
    enter(&mut h, 102, 0);
    retype(&mut h, "16/02/2021");
    real_click(&mut h, toolbar::tx("Next record"));
    for k in [Key::Z, Key::Y, Key::Z] {
        ctrl(&mut h, k);
    }
    calc::functions::set_use_system_formats(false);
    let days = values(&h, "Bills", "Ne");
    assert_eq!(days, ["2/16/2021", "", ""]);
}

/// A line typed in a portal's empty row, then the record left at once: one
/// line is made, for the bill it was typed in.
#[test]
fn a_new_line_left_by_the_toolbar_is_made_once() {
    let mut h = typing_kinds(bills(3, 1, 3));
    enter(&mut h, 111, 1);
    typed(&mut h, "New");
    real_click(&mut h, toolbar::tx("Next record"));
    h.run_steps(5);
    calc::functions::set_use_system_formats(false);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "New"]);
    assert_eq!(values(&h, "Lines", "BillId"), ["1", "1"]);
    assert_eq!(shown(&mut h).1, "B2");
}

/// What an input method or a paste put in the field is kept once when the
/// toolbar leaves it, and its triggers run once each, in their order.
#[test]
fn accents_and_a_paste_left_by_the_toolbar() {
    use crate::trigger_tests::{global, on_object, script, trigger};
    use fmp12::triggers::event;
    for (o, put, field, want) in [
        (
            100,
            egui::Event::Ime(egui::ImeEvent::Commit("é".into())),
            "Nom",
            "é",
        ),
        (
            102,
            egui::Event::Paste("16/02/2021".into()),
            "Ne",
            "2/16/2021",
        ),
    ] {
        let mut app = every_kind();
        for (id, ev, c) in [
            (90, event::OBJECT_VALIDATE, "V"),
            (91, event::OBJECT_SAVE, "S"),
            (92, event::OBJECT_EXIT, "X"),
        ] {
            script(&mut app, id, "log", &format!("$$log & \"{c}\""), None);
            on_object(&mut app, o, trigger(ev, id));
        }
        let mut h = typing_kinds(app);
        enter(&mut h, o, 0);
        h.key_press_modifiers(M::COMMAND, Key::A);
        h.run_steps(1);
        h.event(put);
        h.run_steps(2);
        real_click(&mut h, toolbar::tx("Next record"));
        h.run_steps(10);
        calc::functions::set_use_system_formats(false);
        assert_eq!(values(&h, "Bills", field)[0], want);
        assert_eq!(global(&h, "$$log"), "VSX", "{field}");
        assert_eq!(h.state_mut().current_record(), Some(1));
    }
}

mod u03;

/// SCH-04 V40, V44: the lines deleted with a bill are those of its number
/// as it was committed, not as typed; a new bill takes none.
#[test]
fn a_deletion_takes_the_lines_of_the_committed_number() {
    let set_up = || {
        let mut app = bills(2, 2, 3);
        let d = app.doc.as_mut().unwrap();
        let rel = d.db.relationships.last_mut().unwrap();
        *rel.raw.last_mut().unwrap() |= fmp12::graph::RIGHT_DELETE;
        let by = |n: &str| d.db.tables.iter().find(|t| t.name == n).unwrap();
        let (id, key) = (
            by("Bills").field_by_name("Id").unwrap().id,
            by("Lines").field_by_name("BillId").unwrap().id,
        );
        let lines = by("Lines").id;
        d.db.set_values(lines, 1, &[(key, "2".into())]);
        let o = d.layouts[app.layout].objects.iter_mut();
        let o = o.into_iter().find(|o| o.id == 100).unwrap();
        o.field.as_mut().unwrap().1 = u64::from(id);
        run(app)
    };
    let mut h = set_up();
    enter(&mut h, 100, 0);
    retype(&mut h, "2");
    h.state_mut().delete_records(&[0]);
    assert_eq!(values(&h, "Bills", "Nom"), ["B2"]);
    assert_eq!(values(&h, "Lines", "Item"), ["L2"]);
    let mut h = set_up();
    h.state_mut().new_record();
    h.run_steps(3);
    enter(&mut h, 100, 0);
    retype(&mut h, "1");
    h.state_mut().delete_records(&[2]);
    assert_eq!(values(&h, "Bills", "Nom"), ["B1", "B2"]);
    assert_eq!(values(&h, "Lines", "Item"), ["L1", "L2"]);
}
