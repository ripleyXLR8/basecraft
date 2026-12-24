//! Journeys through the features added in December 2026 (QA 2026-12-15,
//! docs/USABILITY.md): each walks one feature as a user would, through
//! menus, dialogs, clicks and typing only, then closes the file and
//! reopens it from the Launch Center where the feature is stored. Engine
//! state is read only to check results. Helpers: [`J`].

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use fmp12::layouts::kind as K;

use super::*;
use crate::journey_tests::{J, press};

/// A new file `name` in its own folder.
fn start(name: &str) -> (J, std::path::PathBuf) {
    let mut j = J::new();
    let dir = J::dir(name);
    j.tmp.push(dir.clone());
    let path = dir.join(format!("{name}.fmp12"));
    j.blank(&path);
    (j, path)
}

fn objects(j: &J) -> Vec<fmp12::layouts::LayoutObject> {
    match j.app().designer.as_ref() {
        Some(ds) => ds.layout.objects.clone(),
        None => {
            let a = j.app();
            a.doc.as_ref().unwrap().layouts[a.layout].objects.clone()
        }
    }
}

/// Window › New Window (Browse and Layout mode), Hide Window, Show Window.
#[test]
fn journey_windows() {
    let (mut j, _) = start("Win");
    assert!(j.menu(&["Window", "New Window"]), "Window › New Window");
    assert_eq!(j.app().front_name(), "Win - 2");
    assert!(j.menu(&["View", "Layout Mode"]), "View › Layout Mode");
    assert!(
        j.menu(&["Window", "New Window"]),
        "Window › New Window in Layout mode"
    );
    assert_eq!(j.app().front_name(), "Win - 3");
    assert!(
        j.app().designer.is_some(),
        "the new window is in Layout mode"
    );
    // The front window's own menu bar (each window has one).
    assert!(
        j.menu_in("Win - 3", &["Window", "Hide Window"]),
        "Window › Hide Window"
    );
    assert_eq!(j.app().hidden_windows(), ["Win - 3"]);
    assert!(
        j.menu(&["Window", "Show Window", "1 Win - 3"]),
        "Window › Show Window › the hidden window"
    );
    assert_eq!(j.app().front_name(), "Win - 3");
    assert!(j.app().hidden_windows().is_empty());
    assert!(j.app().designer.is_some(), "shown again in Layout mode");
    j.finish();
}

/// File › Manage › Themes…: duplicate, set as default, delete an unused
/// copy; kept after reopening.
#[test]
fn journey_manage_themes() {
    let (mut j, path) = start("Thm");
    let rows = |j: &J| {
        let a = j.app();
        a.theme_rows(a.doc.as_ref().unwrap().file.bytes())
    };
    let before = rows(&j);
    let used = before
        .iter()
        .find(|r| r.layouts > 0)
        .expect("the layout's theme")
        .name
        .clone();
    assert!(
        j.menu(&["File", "Manage", "Themes…"]),
        "File › Manage › Themes…"
    );
    assert!(j.app().manage_themes.is_some(), "no Manage Themes dialog");
    assert!(j.click(&used), "the layout's theme not listed");
    assert!(j.click("Duplicate"), "Duplicate");
    assert!(j.click("Set as Default"), "Set as Default on the copy");
    // A second copy, deleted (no layout uses it).
    assert!(j.click(&used), "the layout's theme");
    assert!(j.click("Duplicate"), "Duplicate again");
    assert!(j.click("Delete"), "Delete the unused copy");
    assert!(j.click("OK"), "Manage Themes OK");
    assert!(j.app().manage_themes.is_none(), "Manage Themes still open");
    let after = rows(&j);
    assert_eq!(
        after.len(),
        before.len() + 1,
        "one copy kept: {:?}",
        names(&after)
    );
    j.reopen(&path);
    let again = rows(&j);
    assert_eq!(names(&again), names(&after), "themes after reopening");
    let def = again.iter().find(|r| r.default).map(|r| r.name.clone());
    assert!(
        def.as_deref()
            .is_some_and(|n| n != used && n.contains(used.trim_matches(['[', ']']))),
        "the copy is the default after reopening: {def:?}"
    );
    j.finish();
}

fn names(rows: &[crate::manage_themes::Row]) -> Vec<String> {
    let mut v: Vec<String> = rows.iter().map(|r| r.name.clone()).collect();
    v.sort();
    v
}

/// Layout mode: Insert › Graphic Object › Rounded Rectangle and Oval,
/// the corner radius in the Inspector, group / add to group / remove
/// from group, saved and reopened.
#[test]
fn journey_graphic_objects_and_groups() {
    let (mut j, path) = start("Gfx");
    assert!(j.menu(&["View", "Layout Mode"]));
    let n0 = objects(&j).len();
    assert!(
        j.menu(&["Insert", "Graphic Object", "Rounded Rectangle"]),
        "Insert › Graphic Object › Rounded Rectangle"
    );
    let rr = objects(&j).into_iter().find(|o| o.kind == 6);
    assert!(rr.is_some(), "no rounded rectangle made");
    let rr = rr.unwrap().id;
    // Inserted objects come at the same place: each moved aside.
    j.move_object(rr, 300.0);
    assert!(j.click(tr("Appearance")), "Inspector › Appearance");
    assert!(j.type_into("Corner radius", "12"), "Corner radius box");
    j.h.key_press(egui::Key::Enter);
    j.run(3);
    assert!(
        j.menu(&["Insert", "Graphic Object", "Oval"]),
        "Insert › Graphic Object › Oval"
    );
    let oval = j.app().designer.as_ref().unwrap().selection()[0];
    j.move_object(oval, 150.0);
    assert!(
        j.menu(&["Insert", "Graphic Object", "Rectangle"]),
        "Insert › Graphic Object › Rectangle"
    );
    assert_eq!(objects(&j).len(), n0 + 3, "three objects made");
    // Select the rounded rectangle and the oval: group them.
    let ids: Vec<u64> = objects(&j)
        .iter()
        .filter(|o| o.kind == 6 || o.kind == 7)
        .map(|o| o.id)
        .collect();
    j.click_object(ids[0], false);
    j.click_object(ids[1], true);
    assert!(j.menu(&["Arrange", "Group"]), "Arrange › Group");
    let group = objects(&j).into_iter().find(|o| o.kind == 8);
    assert!(group.is_some(), "no group made");
    // The rectangle added to the group.
    let rect = objects(&j).into_iter().find(|o| o.kind == 5).unwrap().id;
    j.click_object(rect, false);
    j.click_object(ids[0], true);
    if !j.menu(&["Arrange", "Add to Group"]) {
        j.missing("groups", "Arrange › Add to Group greyed");
    }
    let members = |j: &J| {
        let os = objects(j);
        let g = os.iter().find(|o| o.kind == 8).map(|o| o.id);
        os.iter().filter(|o| o.parent == g && g.is_some()).count()
    };
    assert_eq!(members(&j), 3, "the group's members after Add to Group");
    // A second click on a grouped object selects the member: removed.
    j.click_object(rect, false);
    j.click_object(rect, false);
    if !j.menu(&["Arrange", "Remove from Group"]) {
        j.missing("groups", "Arrange › Remove from Group greyed");
    }
    assert_eq!(members(&j), 2, "the group's members after Remove");
    assert!(j.menu(&["Layouts", "Save Layout"]), "Layouts › Save Layout");
    j.reopen(&path);
    let os = objects(&j);
    let r = os.iter().find(|o| o.id == rr || o.kind == 6);
    assert!(r.is_some(), "rounded rectangle after reopening");
    let look = {
        let a = j.app();
        let d = a.doc.as_ref().unwrap();
        let l = &d.layouts[a.layout];
        let th = d.db.themes.iter().find(|t| t.number == l.theme);
        crate::look::resolve(th, &fmp12::theme::ObjectStyle::parse(&r.unwrap().style_raw))
    };
    assert!(
        look.radii.iter().all(|&x| (x - 12.0).abs() < 0.5),
        "corner radius after reopening: {:?}",
        look.radii
    );
    assert!(os.iter().any(|o| o.kind == 7), "oval after reopening");
    let g = os.iter().find(|o| o.kind == 8).map(|o| o.id);
    assert!(g.is_some(), "group after reopening");
    assert_eq!(
        os.iter().filter(|o| o.parent == g).count(),
        2,
        "group members after reopening"
    );
    j.finish();
}

impl J {
    /// A click on layout object `id` (its centre), Shift held to add.
    fn click_object(&mut self, id: u64, shift: bool) {
        let ds = self.app().designer.as_ref().unwrap();
        let o = ds.layout.objects.iter().find(|o| o.id == id).unwrap();
        let b = ds.layout.absolute(o);
        let at = self
            .canvas(
                (b.left as f32 + b.right as f32) / 2.0,
                (b.top as f32 + b.bottom as f32) / 2.0,
            )
            .unwrap();
        let m = if shift {
            egui::Modifiers::SHIFT
        } else {
            egui::Modifiers::NONE
        };
        self.h.event(egui::Event::ModifiersChanged(m));
        self.h.event(egui::Event::PointerMoved(at));
        self.run(1);
        for pressed in [true, false] {
            self.h.event(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: m,
            });
        }
        self.run(2);
        self.h
            .event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
        self.run(2);
    }

    /// Every label shown (for a failing step's message).
    #[allow(dead_code)]
    fn labels(&self) -> Vec<String> {
        self.h
            .root()
            .query_all(egui_kittest::kittest::by())
            .filter_map(|n| {
                let a = n.accesskit_node();
                a.label().or_else(|| a.value())
            })
            .collect()
    }
}

#[allow(dead_code)]
fn unused(_: Role) {
    let _ = press;
}

/// Layout mode: Insert › Current Date, Other Symbol…, Layout
/// Calculation…; the palette's shape and text tool menus; guides dragged
/// from the rulers; View › Page Breaks; Edit › Spelling › Check Layout…;
/// Copy / Paste Object Style and the Format Painter. Saved, reopened.
#[test]
fn journey_layout_inserts_guides_styles() {
    let (mut j, path) = start("Lay");
    assert!(j.menu(&["View", "Layout Mode"]));
    let texts = |j: &J| {
        objects(j)
            .into_iter()
            .filter(|o| o.kind == K::TEXT)
            .filter_map(|o| o.text)
            .collect::<Vec<String>>()
    };
    let t0 = texts(&j).len();
    // Insert › Current Date (no text being edited: a new text object).
    assert!(j.menu(&["Insert", "Current Date"]), "Insert › Current Date");
    j.h.key_press(egui::Key::Escape);
    j.run(2);
    assert_eq!(texts(&j).len(), t0 + 1, "Current Date made no text object");
    // Insert › Other Symbol…: the first symbol, OK.
    assert!(
        j.menu(&["Insert", "Other Symbol…"]),
        "Insert › Other Symbol…"
    );
    assert!(j.click("OK"), "Other Symbol's OK");
    j.h.key_press(egui::Key::Escape);
    j.run(2);
    assert_eq!(texts(&j).len(), t0 + 2, "Other Symbol made no text object");
    assert!(
        texts(&j).iter().any(|t| t.contains("{{")),
        "no symbol inserted: {:?}",
        texts(&j)
    );
    // Insert › Layout Calculation…: 6 * 7.
    assert!(
        j.menu(&["Insert", "Layout Calculation…"]),
        "Insert › Layout Calculation…"
    );
    let at = j.lowest_input().expect("no formula box in « Calculation »");
    j.type_at(at, "6 * 7");
    assert!(j.click("OK"), "Calculation's OK");
    j.h.key_press(egui::Key::Escape);
    j.run(2);
    assert!(
        texts(&j).iter().any(|t| t.contains("6 * 7")),
        "no layout calculation: {:?}",
        texts(&j)
    );
    // The palette: the shape tool's menu › Oval, then a drag on the canvas.
    assert!(j.click("Shape tool ▾"), "the shape tool's menu");
    assert!(j.click("Oval"), "Oval in the shape tool's menu");
    let n = objects(&j).len();
    j.drag_canvas((500.0, 60.0), (560.0, 100.0));
    assert!(
        objects(&j).iter().any(|o| o.kind == 7),
        "no oval drawn with the shape tool ({n} objects before)"
    );
    // The text tool's menu › Layout Calculation opens « Calculation ».
    assert!(j.click("Text tool ▾"), "the text tool's menu");
    assert!(
        j.click("Layout Calculation"),
        "Layout Calculation in the text tool's menu"
    );
    assert!(
        j.labels()
            .iter()
            .any(|l| l.contains("evaluated in the context")),
        "the text tool's Layout Calculation opened nothing"
    );
    assert!(j.click("Cancel"), "Calculation's Cancel");
    // A horizontal guide dragged from the top ruler to y = 150.
    assert!(j.menu(&["View", "Rulers"]), "View › Rulers");
    let o = j.app().designer.as_ref().unwrap().canvas_origin;
    j.drag_screen(o + egui::vec2(300.0, -9.0), o + egui::vec2(300.0, 150.0));
    let guides = j.app().designer.as_ref().unwrap().layout.guides.clone();
    assert_eq!(guides.len(), 1, "no guide dragged from the ruler");
    // View › Page Breaks.
    assert!(j.menu(&["View", "Page Breaks"]), "View › Page Breaks");
    assert!(j.app().designer.as_ref().unwrap().show_page_breaks);
    // Edit › Spelling › Check Layout…: the dialog, then Done / Cancel.
    assert!(
        j.menu(&["Edit", "Spelling", "Check Layout…"]),
        "Edit › Spelling › Check Layout…"
    );
    assert!(j.app().spell.check.is_some(), "Check Layout opened nothing");
    if !j.click("Done") && !j.click("Cancel") {
        j.missing("spelling", "Check Layout's dialog cannot be closed");
    }
    assert!(j.app().spell.check.is_none(), "Check Layout still open");
    // Styles: a rounded rectangle with radius 9 → copied onto a rectangle.
    assert!(j.menu(&["Insert", "Graphic Object", "Rounded Rectangle"]));
    let rr = j.app().designer.as_ref().unwrap().selection()[0];
    assert!(j.click(tr("Appearance")), "Inspector › Appearance");
    assert!(j.type_into("Corner radius", "9"), "Corner radius box");
    j.h.key_press(egui::Key::Enter);
    j.run(3);
    assert!(j.menu(&["Insert", "Graphic Object", "Rectangle"]));
    let r1 = j.app().designer.as_ref().unwrap().selection()[0];
    j.move_object(r1, 150.0);
    assert!(j.menu(&["Insert", "Graphic Object", "Rectangle"]));
    let r2 = j.app().designer.as_ref().unwrap().selection()[0];
    j.move_object(r2, 300.0);
    j.click_object(rr, false);
    assert!(
        j.menu(&["Edit", "Copy Object Style"]),
        "Edit › Copy Object Style"
    );
    j.click_object(r1, false);
    assert!(
        j.menu(&["Edit", "Paste Object Style"]),
        "Edit › Paste Object Style"
    );
    j.click_object(rr, false);
    assert!(
        j.menu(&["Format", "Format Painter"]),
        "Format › Format Painter"
    );
    j.click_object(r2, false);
    assert!(j.menu(&["Layouts", "Save Layout"]), "Layouts › Save Layout");
    let radii = |j: &J, id: u64| {
        let os = objects(j);
        let o = os.iter().find(|o| o.id == id).unwrap();
        let a = j.app();
        let d = a.doc.as_ref().unwrap();
        let th =
            d.db.themes
                .iter()
                .find(|t| t.number == d.layouts[a.layout].theme);
        crate::look::resolve(th, &fmp12::theme::ObjectStyle::parse(&o.style_raw)).radii
    };
    assert_eq!(radii(&j, r1), [9.0; 4], "Paste Object Style");
    assert_eq!(radii(&j, r2), [9.0; 4], "Format Painter");
    let before = texts(&j);
    j.reopen(&path);
    assert!(j.menu(&["View", "Layout Mode"]));
    let mut after = texts(&j);
    let mut b = before.clone();
    after.sort();
    b.sort();
    assert_eq!(after, b, "text objects after reopening");
    assert_eq!(
        j.app().designer.as_ref().unwrap().layout.guides.len(),
        1,
        "guide after reopening"
    );
    assert_eq!(radii(&j, r1), [9.0; 4], "pasted style after reopening");
    assert_eq!(radii(&j, r2), [9.0; 4], "painted style after reopening");
    j.finish();
}

impl J {
    /// Object `id` dragged `dx` points sideways.
    fn move_object(&mut self, id: u64, dx: f32) {
        self.move_object_by(id, dx, 0.0);
    }

    /// Object `id` dragged by (`dx`, `dy`) points.
    fn move_object_by(&mut self, id: u64, dx: f32, dy: f32) {
        let ds = self.app().designer.as_ref().unwrap();
        let o = ds.layout.objects.iter().find(|o| o.id == id).unwrap();
        let b = ds.layout.absolute(o);
        let (x, y) = (
            (b.left as f32 + b.right as f32) / 2.0,
            (b.top as f32 + b.bottom as f32) / 2.0,
        );
        self.drag_canvas((x, y), (x + dx, y + dy));
    }

    /// Like [`J::menu`], the top menu of window `title`'s menu bar.
    fn menu_in(&mut self, title: &str, path: &[&str]) -> bool {
        let w = self
            .h
            .query_all_by_role(Role::Window)
            .find(|w| {
                w.accesskit_node()
                    .label()
                    .is_some_and(|l| l.contains(title))
            })
            .map(|w| w.rect());
        let Some(w) = w else { return false };
        let top = self
            .h
            .query_all_by_label(path[0])
            .find(|n| w.contains(n.rect().center()))
            .map(|n| n.rect().center());
        let Some(at) = top else { return false };
        press(&mut self.h, at);
        self.run(3);
        self.menu(&path[1..])
    }

    /// A drag with the mouse between two screen points.
    fn drag_screen(&mut self, from: egui::Pos2, to: egui::Pos2) {
        self.h.event(egui::Event::PointerMoved(from));
        self.h.event(egui::Event::PointerButton {
            pos: from,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        self.run(1);
        for i in 1..=6 {
            let p = from + (to - from) * (i as f32 / 6.0);
            self.h.event(egui::Event::PointerMoved(p));
            self.run(1);
        }
        self.h.event(egui::Event::PointerButton {
            pos: to,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        self.run(3);
    }

    /// A drag between two layout points.
    fn drag_canvas(&mut self, a: (f32, f32), b: (f32, f32)) {
        let (a, b) = (
            self.canvas(a.0, a.1).unwrap(),
            self.canvas(b.0, b.1).unwrap(),
        );
        self.drag_screen(a, b);
    }
}

impl J {
    /// File › Manage › Database…: text field `name` in the file's table,
    /// then OK; placed on the layout with the Field tool when Manage
    /// Database did not add it.
    fn add_text_field(&mut self, name: &str) {
        assert!(j_menu(self, &["File", "Manage", "Database…"]));
        assert!(self.click("Fields"), "no Fields tab");
        assert!(self.type_into("Name:", name), "no field Name box");
        assert!(self.click("Create"), "no Create button for fields");
        assert!(self.click("OK"), "Manage Database OK");
        self.run(3);
        let on_layout = |j: &J| {
            let f = j.db().tables[0].field_by_name(name).map(|f| f.id);
            objects(j)
                .iter()
                .any(|o| o.kind == K::FIELD && o.field.is_some_and(|x| Some(x.1 as u32) == f))
        };
        if !on_layout(self) {
            assert!(self.menu(&["View", "Layout Mode"]));
            assert!(self.click(tr("Field/Control tool")), "no Field tool");
            self.draw_at(300.0, 40.0);
            assert!(self.click(name), "{name} not in Specify Field");
            assert!(self.click("OK"), "Specify Field OK");
            assert!(self.menu(&["View", "Browse Mode"]));
            self.click("Save");
            assert!(on_layout(self), "{name} not placed");
        }
    }

    /// Records › New Record, `text` typed in the field box at `at`.
    fn new_record_with(&mut self, field: &str, text: &str) {
        assert!(
            self.menu(&["Records", "New Record"]),
            "Records › New Record"
        );
        let at = self.field_box(field).expect("the field's box in Browse");
        self.type_at(at, text);
        self.h.key_press(egui::Key::Tab);
        self.run(2);
    }

    /// The centre of field `name`'s box on the current layout.
    fn field_box(&self, name: &str) -> Option<egui::Pos2> {
        let f = self.db().tables[0].field_by_name(name)?.id;
        let a = self.app();
        let l = &a.doc.as_ref()?.layouts[a.layout];
        let o = l
            .objects
            .iter()
            .find(|o| o.kind == K::FIELD && o.field.is_some_and(|x| x.1 as u32 == f))?;
        let b = l.absolute(o);
        let c = egui::pos2(
            (b.left as f32 + b.right as f32) / 2.0,
            (b.top as f32 + b.bottom as f32) / 2.0,
        );
        // The text box nearest to where the object is drawn.
        self.inputs()
            .into_iter()
            .filter(|r| r.top() > 100.0)
            .min_by(|x, y| {
                let d = |r: &egui::Rect| (r.width() - (b.right - b.left) as f32).abs();
                let _ = c;
                d(x).total_cmp(&d(y)).then(x.top().total_cmp(&y.top()))
            })
            .map(|r| r.center())
    }
}

fn j_menu(j: &mut J, path: &[&str]) -> bool {
    j.menu(path)
}

/// Layouts › Go to Layout › Go to… in Layout mode (« Numéro »), and in
/// Find mode Requests › Go to Request › Go to… and Revert Request….
#[test]
fn journey_go_to_numbers_and_requests() {
    let (mut j, _) = start("Num");
    j.add_text_field("Nom");
    j.new_record_with("Nom", "Anne");
    j.new_record_with("Nom", "Bob");
    assert_eq!(j.values("Num", "Nom"), ["Anne", "Bob"]);
    // A second layout: File › Manage › Layouts… › Duplicate.
    assert!(j.menu(&["File", "Manage", "Layouts…"]));
    assert!(j.click("Num"), "the layout in Manage Layouts");
    assert!(j.click(manage_layouts::t("Duplicate")), "Duplicate");
    j.close_window("Manage Layouts");
    assert_eq!(j.app().doc.as_ref().unwrap().layouts.len(), 2);
    j.app_mut_layout(0);
    assert!(j.menu(&["View", "Layout Mode"]));
    assert!(
        j.menu(&["Layouts", "Go to Layout", "Go to…"]),
        "Layouts › Go to Layout › Go to…"
    );
    assert!(j.type_into("Go to layout", "2"), "the « Number » box");
    assert!(j.click("OK"), "Number's OK");
    assert_eq!(j.app().layout, 1, "Go to layout 2");
    assert!(j.app().designer.is_some(), "still in Layout mode");
    // Out of range: FileMaker's alert, then Cancel.
    assert!(j.menu(&["Layouts", "Go to Layout", "Go to…"]));
    assert!(j.type_into("Go to layout", "9"));
    assert!(j.click("OK"));
    let msg = crate::browse::range_message(2);
    assert!(j.labels().contains(&msg), "no range alert for 9");
    assert!(j.click("OK"), "the range alert's OK");
    assert!(j.click("Cancel"), "Number's Cancel");
    assert!(
        j.text_rect("Go to layout").is_none(),
        "« Number » still open"
    );
    assert_eq!(j.app().layout, 1);
    // Find mode: two requests.
    assert!(j.menu(&["View", "Find Mode"]), "View › Find Mode");
    j.click("Save");
    let at = j.field_box("Nom").expect("Nom's request box");
    j.type_at(at, "Anne");
    assert!(
        j.menu(&["Requests", "Add New Request"]),
        "Requests › Add New Request"
    );
    let at = j.field_box("Nom").unwrap();
    j.type_at(at, "Bob");
    assert!(
        j.menu(&["Requests", "Go to Request", "Go to…"]),
        "Requests › Go to Request › Go to…"
    );
    assert!(j.type_into("Go to request", "1"), "the « Number » box");
    assert!(j.click("OK"));
    assert_eq!(j.app().req, 0, "Go to request 1");
    let shown = |j: &J| j.app().request.values().cloned().collect::<Vec<String>>();
    assert_eq!(shown(&j), ["Anne"], "request 1's criteria");
    // Changed, then Revert Request… › Revert.
    let at = j.field_box("Nom").unwrap();
    j.type_at(at, "Zoé");
    assert!(
        j.menu(&["Requests", "Revert Request…"]),
        "Requests › Revert Request… greyed after a change"
    );
    assert!(j.click("Revert"), "the alert's Revert");
    assert_eq!(shown(&j), ["Anne"], "request 1 reverted");
    assert!(
        j.menu(&["Requests", "Perform Find"]),
        "Requests › Perform Find"
    );
    let t = j.table("Num").unwrap().id;
    assert_eq!(j.app().found.get(&t).map(Vec::len), Some(2), "Anne or Bob");
    j.finish();
}

/// Browse mode: Format › Style › Bold, Size › 18, Text Color › Other
/// Color… on the text typed; kept after reopening.
#[test]
fn journey_styled_text() {
    let (mut j, path) = start("Sty");
    j.add_text_field("Nom");
    j.new_record_with("Nom", "Bonjour");
    let at = j.field_box("Nom").unwrap();
    press(&mut j.h, at);
    j.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    j.run(2);
    assert!(
        j.menu(&["Format", "Style", "Bold"]),
        "Format › Style › Bold"
    );
    assert!(j.menu(&["Format", "Size", "18"]), "Format › Size › 18");
    assert!(
        j.menu(&["Format", "Text Color", "Other Color…"]),
        "Format › Text Color › Other Color…"
    );
    assert!(j.app().app15.color.is_some(), "no « Color » dialog");
    // The fourth basic colour, then OK.
    // Every control of the dialog is named (the layout behind is not its).
    let bad = crate::ui_tests::unnamed(&j.h);
    let bad: Vec<_> = (bad.iter())
        .filter(|b| !b.contains("Bonjour") && !b.contains("[0.0 "))
        .collect();
    assert!(bad.is_empty(), "{bad:#?}");
    let fourth = if crate::i18n::french() {
        "Couleur de base 4 (#00FF80)"
    } else {
        "Basic color 4 (#00FF80)"
    };
    assert!(j.click(fourth), "the basic colours");
    let rgb = j.app().app15.color.as_ref().unwrap().rgb;
    assert_eq!(rgb, [0, 255, 128]);
    assert!(j.click("OK"), "Color's OK");
    // A click on the layout outside the field commits the record.
    let at = j.field_box("Nom").unwrap();
    press(&mut j.h, at + egui::vec2(0.0, 300.0));
    j.run(3);
    assert!(j.app().editing.is_none(), "the record is still open");
    let styled = |j: &J| {
        let t = j.table("Sty").unwrap();
        let f = t.field_by_name("Nom").unwrap().id;
        j.db().styled_rep(t.id, 0, f, 1)
    };
    let s = styled(&j);
    assert!(s.is_some(), "no style stored");
    let before = format!("{:?}", s);
    j.reopen(&path);
    let after = format!("{:?}", styled(&j));
    assert_eq!(after, before, "styles after reopening");
    assert!(
        after.contains(&format!("{}", 18)),
        "size 18 after reopening: {after}"
    );
    let [r, g, b] = rgb;
    assert!(
        after.contains(&format!("{r}, {g}, {b}")),
        "the colour after reopening: {after}"
    );
    j.finish();
}

/// File › Print Setup…: Letter, Landscape; Preview follows.
#[test]
fn journey_print_setup() {
    let (mut j, _) = start("Prt");
    assert!(j.menu(&["File", "Print Setup…"]), "File › Print Setup…");
    assert!(j.pick("A4", "Letter"), "Size: Letter");
    assert!(j.click("Landscape"), "Landscape");
    assert!(j.click("OK"), "Print Setup's OK");
    let ps = j.app().doc.as_ref().unwrap().page_setup;
    assert!(ps.landscape, "landscape");
    assert_eq!(print::PAPER_SIZES[ps.size].1, "Letter", "paper");
    assert!(j.menu(&["View", "Preview Mode"]), "View › Preview Mode");
    assert!(
        j.menu(&["File", "Print Setup…"]),
        "File › Print Setup… in Preview"
    );
    assert!(j.pick("Letter", "A4"), "Size: A4");
    assert!(j.click("Portrait"));
    assert!(j.click("OK"));
    let ps = j.app().doc.as_ref().unwrap().page_setup;
    assert!(!ps.landscape && print::PAPER_SIZES[ps.size].1 == "A4");
    j.finish();
}

impl J {
    /// The mouse wheel turned over the control labelled `label`.
    fn wheel_over(&mut self, label: &str, dy: f32) {
        if let Some(r) = self.text_rect(label) {
            self.h.event(egui::Event::PointerMoved(r.center()));
            self.h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, dy),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: egui::Modifiers::NONE,
            });
            self.run(6);
        }
    }

    /// The layout menu of the status toolbar, to layout number `i`.
    fn app_mut_layout(&mut self, i: usize) {
        let names: Vec<String> = self
            .app()
            .doc
            .as_ref()
            .unwrap()
            .layouts
            .iter()
            .map(|l| l.name.clone())
            .collect();
        let cur = self.layout_name();
        if cur != names[i] {
            assert!(self.pick(&cur, &names[i]), "the layout menu");
        }
    }
}

/// File › Manage › Custom Menus…: a copy of the Edit menu with an item
/// renamed and given a shortcut, a menu set with it and the Tools menu,
/// made the file's default; the menu bar shows it, Tools › Custom Menus
/// switches back and forth; kept after reopening.
#[test]
fn journey_custom_menus() {
    let (mut j, path) = start("Cmn");
    assert!(
        j.menu(&["File", "Manage", "Custom Menus…"]),
        "File › Manage › Custom Menus…"
    );
    assert!(
        j.text_rect("Default menu set for this file:").is_some(),
        "no Manage Custom Menus"
    );
    assert!(j.click("Custom Menus"), "the Custom Menus tab");
    assert!(j.click("Create…"), "Create…");
    // « Start with a standard FileMaker menu »: the Edit menu, named as
    // FileMaker French names it (🔸 the English names were not observed).
    let edit = "Edition";
    assert!(j.press_label(edit), "the Edit menu row");
    assert!(j.click("OK"), "Create's OK");
    // The editor: the Copy item renamed « Copy It », Ctrl+Shift+K.
    let copy = j
        .labels()
        .into_iter()
        .find(|l| l.starts_with("Copy") || l.starts_with("Copier"))
        .expect("the Copy item");
    assert!(j.press_label(&copy), "the Copy item row");
    assert!(j.click("Item Name:"), "Item Name: check box");
    assert!(
        j.type_into("cm_item_name", "\"Copy It\""),
        "the item name box"
    );
    assert!(
        j.click("Keyboard Shortcut:"),
        "Keyboard Shortcut: check box"
    );
    j.h.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
        egui::Key::K,
    );
    j.run(2);
    assert!(j.click("OK"), "Specify Shortcut's OK");
    assert!(j.click("OK"), "Edit Custom Menu's OK");
    let menu_name = j
        .labels()
        .into_iter()
        .find(|l| l.starts_with(edit) && l.len() > edit.len() + 1)
        .expect("the new menu listed");
    // The set: the new menu and [Scripts].
    assert!(j.click("Custom Menu Sets"), "the sets tab");
    assert!(j.click("Create…"), "Create… a set");
    assert!(j.type_into("cms_name", "Mine"), "the set name box");
    for (row, wheel) in [
        (format!("{menu_name} {edit}"), -2000.0),
        ("[Scripts] Scripts".into(), 2000.0),
    ] {
        assert!(j.click("Add…"), "Add…");
        // The list is longer than its box: scrolled to the row first.
        j.wheel_over("Select a menu to use:", wheel);
        assert!(j.press_label(&row), "{row} in Select a Menu");
        assert!(j.click("Select"), "Select a Menu's Select");
    }
    assert!(j.click("OK"), "Edit Custom Menu Set's OK");
    assert!(j.click("OK"), "Manage Custom Menus' OK");
    assert!(
        j.text_rect("Default menu set for this file:").is_none(),
        "Manage Custom Menus still open"
    );
    let check_bar = |j: &mut J, custom: bool| {
        let has = |j: &J, l: &str| j.h.query_all_by_label(l).next().is_some();
        // The custom set: no Records menu; the Edit copy holds « Copy It ».
        assert_eq!(!has(j, "Records"), custom, "custom menu bar: {custom}");
        if custom {
            assert!(j.menu(&[edit]), "the Edit copy in the menu bar");
            assert!(
                j.labels().iter().any(|l| l.starts_with("Copy It")),
                "« Copy It » not in the menu: {:?}",
                j.labels()
            );
            j.h.key_press(egui::Key::Escape);
            j.run(2);
        }
    };
    check_bar(&mut j, false);
    // Tools › Custom Menus › Mine: this window's bar (nothing saved).
    assert!(
        j.menu(&["Tools", "Custom Menus", "Mine"]),
        "Tools › Custom Menus › Mine"
    );
    check_bar(&mut j, true);
    // Reopened: the standard menus; then Mine made the file's default.
    j.reopen(&path);
    check_bar(&mut j, false);
    assert!(j.menu(&["File", "Manage", "Custom Menus…"]));
    assert!(
        j.pick_near("Default menu set for this file:", "Mine"),
        "the default set menu"
    );
    assert!(j.click("OK"), "Manage Custom Menus' OK");
    j.reopen(&path);
    check_bar(&mut j, true);
    j.finish();
}

/// File › Manage › Value Lists…: a list from another file, its file
/// added with « Add FileMaker Data Source… »; then File › Manage ›
/// External Data Sources…: the source renamed, another created and
/// deleted. Kept after reopening.
#[test]
fn journey_value_list_from_another_file_and_sources() {
    let dir = J::dir("Vlo");
    // The other file, Villes, with list « Cities ».
    let other = dir.join("Villes.fmp12");
    {
        let mut k = J::new();
        k.blank(&other);
        assert!(k.menu(&["File", "Manage", "Value Lists…"]));
        assert!(k.click("New…"));
        assert!(k.type_into("Value List Name:", "Cities"));
        let at = k.lowest_input().expect("custom values box");
        k.type_at(at, "Paris\nLyon");
        assert!(k.click("OK"));
        assert!(k.click("OK"));
        assert!(k.menu(&["File", "Close"]));
        k.run(3);
        assert!(k.app().doc.is_none(), "Villes still open");
    }
    let path = dir.join("Main.fmp12");
    let mut j = J::new();
    j.tmp.push(dir.clone());
    j.blank(&path);
    assert!(j.menu(&["File", "Manage", "Value Lists…"]));
    assert!(j.click("New…"), "New…");
    assert!(j.type_into("Value List Name:", "FromVilles"));
    assert!(
        j.click("Use value list from another file:"),
        "« Use value list from another file: »"
    );
    crate::value_lists_ui::OPEN_FILE.with(|p| *p.borrow_mut() = Some(other.clone()));
    // The file menu (the list menu under it shows « <unknown> » too).
    let file_menu =
        j.h.query_all_by_role(Role::ComboBox)
            .find(|n| n.accesskit_node().value().as_deref() == Some("<unknown>"))
            .map(|n| n.rect().center())
            .expect("the file menu");
    press(&mut j.h, file_menu);
    assert!(
        j.click("Add FileMaker Data Source…"),
        "the file menu's « Add FileMaker Data Source… »"
    );
    assert!(
        j.pick("<unknown>", "Cities"),
        "the other file's list « Cities »"
    );
    assert!(j.click("OK"), "Edit Value List's OK");
    assert!(j.click("OK"), "Manage Value Lists' OK");
    let list = |j: &J| {
        j.db()
            .value_lists
            .iter()
            .find(|v| v.name == "FromVilles")
            .map(|v| format!("{:?}", v.source))
    };
    let src = list(&j).expect("the list FromVilles");
    assert!(
        src.contains("External"),
        "not a list of another file: {src}"
    );
    let sources = |j: &J| {
        fmstore::occurrences::read_sources(j.app().doc.as_ref().unwrap().file.bytes())
            .unwrap()
            .into_values()
            .map(|s| s.name)
            .collect::<Vec<String>>()
    };
    assert_eq!(sources(&j), ["Villes"], "the source added");
    // External Data Sources: rename Villes, create and delete Tmp.
    assert!(
        j.menu(&["File", "Manage", "External Data Sources…"]),
        "File › Manage › External Data Sources…"
    );
    assert!(j.press_label("Villes"), "the Villes row");
    assert!(j.click("Edit..."), "Edit...");
    assert!(j.type_into("Name:", "Towns"), "the Name box");
    assert!(j.click("OK"), "the source editor's OK");
    assert_eq!(sources(&j), ["Towns"], "renamed");
    assert!(j.click("New..."), "New...");
    assert!(j.type_into("Name:", "Tmp"));
    assert!(j.type_into("File Path", "file:Tmp.fmp12"));
    assert!(j.click("OK"), "the source editor's OK");
    assert_eq!(sources(&j).len(), 2, "created: {:?}", sources(&j));
    assert!(j.press_label("Tmp"), "the Tmp row");
    assert!(j.click("Delete"), "Delete");
    assert_eq!(sources(&j), ["Towns"], "deleted");
    assert!(j.click("OK"), "External Data Sources' OK");
    j.reopen(&path);
    assert_eq!(sources(&j), ["Towns"], "sources after reopening");
    assert_eq!(list(&j), Some(src), "the list after reopening");
    j.finish();
}

/// A checkbox set and a radio button set on a list of three values,
/// placed with Insert › Field/Control; in Browse two boxes ticked and one
/// button chosen; kept and shown after reopening.
#[test]
fn journey_checkbox_and_radio_sets() {
    let (mut j, path) = start("Chk");
    assert!(j.menu(&["File", "Manage", "Value Lists…"]));
    assert!(j.click("New…"));
    assert!(j.type_into("Value List Name:", "Colours"));
    let at = j.lowest_input().expect("custom values box");
    j.type_at(at, "Red\nGreen\nBlue");
    assert!(j.click("OK"));
    assert!(j.click("OK"));
    j.add_text_field("Tags");
    j.add_text_field("Pick");
    assert!(j.menu(&["View", "Layout Mode"]));
    // A click on the empty layout first: with none, FileMaker puts the
    // object right of the layout, without its label (LAY-13 v1.1 §2.3).
    j.draw_at(450.0, 200.0);
    for (item, field, y) in [
        ("Checkbox Set", "Tags", 200.0),
        ("Radio Button Set", "Pick", 330.0),
    ] {
        assert!(
            j.menu(&["Insert", "Field/Control", item]),
            "Insert › Field/Control › {item}"
        );
        assert!(j.click(field), "{field} in Specify Field");
        assert!(j.click("OK"), "Specify Field's OK");
        let sel = j.app().designer.as_ref().unwrap().selection();
        let id = objects(&j)
            .into_iter()
            .find(|o| o.kind == K::FIELD && sel.contains(&o.id))
            .map(|o| o.id)
            .expect("the field object selected");
        // Inserted at the same place: moved apart.
        j.move_object_by(id, 0.0, y - 100.0);
        assert!(j.click(tr("Data")), "Inspector › Data");
        if j.text_rect(tr("Value list")).is_none() {
            j.click(crate::design::panes::t("Field"));
        }
        assert!(
            j.pick(tr("<None>"), "Colours"),
            "value list menu for {field}"
        );
        let o = objects(&j).into_iter().find(|o| o.id == id).unwrap();
        assert!(o.value_list.is_some(), "{field}: no value list");
    }
    assert!(j.menu(&["Layouts", "Save Layout"]));
    assert!(j.menu(&["View", "Browse Mode"]));
    assert!(j.menu(&["Records", "New Record"]));
    for v in ["Red", "Blue"] {
        let at =
            j.h.query_all_by_role(Role::CheckBox)
                .find(|n| n.accesskit_node().label().as_deref() == Some(v))
                .map(|n| n.rect().center())
                .expect("the checkbox");
        press(&mut j.h, at);
        j.run(2);
    }
    // The radio set's « Green » (the second « Green » drawn).
    let greens: Vec<egui::Pos2> =
        j.h.query_all_by_label("Green")
            .map(|n| n.rect().center())
            .collect();
    assert_eq!(greens.len(), 2, "both sets show « Green »");
    let lowest = *greens.iter().max_by(|a, b| a.y.total_cmp(&b.y)).unwrap();
    press(&mut j.h, lowest);
    j.run(2);
    let at = j.field_box("Tags").map(|p| p + egui::vec2(0.0, 400.0));
    if let Some(at) = at {
        press(&mut j.h, at);
        j.run(2);
    }
    let vals = |j: &J| {
        (
            j.values("Chk", "Tags").first().cloned().unwrap_or_default(),
            j.values("Chk", "Pick").first().cloned().unwrap_or_default(),
        )
    };
    let (tags, pick) = vals(&j);
    let mut t: Vec<&str> = tags.split(['\r', '\n']).collect();
    t.sort();
    assert_eq!(t, ["Blue", "Red"], "the checkboxes ticked");
    assert_eq!(pick, "Green", "the radio button chosen");
    j.reopen(&path);
    assert_eq!(vals(&j), (tags, pick), "values after reopening");
    for v in ["Red", "Green", "Blue"] {
        assert_eq!(
            j.h.query_all_by_label(v).count(),
            2,
            "« {v} » in both sets after reopening"
        );
    }
    j.finish();
}

/// Insert › Popover Button and Button Bar: each made at once with its
/// setup panel; the popover opens in Browse mode on a click.
#[test]
fn journey_popover_and_button_bar() {
    let (mut j, path) = start("Pop");
    assert!(j.menu(&["View", "Layout Mode"]));
    // A click on the empty layout first: with none, FileMaker puts it
    // right of the layout (APP-09 v1.2 §2.6).
    j.draw_at(600.0, 250.0);
    assert!(
        j.menu(&["Insert", "Popover Button"]),
        "Insert › Popover Button"
    );
    assert!(
        j.text_rect(crate::design::controls_ui::t("Popover Button Setup"))
            .is_some(),
        "no Popover Button Setup panel"
    );
    assert!(j.type_into("Label", "Pop"), "the popover button's label");
    let pb = objects(&j)
        .into_iter()
        .find(|o| o.kind == K::POPOVER_BUTTON)
        .expect("a popover button");
    // Its panel closed first (beside the 20 pt button, it covers it).
    j.click("Close ×");
    j.move_object(pb.id, -300.0);
    assert!(j.menu(&["Insert", "Button Bar"]), "Insert › Button Bar");
    assert!(
        j.text_rect(crate::design::controls_ui::t("Button Bar Setup"))
            .is_some(),
        "no Button Bar Setup panel"
    );
    assert!(j.click("Add segment"), "Add segment");
    j.click("Close ×");
    let bar = objects(&j)
        .into_iter()
        .find(|o| o.kind == K::BUTTON_BAR)
        .expect("a button bar");
    let segs = objects(&j)
        .iter()
        .filter(|o| o.parent == Some(bar.id))
        .count();
    assert!(segs >= 3, "segments: {segs}");
    // Format › Popover Button Setup reopens the panel.
    j.click_object(pb.id, false);
    assert!(
        j.menu(&["Format", "Popover Button Setup"]),
        "Format › Popover Button Setup"
    );
    j.click("Close ×");
    assert!(j.menu(&["Layouts", "Save Layout"]));
    assert!(j.menu(&["View", "Browse Mode"]));
    assert!(j.menu(&["Records", "New Record"]));
    assert!(j.press_label("Pop"), "the popover button in Browse");
    j.run(2);
    assert!(j.app().objs.popover.is_some(), "the popover did not open");
    j.reopen(&path);
    let os = objects(&j);
    assert!(
        os.iter()
            .any(|o| o.kind == K::POPOVER_BUTTON && o.text.as_deref() == Some("Pop"))
    );
    assert!(os.iter().any(|o| o.kind == K::POPOVER));
    let bar = os
        .iter()
        .find(|o| o.kind == K::BUTTON_BAR)
        .expect("bar after reopening");
    assert_eq!(
        os.iter().filter(|o| o.parent == Some(bar.id)).count(),
        segs,
        "segments after reopening"
    );
    j.finish();
}

/// Tools › Database Design Report… (HTML, then XML) into a folder; File ›
/// Save/Send Records As › Snapshot Link…, then File › Open… on it; View ›
/// Ruler; Help › About BaseCraft….
#[test]
fn journey_ddr_snapshot_ruler_about() {
    let (mut j, path) = start("Rep");
    let dir = path.parent().unwrap().to_path_buf();
    j.add_text_field("Nom");
    j.new_record_with("Nom", "Un");
    j.new_record_with("Nom", "Deux");
    for (fmt, file) in [("HTML", "Summary.html"), ("XML", "Summary.xml")] {
        assert!(
            j.menu(&["Tools", "Database Design Report…"]),
            "Tools › Database Design Report…"
        );
        assert!(j.click(fmt), "{fmt}");
        // Not opened in the browser.
        if j.h
            .query_all_by_label("Automatically open report when done")
            .any(|n| n.accesskit_node().toggled() == Some(egui::accesskit::Toggled::True))
        {
            j.click("Automatically open report when done");
        }
        crate::launch::SAVE_AS.with(|s| *s.borrow_mut() = Some(dir.join(file)));
        assert!(j.click("Create"), "the report's Create");
        assert!(dir.join(file).exists(), "no {file}: {:?}", j.app().error);
    }
    let xml = std::fs::read(dir.join("Rep_fmp12.xml")).unwrap_or_default();
    assert!(!xml.is_empty(), "no Rep_fmp12.xml");
    // Snapshot Link: the found set (one record found).
    assert!(j.menu(&["View", "Find Mode"]));
    let at = j.field_box("Nom").unwrap();
    j.type_at(at, "Deux");
    j.h.key_press(egui::Key::Enter);
    j.run(4);
    let link = dir.join("Rep.fmpsl");
    crate::launch::SAVE_AS.with(|s| *s.borrow_mut() = Some(link.clone()));
    assert!(
        j.menu(&["File", "Save/Send Records As", "Snapshot Link…"]),
        "File › Save/Send Records As › Snapshot Link…"
    );
    assert!(link.exists(), "no snapshot link: {:?}", j.app().error);
    assert!(j.menu(&["Records", "Show All Records"]));
    crate::value_lists_ui::OPEN_FILE.with(|p| *p.borrow_mut() = Some(link.clone()));
    assert!(j.menu(&["File", "Open…"]), "File › Open…");
    let t = j.table("Rep").unwrap().id;
    assert_eq!(
        j.app().found.get(&t).map(Vec::len),
        Some(1),
        "the snapshot's found set in {}",
        j.app().front_name()
    );
    // View › Ruler, Help › About BaseCraft….
    assert!(j.menu(&["View", "Ruler"]), "View › Ruler");
    assert!(j.app().app15.ruler, "the ruler is not shown");
    assert!(
        j.menu(&["Help", "About BaseCraft…"]),
        "Help › About BaseCraft…"
    );
    assert!(j.app().app15.about, "no About box");
    j.h.key_press(egui::Key::Escape);
    j.run(3);
    if j.app().app15.about {
        j.missing("about", "the About box cannot be closed with Escape");
    }
    j.finish();
}

impl J {
    /// Script Workspace: step `id` from the palette (found by name).
    fn add_step(&mut self, id: u16) {
        let name = workspace::step_label(id).unwrap();
        self.h.get_by_label(workspace::tw("Find Step")).focus();
        self.run(1);
        self.h
            .key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        self.h
            .get_by_label(workspace::tw("Find Step"))
            .type_text(&name.to_lowercase());
        self.run(2);
        assert!(self.click(name), "step {name} not in the palette");
    }

    /// The step editor's text box labelled `label`, retyped.
    fn retype(&mut self, label: &str, text: &str) -> bool {
        let Some(n) = self.h.query_all_by_label(label).next_back() else {
            return false;
        };
        n.focus();
        self.run(1);
        self.h
            .key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        self.run(1);
        self.h
            .get_all_by_label(label)
            .next_back()
            .unwrap()
            .type_text(text);
        self.run(1);
        self.h.key_press(egui::Key::Enter);
        self.run(2);
        true
    }
}

/// A script built in the Script Workspace and run from the Scripts menu:
/// Open Manage Database (the script waits for its OK), Execute FileMaker
/// Data API (create, then read), Export Field Contents, Close Popover.
#[test]
fn journey_script_steps() {
    let (mut j, path) = start("Api");
    let dir = path.parent().unwrap().to_path_buf();
    j.add_text_field("Nom");
    j.new_record_with("Nom", "First");
    assert!(j.menu(&["Scripts", "Script Workspace…"]));
    assert!(j.click("New Script"), "New Script");
    j.h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    j.h.event(egui::Event::Text("S".into()));
    j.h.key_press(egui::Key::Enter);
    j.run(2);
    use fmp12::scripts::id as sid;
    j.add_step(38); // Open Manage Database
    j.add_step(sid::SET_VARIABLE);
    assert!(j.retype(tr("Name:"), "$$after"));
    assert!(j.retype(tr("Value:"), "\"done\""));
    // Data API: create, then read.
    for (var, req) in [
        (
            "$$created",
            r#"JSONSetElement ( "{}" ; ["layouts" ; "Api" ; JSONString] ; ["action" ; "create" ; JSONString] ; ["fieldData.Nom" ; "Zed" ; JSONString] )"#,
        ),
        (
            "$$read",
            r#"JSONSetElement ( "{}" ; ["layouts" ; "Api" ; JSONString] ; ["action" ; "read" ; JSONString] )"#,
        ),
    ] {
        j.add_step(203);
        assert!(j.retype(tr("or variable:"), var), "Data API target");
        assert!(j.retype(workspace::tw("Request:"), req), "Data API request");
    }
    // Export Field Contents [Api::Nom ; "file:out.txt"].
    j.add_step(132);
    assert!(j.pick("?", "Nom"), "Export Field Contents' field");
    let at =
        j.h.query_all_by_label(workspace::tw("File (one path per line):"))
            .next_back()
            .map(|n| n.rect().center())
            .expect("the path box");
    j.type_at(at, "file:out.txt");
    j.add_step(169); // Close Popover
    j.add_step(sid::SET_VARIABLE);
    assert!(j.retype(tr("Name:"), "$$end"));
    assert!(j.retype(tr("Value:"), "1"));
    workspace::click_menu(&mut j.h, "File", "Save");
    j.close_window("Script Workspace");
    // Run it: Manage Database opens, the script waits.
    assert!(j.menu(&["Scripts", "S"]), "Scripts › S");
    j.run(4);
    assert!(
        j.app().manage_db.is_some(),
        "Open Manage Database opened nothing"
    );
    assert_eq!(j.global("$$after"), None, "the script did not wait");
    assert!(j.click("OK"), "Manage Database's OK");
    j.run(6);
    assert_eq!(
        j.global("$$after").as_deref(),
        Some("done"),
        "the script went on"
    );
    let created = j.global("$$created").unwrap_or_default();
    assert!(created.contains("recordId"), "Data API create: {created}");
    assert!(
        j.values("Api", "Nom").contains(&"Zed".to_string()),
        "no record Zed: {:?}",
        j.values("Api", "Nom")
    );
    let read = j.global("$$read").unwrap_or_default();
    assert!(
        read.contains("First") && read.contains("Zed"),
        "Data API read: {read}"
    );
    // UTF-16LE with a byte order mark, as FileMaker writes text.
    let out = std::fs::read(dir.join("out.txt")).unwrap_or_default();
    let units: Vec<u16> = out
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let text = String::from_utf16_lossy(&units);
    assert_eq!(
        text.trim_start_matches('\u{feff}'),
        "First",
        "Export Field Contents"
    );
    assert_eq!(j.global("$$end").as_deref(), Some("1"), "the script's end");
    j.finish();
}
