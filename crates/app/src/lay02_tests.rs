//! LAY-02 v1.13 §2.11 and v1.15 §2.11.1 at run time, through `egui_kittest` on the Shop
//! file of `ui_tests` (Invoices layout: fields ClientId, ClientName, Size
//! as objects 100–102).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use fmp12::layouts::{LayoutObject, field_flags as ff};
use fmstore::layouts::FieldEntry;

use super::*;
use crate::ui_tests::{below_toolbar, click_input, harness_for, shop_app};

struct NoNames;
impl fmp12::calc::Resolve for NoNames {
    fn occurrences(&self) -> Vec<(u32, String)> {
        Vec::new()
    }
    fn fields(&self, _: u32) -> Vec<(u32, String)> {
        Vec::new()
    }
}

fn tokens(src: &str) -> Vec<u8> {
    fmp12::calc::compile(src, 0, &NoNames).unwrap().tokens
}

/// The Shop app with `f` applied to layout object `id`.
fn shop_with(id: u64, f: impl FnOnce(&mut LayoutObject)) -> App {
    let mut app = shop_app();
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    f(d.layouts[li]
        .objects
        .iter_mut()
        .find(|o| o.id == id)
        .unwrap());
    app
}

/// The invoice's ClientName (looked up as `Ada`) emptied.
fn no_name(mut app: App) -> App {
    let db = &mut app.doc.as_mut().unwrap().db;
    let t = db.tables.iter().find(|t| t.name == "Invoices").unwrap();
    let (t, f) = (t.id, t.field_by_name("ClientName").unwrap().id);
    db.set_values(t, 0, &[(f, String::new())]);
    app
}

fn inputs(h: &Harness<'_, App>) -> usize {
    h.get_all_by_role(egui::accesskit::Role::TextInput)
        .filter(below_toolbar)
        .count()
}

/// The field being edited has the keyboard focus.
fn in_field(h: &Harness<'_, App>) -> bool {
    let ctx = &h.ctx;
    toolbar::last_focus(ctx).is_some_and(|f| ctx.memory(|m| m.has_focus(f.id)))
}

pub(crate) fn painted(h: &Harness<'_, App>) -> Vec<String> {
    h.output()
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Text(t) => Some(t.galley.text().to_string()),
            _ => None,
        })
        .collect()
}

/// *Visualisable uniquement* in Browse mode: the field has no editor, so
/// a click does not enter it; Find mode's own choice is separate.
#[test]
fn view_only_refuses_entry() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    assert_eq!(inputs(&h), 3);
    let app = shop_with(100, |o| {
        o.field_flags = FieldEntry::ViewOnly.store(o.field_flags, false);
    });
    let mut h = harness_for(app);
    h.run_steps(3);
    assert_eq!(inputs(&h), 2, "ClientId has no editor");
    assert_eq!(h.state().objs.focus, None);
    // Find mode: still entered (Browse mode's choice only).
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    h.run_steps(3);
    assert_eq!(inputs(&h), 3);
}

/// LAY-02 v1.19 §2.11 (X47): *Défini par calcul* with `$$e = 1` in
/// Browse mode: ClientId has an editor while `$$e` is 1, none otherwise,
/// the calculation evaluated again at each attempt.
#[test]
fn x47_entry_by_calculation() {
    let app = shop_with(100, |o| {
        o.field_flags = FieldEntry::Calculated.store(o.field_flags, false);
        o.entry_calc = Some(tokens("$$e = 1"));
    });
    let mut h = harness_for(app);
    h.run_steps(3);
    assert_eq!(inputs(&h), 2, "$$e empty: ClientId refused");
    click_input(&mut h, 0);
    assert_ne!(h.state().objs.focus, Some(100));
    let set = |h: &mut Harness<'_, App>, v: i64| {
        let g = &mut h.state_mut().engine.as_mut().unwrap().session.globals;
        g.insert(("$$e".into(), 1), calc::Value::int(v));
        h.run_steps(3);
    };
    set(&mut h, 1);
    assert_eq!(inputs(&h), 3, "$$e = 1: ClientId entered");
    click_input(&mut h, 0);
    assert_eq!(h.state().objs.focus, Some(100));
    assert!(in_field(&h));
    // Once entered, the field stays entered; left, it is refused.
    set(&mut h, 0);
    assert!(in_field(&h), "still entered");
    h.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    h.run_steps(3);
    assert_eq!(inputs(&h), 2, "$$e = 0: refused again");
}

/// Circles painted (the Find-mode magnifiers' lenses among them).
fn circles(h: &Harness<'_, App>) -> usize {
    (h.output().shapes.iter())
        .filter(|c| matches!(c.shape, egui::Shape::Circle(_)))
        .count()
}

/// LAY-02 v1.21 §2.11, E02–E04: *Défini par calcul* in Find mode on
/// ClientName (101), moved over ClientId (100). `$$f` empty: ClientName
/// is not entered, the click and `zz` go to ClientId under it, and it has
/// no magnifier. `$$f` = 1: ClientName is entered and takes `zz`. Nothing
/// else goes into the request.
#[test]
fn e02_e04_find_entry_by_calculation() {
    let mut h = harness_for(shop_app());
    h.run_steps(3);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    h.run_steps(3);
    let plain = circles(&h);
    let mut app = shop_app();
    let li = app.layout;
    let objs = &mut app.doc.as_mut().unwrap().layouts[li].objects;
    let under = objs.iter().find(|o| o.id == 100).unwrap().bounds.clone();
    let o = objs.iter_mut().find(|o| o.id == 101).unwrap();
    o.bounds = under;
    o.field_flags = FieldEntry::Calculated.store(o.field_flags, true);
    o.entry_calc = Some(tokens("$$f = 1"));
    // In front of ClientId (the list is front to back).
    let i = objs.iter().position(|o| o.id == 101).unwrap();
    let front = objs.remove(i);
    objs.insert(0, front);
    let db = &app.doc.as_ref().unwrap().db;
    let t = db.tables.iter().find(|t| t.name == "Invoices").unwrap();
    let id = t.field_by_name("ClientId").unwrap().id;
    let name = t.field_by_name("ClientName").unwrap().id;
    let mut h = harness_for(app);
    h.run_steps(3);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    h.run_steps(3);
    // E04: one magnifier fewer.
    assert_eq!(circles(&h), plain - 1, "no magnifier on ClientName");
    // E02: refused; the click reaches ClientId.
    assert_eq!(inputs(&h), 2);
    click_input(&mut h, 0);
    h.run_steps(2);
    h.event(egui::Event::Text("zz".into()));
    h.run_steps(3);
    let req = |h: &Harness<'_, App>, f: u32| h.state().request.get(&f).cloned().unwrap_or_default();
    assert_eq!(req(&h, id), "zz");
    assert_eq!(req(&h, name), "");
    // E03: `$$f` = 1, entered.
    h.ctx.memory_mut(|m| {
        if let Some(id) = m.focused() {
            m.surrender_focus(id);
        }
    });
    let g = &mut h.state_mut().engine.as_mut().unwrap().session.globals;
    g.insert(("$$f".into(), 1), calc::Value::int(1));
    h.run_steps(3);
    assert_eq!(inputs(&h), 3);
    click_input(&mut h, 0);
    h.run_steps(2);
    h.event(egui::Event::Text("zz".into()));
    h.run_steps(3);
    assert_eq!(req(&h, name), "zz");
    assert_eq!(req(&h, id), "zz");
    // Only the typed criteria are in the request.
    assert_eq!(
        h.state().request.values().filter(|v| !v.is_empty()).count(),
        2
    );
}

/// *Passer à l'objet suivant avec* › *Retour*: Return moves to the next
/// field of the tab order. With *Tabulation* and *Retour* off, Tab and
/// Return keep the focus (v1.15: they type, X44–X45).
#[test]
fn return_goes_to_next_object() {
    let mut h = harness_for(shop_with(101, |o| o.field_flags |= ff::FO_NEXT_RETURN));
    h.run_steps(3);
    click_input(&mut h, 1);
    assert_eq!(h.state().objs.focus, Some(101));
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(h.state().objs.focus, Some(102));
    assert!(in_field(&h), "Size entered");

    let mut h = harness_for(shop_with(100, |o| {
        o.field_flags &= !(ff::FO_NEXT_RETURN | ff::FO_NEXT_TAB);
    }));
    h.run_steps(3);
    click_input(&mut h, 0);
    h.key_press(egui::Key::Tab);
    h.run_steps(4);
    assert_eq!(h.state().objs.focus, Some(100), "Tab off: stays");
    assert!(in_field(&h));
    h.key_press(egui::Key::Enter);
    h.run_steps(4);
    assert_eq!(h.state().objs.focus, Some(100), "Return off: not moved");
    assert!(in_field(&h), "v1.15 X45: still in the field");
}

/// The invoice's Size as stored.
fn size(h: &Harness<'_, App>) -> String {
    let db = &h.state().doc.as_ref().unwrap().db;
    let t = db.tables.iter().find(|t| t.name == "Invoices").unwrap();
    let f = t.field_by_name("Size").unwrap().id;
    db.value(t.id, 0, f).to_text()
}

/// Size (object 102) entered in Browse mode, emptied, then `a`, `key`,
/// `b` typed, one frame each.
fn typed_in_size(app: App, key: egui::Key) -> Harness<'static, App> {
    let mut h = harness_for(app);
    h.run_steps(3);
    click_input(&mut h, 2);
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    h.event(egui::Event::Text("a".into()));
    h.run_steps(1);
    h.key_press(key);
    h.run_steps(1);
    h.event(egui::Event::Text("b".into()));
    h.run_steps(3);
    h
}

/// v1.15 X44: 8.1 = 131072 (a placeholder, no *Tabulation*): Tab types a
/// tab character, the field keeps the focus.
#[test]
fn x44_tab_off_types_a_tab() {
    let app = shop_with(102, |o| {
        o.set_placeholder(Some(tokens("\"ph\"")));
        o.field_flags = ff::FO_HAS_PLACEHOLDER;
    });
    let h = typed_in_size(app, egui::Key::Tab);
    assert_eq!(h.state().objs.focus, Some(102));
    assert_eq!(size(&h), "a\tb");
}

/// v1.15 X45: the defaults (*Retour* off): Return types a new line (CR).
#[test]
fn x45_return_off_types_a_new_line() {
    let h = typed_in_size(shop_app(), egui::Key::Enter);
    assert_eq!(h.state().objs.focus, Some(102));
    assert_eq!(size(&h), "a\rb");
}

/// Left edge of the painted text `s`.
fn painted_x(h: &Harness<'_, App>, s: &str) -> Option<f32> {
    h.output().shapes.iter().find_map(|c| match &c.shape {
        egui::Shape::Text(t) if t.galley.text() == s => Some(t.pos.x),
        _ => None,
    })
}

/// v1.15 X46: the placeholder in Find mode, not entered: after the
/// magnifier; entered: still drawn, where the magnifier was.
#[test]
fn x46_placeholder_in_find_mode() {
    let app = no_name(shop_with(101, |o| {
        o.set_placeholder(Some(tokens("\"ph\"")));
    }));
    let mut h = harness_for(app);
    h.run_steps(3);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    h.run_steps(3);
    let away = painted_x(&h, "ph").expect("not entered: drawn");
    click_input(&mut h, 1);
    h.run_steps(3);
    assert!(in_field(&h));
    let entered = painted_x(&h, "ph").expect("entered: still drawn");
    assert!(
        away > entered + 20.0,
        "after the magnifier: {away} {entered}"
    );
}

/// LAY-02 v1.21 §2.11.1, E06–E07: the placeholder is an on-screen hint:
/// drawn in the empty field in Browse mode, not in Preview mode.
#[test]
fn e06_e07_placeholder_not_in_preview() {
    let app = no_name(shop_with(101, |o| {
        o.set_placeholder(Some(tokens("\"PHX\"")));
    }));
    let mut h = harness_for(app);
    h.run_steps(3);
    assert!(painted(&h).iter().any(|t| t == "PHX"), "E06 Browse");
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    let p = painted(&h);
    assert!(!p.iter().any(|t| t.contains("PHX")), "E07 Preview {p:?}");
}

/// The placeholder text is drawn in an empty field in Browse mode, and in
/// Find mode unless *Afficher l'espace réservé en mode recherche* is off
/// (v1.15: bit `0x10000` set).
#[test]
fn placeholder_shown() {
    let app = no_name(shop_with(101, |o| {
        o.set_placeholder(Some(tokens("\"Who?\"")));
    }));
    let mut h = harness_for(app);
    h.run_steps(3);
    let p = painted(&h);
    assert!(p.iter().any(|t| t == "Who?"), "Browse {p:?}");
    // Set with the placeholder: shown in Find mode (0x20000 only).
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    h.run_steps(3);
    assert!(painted(&h).iter().any(|t| t == "Who?"), "Find");
    // Cleared: not in Find mode.
    let app = no_name(shop_with(101, |o| o.placeholder = Some(tokens("\"Who?\""))));
    let li = app.layout;
    let mut h = harness_for(app);
    h.state_mut().doc.as_mut().unwrap().layouts[li].objects[..]
        .iter_mut()
        .filter(|o| o.id == 101)
        .for_each(|o| o.field_flags |= ff::FO_PLACEHOLDER_NO_FIND);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
    h.run_steps(3);
    assert!(!painted(&h).iter().any(|t| t == "Who?"), "Find, 0x10000");
}

/// *Masquer objet quand* with *Appliquer en mode Recherche*: hidden in
/// Find mode when its calculation is true; without the option, shown.
#[test]
fn hidden_in_find_mode() {
    for (apply, want) in [(true, 2), (false, 3)] {
        let app = shop_with(100, |o| {
            o.hide = Some(tokens("1"));
            if apply {
                o.options |= fmp12::layouts::HIDE_IN_FIND;
            }
        });
        let mut h = harness_for(app);
        h.run_steps(3);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::F);
        h.run_steps(3);
        assert_eq!(inputs(&h), want, "apply {apply}");
    }
}

/// *Inclure la rubrique dans la recherche rapide* off: Quick Find skips
/// the field (bit `0x8000`).
#[test]
fn quick_find_skips_the_field() {
    for (excluded, messages) in [(false, 0), (true, 1)] {
        let app = shop_with(102, |o| {
            if excluded {
                o.field_flags |= ff::NO_QUICK_FIND;
            }
        });
        let mut h = harness_for(app);
        h.run_steps(3);
        h.state_mut().quick_find("M");
        h.run_steps(2);
        assert_eq!(h.state().messages.len(), messages, "excluded {excluded}");
    }
}

/// *Sélectionnable uniquement*: the field is entered, typing changes
/// nothing.
#[test]
fn selectable_only_keeps_the_value() {
    let app = shop_with(102, |o| {
        o.field_flags = FieldEntry::Selectable.store(o.field_flags, false);
    });
    let mut h = harness_for(app);
    h.run_steps(3);
    click_input(&mut h, 2);
    assert_eq!(h.state().objs.focus, Some(102));
    h.event(egui::Event::Text("X".into()));
    h.run_steps(3);
    let db = &h.state().doc.as_ref().unwrap().db;
    let t = db.tables.iter().find(|t| t.name == "Invoices").unwrap();
    let f = t.field_by_name("Size").unwrap().id;
    assert_eq!(db.value(t.id, 0, f).to_text(), "M");
}

/// LAY-02 v1.17 §2.11.2: Size (object 102) shown with control style
/// `display` and the value list Sizes (S, M, L), *En mode Utilisation*
/// set to `entry`.
fn list_app(display: u64, entry: FieldEntry) -> App {
    let mut app = shop_app();
    let li = app.layout;
    let d = app.doc.as_mut().unwrap();
    let vl =
        d.db.value_lists
            .iter()
            .find(|v| v.name == "Sizes")
            .unwrap()
            .id;
    let o = d.layouts[li]
        .objects
        .iter_mut()
        .find(|o| o.id == 102)
        .unwrap();
    o.display = display;
    o.value_list = Some(vl);
    o.field_flags = entry.store(o.field_flags, false);
    app
}

fn click_at(h: &mut Harness<'_, App>, at: egui::Pos2) {
    h.hover_at(at);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.run_steps(1);
    }
    h.run_steps(2);
}

/// Where the editable control is: its item `S` (sets) or its box (lists).
fn control_at(display: u64) -> egui::Pos2 {
    let mut h = harness_for(list_app(display, FieldEntry::Editable));
    h.run_steps(3);
    if display >= 3 {
        h.get_by_label("S").rect().center()
    } else {
        h.get_all_by_role(egui::accesskit::Role::ComboBox)
            .filter(below_toolbar)
            .map(|n| n.rect().center())
            .next()
            .unwrap()
    }
}

/// v1.17 §2.11.2: on a checkbox or radio button set, a click on `S` sets
/// it when editable (the positive control), nothing with *Sélectionnable
/// uniquement* or *Visualisable uniquement*.
#[test]
fn value_sets_change_only_when_editable() {
    for display in [3, 4] {
        let at = control_at(display);
        // A checkbox adds S to the M already checked; a radio button
        // replaces it.
        let checked = if display == 3 { "S\rM" } else { "S" };
        for (entry, want) in [
            (FieldEntry::Editable, checked),
            (FieldEntry::Selectable, "M"),
            (FieldEntry::ViewOnly, "M"),
        ] {
            let mut h = harness_for(list_app(display, entry));
            h.run_steps(3);
            click_at(&mut h, at);
            assert_eq!(size(&h), want, "style {display}, {entry:?}");
        }
    }
}

/// v1.17 §2.11.2: a drop-down list with *Sélectionnable uniquement* is
/// entered by the click and opens its list, but choosing sets nothing;
/// editable, the choice is set; view only, the click does not enter.
#[test]
fn drop_down_list_selectable_only() {
    let at = control_at(1);
    for (entry, want, entered) in [
        (FieldEntry::Editable, "S", false),
        (FieldEntry::Selectable, "M", true),
    ] {
        let mut h = harness_for(list_app(1, entry));
        h.run_steps(3);
        click_at(&mut h, at);
        if entered {
            assert_eq!(h.state().objs.focus, Some(102), "{entry:?}");
        }
        let s = h
            .get_all_by_label("S")
            .map(|n| n.rect().center())
            .next_back();
        let s = s.expect("the list opened");
        click_at(&mut h, s);
        assert_eq!(size(&h), want, "{entry:?}");
    }
    let mut h = harness_for(list_app(1, FieldEntry::ViewOnly));
    h.run_steps(3);
    click_at(&mut h, at);
    assert_eq!(h.state().objs.focus, None);
    assert_eq!(h.query_all_by_label("S").count(), 0, "no list");
    assert_eq!(size(&h), "M");
}

/// v1.17 §2.11.2: a pop-up menu with *Sélectionnable uniquement* is
/// entered by a click, no menu opens; view only, not entered.
#[test]
fn pop_up_menu_selectable_only() {
    let at = control_at(2);
    let mut h = harness_for(list_app(2, FieldEntry::Selectable));
    h.run_steps(3);
    click_at(&mut h, at);
    assert_eq!(h.state().objs.focus, Some(102));
    assert_eq!(h.query_all_by_label("S").count(), 0, "no menu");
    let mut h = harness_for(list_app(2, FieldEntry::ViewOnly));
    h.run_steps(3);
    click_at(&mut h, at);
    assert_eq!(h.state().objs.focus, None);
    assert_eq!(h.query_all_by_label("S").count(), 0, "no menu");
    assert_eq!(size(&h), "M");
}
