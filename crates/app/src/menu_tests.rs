//! Issue #1: a "dynamic menu" of buttons, in a portal and driven by `$$`
//! variables, in Browse mode.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use fmp12::layouts::{Bounds, LayoutObject, kind};
use fmp12::scripts::{Script, Step, StepParams, id};

use super::*;
use crate::ui_tests::harness_for;

/// Clients (one record, Id 1) and Menu (Home, Sales, Stock, all of
/// client 1), the Clients layout shown. Returns the app and Menu's
/// occurrence.
fn menu_app() -> (App, u32) {
    use fmp12::schema::DataType;
    use fmp12::schema_edit::{FieldSpec, RelationshipSpec};
    let mut file =
        fmp12::File::from_bytes(fmp12::schema_edit::new_file("Clients").unwrap()).unwrap();
    let mut db = engine::Database::load(&file).unwrap();
    let c = db.tables[0].id;
    let id = FieldSpec::new("Id", DataType::Number);
    let id = db.add_field(&mut file, c, &id).unwrap();
    let name = FieldSpec::new("Name", DataType::Text);
    let name = db.add_field(&mut file, c, &name).unwrap();
    let m = db.add_table(&mut file, "Menu").unwrap();
    let label = FieldSpec::new("Label", DataType::Text);
    let label = db.add_field(&mut file, m, &label).unwrap();
    let cid = FieldSpec::new("ClientId", DataType::Number);
    let cid = db.add_field(&mut file, m, &cid).unwrap();
    let to =
        |db: &engine::Database, n: &str| db.occurrences.iter().find(|o| o.name == n).unwrap().id;
    let (cto, mto) = (to(&db, "Clients"), to(&db, "Menu"));
    db.add_relationship(&mut file, &RelationshipSpec::equal(cto, id, mto, cid))
        .unwrap();
    let r = db.new_record(c).unwrap();
    db.set_values(c, r, &[(id, "1".into()), (name, "Ada".into())]);
    for l in ["Home", "Sales", "Stock"] {
        let r = db.new_record(m).unwrap();
        db.set_values(m, r, &[(label, l.into()), (cid, "1".into())]);
    }
    let mut app = App::default();
    app.open("Menu".into(), db.save(&file).unwrap());
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "Clients").unwrap();
    (app, mto)
}

fn compile(app: &App, src: &str) -> fmp12::scripts::Calc {
    let names = script::text::Names {
        db: &app.doc.as_ref().unwrap().db,
        scripts: &app.engine.as_ref().unwrap().scripts,
    };
    names.compile(src).unwrap()
}

/// Set Variable [ `var` ; `value` ].
fn set_var(app: &App, var: &str, value: &str) -> Step {
    let mut s = Step::new(id::SET_VARIABLE);
    s.params = StepParams::SetVariable {
        name: var.into(),
        value: Some(compile(app, value)),
        repetition: None,
    };
    s
}

/// Script `sid` of `steps`, and a Perform Script step running it.
fn script(app: &mut App, sid: u32, steps: Vec<Step>) -> Step {
    app.engine.as_mut().unwrap().scripts.push(Script {
        id: sid,
        name: format!("Menu {sid}"),
        options: 0,
        steps,
    });
    let mut s = Step::new(id::PERFORM_SCRIPT);
    s.params = StepParams::PerformScript {
        script: Some(sid),
        parameter: None,
    };
    s
}

/// The body's top on the shown layout.
fn body_top(app: &App) -> f64 {
    let l = &app.doc.as_ref().unwrap().layouts[app.layout];
    l.parts.iter().find(|p| p.kind == 4).unwrap().top
}

/// Adds `o` to the shown layout under a new id, returned.
fn add(app: &mut App, mut o: LayoutObject) -> u64 {
    let li = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[li];
    o.id = l.objects.iter().map(|x| x.id).max().unwrap_or(0) + 1;
    let id = o.id;
    l.objects.push(o);
    id
}

fn at(top: f64, left: f64, h: f64, w: f64) -> Bounds {
    Bounds {
        top,
        left,
        bottom: top + h,
        right: left + w,
    }
}

/// A button labelled `text` running `step`.
fn button(text: &str, b: Bounds, parent: Option<u64>, step: Step) -> LayoutObject {
    LayoutObject {
        kind: kind::BUTTON,
        bounds: b,
        text: Some(text.into()),
        parent,
        button: Some(step),
        ..Default::default()
    }
}

/// A 3-row portal on Menu, 300 × 90 points, below the layout's fields.
fn portal(app: &mut App, mto: u32) -> u64 {
    let top = body_top(app) + 200.0;
    add(
        app,
        LayoutObject {
            kind: kind::PORTAL,
            bounds: at(top, 20.0, 90.0, 300.0),
            portal: Some((mto as u64, 3, 1)),
            ..Default::default()
        },
    )
}

fn global(h: &Harness<'_, App>, var: &str) -> String {
    let g = &h.state().engine.as_ref().unwrap().session.globals;
    g.get(&(var.to_lowercase(), 1))
        .map(|v| v.to_text())
        .unwrap_or_default()
}

/// The centres of the buttons labelled `label`, top to bottom.
fn buttons(h: &Harness<'_, App>, label: &str) -> Vec<egui::Pos2> {
    let mut v: Vec<egui::Pos2> = h
        .query_all_by_label(label)
        .map(|n| n.rect().center())
        .collect();
    v.sort_by(|a, b| a.y.total_cmp(&b.y));
    v
}

/// A real pointer click (hit testing decides who takes it).
fn click_at(h: &mut Harness<'_, App>, at: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.event(egui::Event::PointerMoved(at));
    h.event(button(true));
    h.event(button(false));
    h.run_steps(3);
}

fn browse(app: App) -> Harness<'static, App> {
    let mut h = harness_for(app);
    h.state_mut().browse_mode();
    h.run_steps(3);
    h
}

/// A menu in a portal: row 2's button runs its script in row 2's record
/// (the related field and Get ( ActivePortalRowNumber )).
#[test]
fn issue1_portal_row_button() {
    let (mut app, mto) = menu_app();
    let steps = vec![
        set_var(&app, "$$picked", "Menu::Label"),
        set_var(&app, "$$row", "Get ( ActivePortalRowNumber )"),
    ];
    let pick = script(&mut app, 900, steps);
    let p = portal(&mut app, mto);
    add(
        &mut app,
        button("Pick", at(4.0, 10.0, 20.0, 100.0), Some(p), pick),
    );
    let mut h = browse(app);
    let rows = buttons(&h, "Pick");
    assert_eq!(rows.len(), 3);
    click_at(&mut h, rows[1]);
    assert_eq!(global(&h, "$$picked"), "Sales");
    assert_eq!(global(&h, "$$row"), "2");
    // The button's row became the active one.
    let st = h.state();
    let (_, ri) = st.portal_row().unwrap();
    let db = &st.doc.as_ref().unwrap().db;
    let m = db.table_of(mto).unwrap();
    assert_eq!(
        db.value(m.id, ri, m.field_by_name("Label").unwrap().id)
            .to_text(),
        "Sales"
    );
}

/// A group of buttons and a button bar's segment inside a portal row
/// are drawn in each row, and clickable.
#[test]
fn issue1_grouped_buttons_in_portal() {
    let (mut app, mto) = menu_app();
    let pick = set_var(&app, "$$picked", "Menu::Label");
    let p = portal(&mut app, mto);
    let g = add(
        &mut app,
        LayoutObject {
            kind: 8,
            bounds: at(2.0, 10.0, 24.0, 100.0),
            parent: Some(p),
            ..Default::default()
        },
    );
    add(
        &mut app,
        button("Grouped", at(2.0, 0.0, 20.0, 90.0), Some(g), pick.clone()),
    );
    let bar = add(
        &mut app,
        LayoutObject {
            kind: kind::BUTTON_BAR,
            bounds: at(2.0, 140.0, 24.0, 120.0),
            parent: Some(p),
            ..Default::default()
        },
    );
    add(
        &mut app,
        button("Segment", at(0.0, 0.0, 20.0, 60.0), Some(bar), pick),
    );
    let mut h = browse(app);
    assert_eq!(buttons(&h, "Grouped").len(), 3);
    let segs = buttons(&h, "Segment");
    assert_eq!(segs.len(), 3);
    click_at(&mut h, segs[2]);
    assert_eq!(global(&h, "$$picked"), "Stock");
    let grouped = buttons(&h, "Grouped");
    click_at(&mut h, grouped[0]);
    assert_eq!(global(&h, "$$picked"), "Home");
}

/// A `$$`-driven menu: hidden while `$$menu` is empty, shown (and
/// clickable) once a toggle button's script sets it; a label calculation
/// and a portal filter on `$$` follow.
#[test]
fn issue1_globals_drive_the_menu() {
    let (mut app, mto) = menu_app();
    let top = body_top(&app) + 320.0;
    let steps = vec![set_var(&app, "$$menu", "1")];
    let toggle = script(&mut app, 901, steps);
    add(
        &mut app,
        button("Toggle", at(top, 20.0, 24.0, 100.0), None, toggle),
    );
    let mut item = button(
        "Reports",
        at(top, 140.0, 24.0, 100.0),
        None,
        set_var(&app, "$$picked", "\"reports\""),
    );
    item.hide = Some(compile(&app, "IsEmpty ( $$menu )").0);
    add(&mut app, item);
    let mut labelled = button("", at(top, 260.0, 24.0, 100.0), None, Step::new(id::BEEP));
    labelled.label = Some(compile(&app, "If ( $$menu ; \"Close\" ; \"Open\" )").0);
    add(&mut app, labelled);
    // The portal leaves out the row `$$hide` names.
    let p = portal(&mut app, mto);
    let filter = compile(&app, "Menu::Label <> $$hide").0;
    {
        let li = app.layout;
        let o = app.doc.as_mut().unwrap().layouts[li]
            .objects
            .iter_mut()
            .find(|o| o.id == p)
            .unwrap();
        o.portal_flags = fmp12::layouts::portal_flags::FILTER;
        o.portal_filter = Some(filter);
    }
    let pick = set_var(&app, "$$picked", "Menu::Label");
    add(
        &mut app,
        button("Pick", at(4.0, 10.0, 20.0, 100.0), Some(p), pick),
    );
    let mut h = browse(app);
    assert!(buttons(&h, "Reports").is_empty());
    assert_eq!(buttons(&h, "Open").len(), 1);
    assert_eq!(buttons(&h, "Pick").len(), 3);
    let t = buttons(&h, "Toggle")[0];
    click_at(&mut h, t);
    assert_eq!(global(&h, "$$menu"), "1");
    assert!(buttons(&h, "Open").is_empty());
    assert_eq!(buttons(&h, "Close").len(), 1);
    let r = buttons(&h, "Reports");
    assert_eq!(r.len(), 1);
    click_at(&mut h, r[0]);
    assert_eq!(global(&h, "$$picked"), "reports");
    // A global set elsewhere shows at the next frame.
    let g = &mut h.state_mut().engine.as_mut().unwrap().session.globals;
    g.insert(("$$hide".into(), 1), calc::Value::text("Sales"));
    h.run_steps(2);
    let rows = buttons(&h, "Pick");
    assert_eq!(rows.len(), 2);
    click_at(&mut h, rows[1]);
    assert_eq!(global(&h, "$$picked"), "Stock");
}

/// A field set up as a button runs its action instead of being entered;
/// a button inside an open popover takes its click.
#[test]
fn issue1_field_button_and_popover_button() {
    let (mut app, _) = menu_app();
    let top = body_top(&app) + 320.0;
    let (cto, name) = {
        let db = &app.doc.as_ref().unwrap().db;
        let to = db
            .occurrences
            .iter()
            .find(|o| o.name == "Clients")
            .unwrap()
            .id;
        let f = db.table_of(to).unwrap().field_by_name("Name").unwrap().id;
        (to, f)
    };
    let step = set_var(&app, "$$picked", "Clients::Name");
    add(
        &mut app,
        LayoutObject {
            kind: kind::FIELD,
            name: "NameButton".into(),
            bounds: at(top, 20.0, 24.0, 120.0),
            field: Some((cto as u64, name as u64, 1)),
            button: Some(step),
            ..Default::default()
        },
    );
    let pb = add(
        &mut app,
        LayoutObject {
            kind: kind::POPOVER_BUTTON,
            bounds: at(top, 200.0, 24.0, 80.0),
            text: Some("More".into()),
            ..Default::default()
        },
    );
    let pop = add(
        &mut app,
        LayoutObject {
            kind: kind::POPOVER,
            bounds: at(top + 30.0, 200.0, 100.0, 160.0),
            popover: Some(pb),
            ..Default::default()
        },
    );
    {
        let li = app.layout;
        let l = &mut app.doc.as_mut().unwrap().layouts[li];
        l.objects.iter_mut().find(|o| o.id == pb).unwrap().popover = Some(pop);
    }
    let inner = set_var(&app, "$$inner", "\"yes\"");
    add(
        &mut app,
        button("Inner", at(40.0, 10.0, 24.0, 100.0), Some(pop), inner),
    );
    let mut h = browse(app);
    let f = buttons(&h, "NameButton");
    assert_eq!(f.len(), 1);
    click_at(&mut h, f[0]);
    assert_eq!(global(&h, "$$picked"), "Ada");
    let focused = h.state().focus_seen.clone();
    assert!(focused.is_none(), "the field was entered: {focused:?}");
    h.state_mut().objs.popover = Some(pop);
    h.run_steps(2);
    let b = buttons(&h, "Inner");
    assert_eq!(b.len(), 1);
    click_at(&mut h, b[0]);
    assert_eq!(global(&h, "$$inner"), "yes");
}

/// A side menu as a vertical button bar: each segment performs one
/// navigation script with the target layout's name as its parameter, the
/// script going to the layout by name calculation, stored where FileMaker
/// stores it (parameter 5). One segment is a popover button whose popover
/// holds more items. A click goes to the layout; the popover closes with
/// the layout it belongs to.
#[test]
fn issue1_side_menu_button_bar_goes_to_layout_by_name() {
    let (app, _) = menu_app();
    let src = compile(&app, "Get ( ScriptParameter )").0;
    let exec = fmp12::calc::compiled(&src).unwrap();
    let nav = fmstore::scripts::ScriptDef {
        name: "Navigate".into(),
        in_menu: true,
        full_access: false,
        steps: vec![fmstore::scripts::go_to_layout_by_name(
            fmstore::scripts::Calc { source: src, exec },
        )],
    };
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    let mut b = app.doc.as_ref().unwrap().file.bytes().to_vec();
    let sid = fmstore::scripts::create_script(&mut b, &nav, None, who, Default::default()).unwrap();
    let mut app = App::default();
    app.open("Menu".into(), b);
    let index = |app: &App, n: &str| {
        let d = app.doc.as_ref().unwrap();
        d.layouts.iter().position(|l| l.name == n).unwrap()
    };
    let (clients, menu) = (index(&app, "Clients"), index(&app, "Menu"));
    app.layout = clients;
    let go = |app: &App, to: &str| {
        let mut s = Step::new(id::PERFORM_SCRIPT);
        s.params = StepParams::PerformScript {
            script: Some(sid),
            parameter: Some(compile(app, &format!("\"{to}\""))),
        };
        s
    };
    let top = body_top(&app) + 320.0;
    let bar = add(
        &mut app,
        LayoutObject {
            kind: kind::BUTTON_BAR,
            bounds: at(top, 20.0, 60.0, 80.0),
            ..Default::default()
        },
    );
    let item = go(&app, "Menu");
    add(
        &mut app,
        button("Item", at(0.0, 0.0, 30.0, 80.0), Some(bar), item),
    );
    let pb = add(
        &mut app,
        LayoutObject {
            kind: kind::POPOVER_BUTTON,
            bounds: at(30.0, 0.0, 30.0, 80.0),
            text: Some("More".into()),
            parent: Some(bar),
            ..Default::default()
        },
    );
    let pop = add(
        &mut app,
        LayoutObject {
            kind: kind::POPOVER,
            bounds: at(top + 30.0, 110.0, 60.0, 160.0),
            popover: Some(pb),
            ..Default::default()
        },
    );
    {
        let li = app.layout;
        let l = &mut app.doc.as_mut().unwrap().layouts[li];
        l.objects.iter_mut().find(|o| o.id == pb).unwrap().popover = Some(pop);
    }
    let inner = go(&app, "Menu");
    add(
        &mut app,
        button("Inner", at(15.0, 10.0, 24.0, 120.0), Some(pop), inner),
    );
    let mut h = browse(app);
    let seg = buttons(&h, "Item");
    assert_eq!(seg.len(), 1);
    click_at(&mut h, seg[0]);
    assert_eq!(h.state().layout, menu, "the segment went nowhere");
    h.state_mut().layout = clients;
    h.run_steps(2);
    let more = buttons(&h, "More")[0];
    click_at(&mut h, more);
    assert_eq!(h.state().objs.popover, Some(pop));
    let b = buttons(&h, "Inner");
    assert_eq!(b.len(), 1);
    click_at(&mut h, b[0]);
    h.run_steps(2);
    assert_eq!(h.state().layout, menu);
    assert_eq!(h.state().objs.popover, None);
    // Back on the menu's layout, the popover is closed.
    h.state_mut().layout = clients;
    h.run_steps(2);
    assert!(buttons(&h, "Inner").is_empty());
}

/// An icon in relative path data, an arc and a group transform (as
/// FileMaker's and imported icons are written): a square frame and a disc.
const RELATIVE_ICON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24"><g transform="translate(0,24) scale(1,-1)"><path d="m2 2h20v20h-20zm2 2v16h16v-16z"/><path d="M12 7a5 5 0 1 0 0.01 0z"/></g></svg>"#;

/// A side menu stored as FileMaker stores one: the object records in
/// creation order, the stacking order (object list field 1) putting a
/// button bar in front of the full-height background rectangle made
/// before it. Two segments labelled by calculations, going to the Menu
/// layout, and an icon in the file. Returns the file, the layout's id,
/// the bar's id and the icon's number.
fn side_menu_file() -> (Vec<u8>, u32, u64, u32) {
    use fmstore::layouts as fl;
    let (app, _) = menu_app();
    let d = app.doc.as_ref().unwrap();
    let lid = d.layouts[app.layout].id;
    let menu = d.layouts.iter().find(|l| l.name == "Menu").unwrap().id;
    let top = body_top(&app);
    let calc = |s: &str| {
        let source = compile(&app, s).0;
        let exec = fmp12::calc::compiled(&source).unwrap();
        fmstore::scripts::Calc { source, exec }
    };
    let at = |t: f64, l: f64, h: f64, w: f64| fl::Bounds {
        top: t,
        left: l,
        bottom: t + h,
        right: l + w,
    };
    let who = fmp12::save::AUTHOR;
    let st = fmstore::update::Layout::default;
    let mut b = d.file.bytes().to_vec();
    let back = fl::shape_record(at(top, 0.0, 300.0, 90.0), fl::OBJ_RECTANGLE);
    fl::add_object(&mut b, lid, back, fl::Place::Auto, who, st()).unwrap();
    let bar = fl::button_bar_record(at(top + 10.0, 5.0, 120.0, 80.0));
    let bar = fl::add_object(&mut b, lid, bar, fl::Place::Auto, who, st()).unwrap();
    for (i, name) in ["Home", "Sales"].iter().enumerate() {
        let step = fmstore::scripts::go_to_layout(menu);
        let seg = fl::NewObject {
            label: Some(calc(&format!("\"Go \" & \"{name}\""))),
            ..fl::segment_record(at(i as f64 * 60.0, 0.0, 60.0, 80.0), &step)
                .unwrap()
                .into()
        };
        fl::add_object(&mut b, lid, seg, fl::Place::Container(bar), who, st()).unwrap();
    }
    let icon = fmstore::icons::add_icon(&mut b, RELATIVE_ICON, "menu.svg", who, st()).unwrap();
    (b, lid, u64::from(bar), icon)
}

/// The shapes painted last frame, in paint order.
fn painted(h: &Harness<'_, App>) -> Vec<egui::Shape> {
    fn flat(s: &egui::Shape, out: &mut Vec<egui::Shape>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| flat(s, out)),
            s => out.push(s.clone()),
        }
    }
    let mut out = Vec::new();
    for c in &h.output().shapes {
        flat(&c.shape, &mut out);
    }
    out
}

/// Whether an opaque filled rectangle painted after shape `i` covers `r`.
fn covered(shapes: &[egui::Shape], i: usize, r: egui::Rect) -> bool {
    shapes[i + 1..].iter().any(|s| {
        matches!(s, egui::Shape::Rect(b) if b.fill.a() == 255 && b.rect.expand(0.5).contains_rect(r))
    })
}

/// Issue #1: the side menu's segments are drawn over the background
/// rectangle behind them (their label calculations and their icons,
/// relative path data included), and a click on one runs its action.
#[test]
fn side_menu_bar_draws_over_its_background_and_clicks() {
    let (bytes, lid, bar, icon) = side_menu_file();
    let mut app = App::default();
    app.open("Menu".into(), bytes);
    let doc = app.doc.as_mut().unwrap();
    let li = doc.layouts.iter().position(|l| l.id == lid).unwrap();
    app.layout = li;
    // A dark background, and the segments' icons above their labels.
    use fmp12::theme::{NORMAL, SELF, Value, prop, with_local_prop};
    let navy = Value::Color(fmp12::theme::Rgba {
        r: 0.0,
        g: 0.1,
        b: 0.2,
        a: 1.0,
    });
    for o in doc.layouts[li].objects.iter_mut() {
        if o.kind == fmstore::layouts::OBJ_RECTANGLE {
            let fill = Some(&navy);
            o.style_raw = with_local_prop(&o.style_raw, SELF, NORMAL, prop::BACKGROUND_COLOR, fill);
        } else if o.parent == Some(bar) {
            o.icon = Some(fmp12::layouts::Icon {
                picture: icon,
                size: 20,
                position: fmp12::layouts::icon_position::TOP,
            });
        }
    }
    let menu = doc.layouts.iter().position(|l| l.name == "Menu").unwrap();
    let mut h = browse(app);
    let shapes = painted(&h);
    for label in ["Go Home", "Go Sales"] {
        let seg = h.get_by_label(label).rect();
        let i = shapes
            .iter()
            .position(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == label))
            .unwrap_or_else(|| panic!("{label}: no label drawn"));
        assert!(seg.contains_rect(shapes[i].visual_bounding_rect().shrink(1.0)));
        let glyphs = shapes[i].visual_bounding_rect();
        assert!(!covered(&shapes, i, glyphs), "{label}: painted over");
        // The icon: a texture other than the fonts', in the segment.
        let j = shapes
            .iter()
            .position(|s| {
                matches!(s, egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default()
                    && seg.contains_rect(m.calc_bounds()))
            })
            .unwrap_or_else(|| panic!("{label}: no icon drawn"));
        assert!(
            !covered(&shapes, j, shapes[j].visual_bounding_rect()),
            "{label}: icon painted over"
        );
    }
    let at = h.get_by_label("Go Sales").rect().center();
    click_at(&mut h, at);
    h.run_steps(2);
    assert_eq!(h.state().layout, menu, "the segment went nowhere");
}

/// The list's order is saved as the stacking order (object list field 1),
/// which FileMaker draws by; the object records keep their stored order.
#[test]
fn arranged_order_is_saved_as_the_stacking_order() {
    let (bytes, lid, _, _) = side_menu_file();
    let records = |b: &[u8]| -> Vec<u32> {
        let o = fmstore::layouts::read_objects(b, lid).unwrap();
        o.objects.iter().map(|o| o.id).collect()
    };
    let mut app = App::default();
    app.open("Menu".into(), bytes.clone());
    let li = app
        .doc
        .as_ref()
        .unwrap()
        .layouts
        .iter()
        .position(|l| l.id == lid)
        .unwrap();
    let order = |app: &App| -> Vec<u64> {
        let l = &app.doc.as_ref().unwrap().layouts[li];
        l.objects.iter().map(|o| o.id).collect()
    };
    // Read front to back: the segments, the bar, the rectangle behind.
    let rect = *order(&app).last().unwrap();
    // Arrange › Bring to Front on the rectangle (the shown layouts and
    // the database's, which a save writes).
    let doc = app.doc.as_mut().unwrap();
    let id = doc.layouts[li].id;
    let db = doc.db.layouts.iter_mut().find(|l| l.id == id).unwrap();
    for objs in [&mut doc.layouts[li].objects, &mut db.objects] {
        let r = objs.pop().unwrap();
        objs.insert(0, r);
    }
    let saved = crate::saved_bytes(app.doc.as_ref().unwrap(), None).unwrap();
    assert_eq!(records(&saved), records(&bytes));
    let mut back = App::default();
    back.open("Menu".into(), saved);
    assert_eq!(order(&back)[0], rect);
    assert_eq!(order(&back), order(&app));
}

/// A panel stored as FileMaker stores one: its background rectangle
/// recorded before the button on it, both listed in the container's
/// field 6 back to front (rectangle first). Returns the file, the
/// layout's id and the Menu layout's id.
fn panel_file() -> (Vec<u8>, u32, u32) {
    use fmstore::layouts as fl;
    let (app, _) = menu_app();
    let d = app.doc.as_ref().unwrap();
    let lid = d.layouts[app.layout].id;
    let menu = d.layouts.iter().find(|l| l.name == "Menu").unwrap().id;
    let top = body_top(&app);
    let at = |t: f64, l: f64, h: f64, w: f64| fl::Bounds {
        top: t,
        left: l,
        bottom: t + h,
        right: l + w,
    };
    let who = fmp12::save::AUTHOR;
    let st = fmstore::update::Layout::default;
    let mut b = d.file.bytes().to_vec();
    let tabs = fl::tab_control_record(at(top + 10.0, 400.0, 200.0, 300.0));
    let tabs = fl::add_object(&mut b, lid, tabs, fl::Place::Auto, who, st()).unwrap();
    let panel = fl::tab_panel_record(at(0.0, 0.0, 200.0, 300.0), 0, 80);
    let panel = fl::add_object(&mut b, lid, panel, fl::Place::Container(tabs), who, st()).unwrap();
    let back = fl::shape_record(at(30.0, 0.0, 170.0, 300.0), fl::OBJ_RECTANGLE);
    fl::add_object(&mut b, lid, back, fl::Place::Container(panel), who, st()).unwrap();
    let step = fmstore::scripts::go_to_layout(menu);
    let go = fl::button_record(at(60.0, 20.0, 30.0, 120.0), &step, Some("Header")).unwrap();
    fl::add_object(&mut b, lid, go, fl::Place::Container(panel), who, st()).unwrap();
    (b, lid, menu)
}

/// Issue #1: in a container, the objects listed later in its contents
/// list (field 6) are in front: a button on a panel's opaque background
/// rectangle is drawn over it and takes the click.
#[test]
fn container_contents_stack_by_their_list() {
    let (bytes, lid, menu) = panel_file();
    let mut app = App::default();
    app.open("Menu".into(), bytes);
    let doc = app.doc.as_mut().unwrap();
    let li = doc.layouts.iter().position(|l| l.id == lid).unwrap();
    app.layout = li;
    use fmp12::theme::{NORMAL, SELF, Value, prop, with_local_prop};
    let white = Value::Color(fmp12::theme::Rgba {
        r: 1.0,
        g: 1.0,
        b: 1.0,
        a: 1.0,
    });
    let l = &mut doc.layouts[li];
    for o in l.objects.iter_mut() {
        if o.kind == fmstore::layouts::OBJ_RECTANGLE {
            let fill = Some(&white);
            o.style_raw = with_local_prop(&o.style_raw, SELF, NORMAL, prop::BACKGROUND_COLOR, fill);
        }
    }
    // Read front to back: the button before the rectangle.
    let at = |k: u64| l.objects.iter().position(|o| o.kind == k).unwrap();
    assert!(at(kind::BUTTON) < at(fmstore::layouts::OBJ_RECTANGLE));
    let menu = doc.layouts.iter().position(|l| l.id == menu).unwrap();
    let mut h = browse(app);
    let shapes = painted(&h);
    let i = shapes
        .iter()
        .position(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "Header"))
        .expect("no label drawn");
    let glyphs = shapes[i].visual_bounding_rect();
    assert!(!covered(&shapes, i, glyphs), "the button is painted over");
    let b = buttons(&h, "Header");
    assert_eq!(b.len(), 1);
    click_at(&mut h, b[0]);
    h.run_steps(2);
    assert_eq!(h.state().layout, menu, "the button went nowhere");
}

/// A portal on the layout's own occurrence (a master-detail list) shows
/// every record of the found set, one per row; a click on a row makes its
/// record the current one.
#[test]
fn portal_on_own_occurrence_lists_found_set() {
    let (mut app, _) = menu_app();
    let doc = app.doc.as_mut().unwrap();
    let l = &doc.layouts[app.layout];
    let cto = (l.table_occurrence & 0xFFF) as u32;
    let c = doc.db.table_of(cto).unwrap().id;
    let name = doc.db.table(c).unwrap().field_by_name("Name").unwrap().id;
    for n in ["Bob", "Cy"] {
        let r = doc.db.new_record(c).unwrap();
        doc.db.set_values(c, r, &[(name, n.into())]);
    }
    let top = body_top(&app) + 200.0;
    let p = add(
        &mut app,
        LayoutObject {
            kind: kind::PORTAL,
            bounds: at(top, 20.0, 120.0, 300.0),
            portal: Some((cto as u64, 4, 1)),
            ..Default::default()
        },
    );
    add(
        &mut app,
        LayoutObject {
            kind: kind::FIELD,
            bounds: at(4.0, 10.0, 20.0, 120.0),
            field: Some((cto as u64, name as u64, 1)),
            parent: Some(p),
            ..Default::default()
        },
    );
    let mut h = browse(app);
    let shapes = painted(&h);
    let row = |n: &str| {
        shapes
            .iter()
            .find(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == n))
            .unwrap_or_else(|| panic!("{n}: no row drawn"))
            .visual_bounding_rect()
    };
    let ys: Vec<f32> = ["Ada", "Bob", "Cy"]
        .iter()
        .map(|n| row(n).center().y)
        .collect();
    assert!(ys[0] < ys[1] && ys[1] < ys[2], "rows out of order: {ys:?}");
    assert!(ys[0] > top as f32, "the rows are not in the portal");
    // A click in row 3, right of its field.
    let at = egui::pos2(row("Cy").right() + 150.0, ys[2]);
    click_at(&mut h, at);
    h.run_steps(2);
    let current = |h: &mut Harness<'_, App>| {
        let st = h.state_mut();
        let r = st.current_record().unwrap();
        st.doc.as_ref().unwrap().db.value(c, r, name).to_text()
    };
    assert_eq!(current(&mut h), "Cy");
    // A click into row 2's field enters it and makes Bob current.
    click_at(&mut h, row("Bob").center());
    h.run_steps(2);
    assert!(
        h.ctx.memory(|m| m.focused()).is_some(),
        "the field is not entered"
    );
    assert_eq!(current(&mut h), "Bob");
    // Ctrl+Down with the row's field still entered moves on.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::ArrowDown);
    h.run_steps(2);
    assert_eq!(
        current(&mut h),
        "Cy",
        "the entered row undid the navigation"
    );
}

/// A Top Navigation part stays at the window's top while the body
/// scrolls: its button is where it was.
#[test]
fn top_navigation_stays_while_body_scrolls() {
    let (mut app, _) = menu_app();
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    let mut body = l.parts.iter().find(|p| p.kind == 4).unwrap().clone();
    let mut nav = body.clone();
    (nav.id, nav.kind, nav.top, nav.height) = (0, fmp12::layouts::part::TOP_NAVIGATION, 0.0, 60.0);
    (body.top, body.height) = (60.0, 3000.0);
    l.parts = vec![nav, body];
    l.objects.clear();
    let beep = Step::new(id::BEEP);
    add(
        &mut app,
        button("Nav", at(10.0, 20.0, 30.0, 120.0), None, beep.clone()),
    );
    add(
        &mut app,
        button("Deep", at(1500.0, 20.0, 30.0, 120.0), None, beep),
    );
    let mut h = browse(app);
    let origin = |h: &Harness<'_, App>| -> egui::Pos2 {
        h.ctx
            .data(|d| d.get_temp(egui::Id::NULL.with("bc_browse_origin")))
            .unwrap()
    };
    let (o0, nav0) = (origin(&h), buttons(&h, "Nav")[0]);
    h.event(egui::Event::PointerMoved(egui::pos2(500.0, 500.0)));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -600.0),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Wheel,
        modifiers: egui::Modifiers::NONE,
    });
    h.run_steps(6);
    assert!(origin(&h).y < o0.y - 100.0, "the body did not scroll");
    assert_eq!(
        buttons(&h, "Nav"),
        vec![nav0],
        "the navigation part scrolled"
    );
}

/// Protocol-buffer length-delimited field `f` holding `b`.
fn pb(f: u8, b: &[u8]) -> Vec<u8> {
    let mut out = vec![f << 3 | 2];
    let mut n = b.len();
    while n >= 0x80 {
        out.push((n as u8 & 0x7F) | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
    out.extend_from_slice(b);
    out
}

const NAVY: fmp12::theme::Rgba = fmp12::theme::Rgba {
    r: 0.0,
    g: 0.1,
    b: 0.2,
    a: 1.0,
};
const WHITE: fmp12::theme::Rgba = fmp12::theme::Rgba {
    r: 1.0,
    g: 1.0,
    b: 1.0,
    a: 1.0,
};
const RED: fmp12::theme::Rgba = fmp12::theme::Rgba {
    r: 1.0,
    g: 0.0,
    b: 0.0,
    a: 1.0,
};

/// A popover (navy, "Show title bar" cleared) opened by a popover button,
/// holding a button with an icon left of its label "Go Sales", styled by
/// the layout's own named style "FM-POP" (white text, 1 pt red borders)
/// among enough other styles that the layout stores them as a long value
/// (`[L].[33]`). Built, saved by BaseCraft and opened again. Returns the
/// app on that layout and the popover's id.
fn popover_app() -> (App, u64) {
    use fmp12::theme::{NORMAL, SELF, Value, local_rules, prop, with_local_prop, with_style_name};
    use fmstore::layouts as fl;
    let (app, _) = menu_app();
    let d = app.doc.as_ref().unwrap();
    let lid = d.layouts[app.layout].id;
    let menu = d.layouts.iter().find(|l| l.name == "Menu").unwrap().id;
    let top = body_top(&app);
    let at = |t: f64, l: f64, h: f64, w: f64| fl::Bounds {
        top: t,
        left: l,
        bottom: t + h,
        right: l + w,
    };
    let who = fmp12::save::AUTHOR;
    let st = fmstore::update::Layout::default;
    let mut b = d.file.bytes().to_vec();
    let place = (
        at(top + 10.0, 10.0, 40.0, 40.0),
        at(top + 10.0, 60.0, 60.0, 180.0),
    );
    let (_, pop) = fl::add_popover(&mut b, lid, place, None, fl::Place::Auto, who, st()).unwrap();
    let step = fmstore::scripts::go_to_layout(menu);
    let go = fl::button_record(at(15.0, 10.0, 30.0, 150.0), &step, Some("Go Sales")).unwrap();
    let go = fl::add_object(&mut b, lid, go, fl::Place::Container(pop), who, st()).unwrap();
    let icon = fmstore::icons::add_icon(&mut b, RELATIVE_ICON, "menu.svg", who, st()).unwrap();
    // The named style's rules: white text, red borders, no fill.
    let mut s = Vec::new();
    s = with_local_prop(&s, SELF, NORMAL, prop::COLOR, Some(&Value::Color(WHITE)));
    for i in 0..4 {
        let w = Value::Length(fmp12::theme::Length {
            value: 1.0,
            unit: fmp12::theme::Unit::Pt,
        });
        s = with_local_prop(&s, SELF, NORMAL, prop::BORDER_WIDTH + i, Some(&w));
        let c = Value::Color(RED);
        s = with_local_prop(&s, SELF, NORMAL, prop::BORDER_COLOR + i, Some(&c));
    }
    // Hovered: navy text on white.
    let hover = crate::look::HOVER;
    s = with_local_prop(&s, SELF, hover, prop::COLOR, Some(&Value::Color(NAVY)));
    let fill = Value::Color(WHITE);
    s = with_local_prop(&s, SELF, hover, prop::BACKGROUND_COLOR, Some(&fill));
    let rules = local_rules(&s).unwrap();
    let named = |name: &str| {
        pb(
            2,
            &[pb(1, name.as_bytes()), pb(2, &rules), vec![3 << 3, 80]].concat(),
        )
    };
    let mut styles: Vec<u8> = (0..30).flat_map(|i| named(&format!("FM-PAD{i}"))).collect();
    styles.extend(named("FM-POP"));
    assert!(styles.len() > 1000, "short enough to be stored inline");
    let mut app = App::default();
    app.open("Menu".into(), b);
    let doc = app.doc.as_mut().unwrap();
    let li = doc.layouts.iter().position(|l| l.id == lid).unwrap();
    let db = doc.db.layouts.iter_mut().find(|l| l.id == lid).unwrap();
    for l in [&mut doc.layouts[li], db] {
        l.styles_raw = styles.clone();
        for o in l.objects.iter_mut() {
            if o.id == u64::from(pop) {
                o.flags |= fmp12::layouts::popover::NO_TITLE_BAR;
                let fill = Some(&Value::Color(NAVY));
                o.style_raw =
                    with_local_prop(&o.style_raw, SELF, NORMAL, prop::BACKGROUND_COLOR, fill);
            } else if o.id == u64::from(go) {
                o.style_raw = with_style_name(&o.style_raw, "FM-POP", "pop");
                o.icon = Some(fmp12::layouts::Icon {
                    picture: icon,
                    size: 16,
                    position: fmp12::layouts::icon_position::LEFT,
                });
            }
        }
    }
    let saved = crate::saved_bytes(app.doc.as_ref().unwrap(), None).unwrap();
    let mut app = App::default();
    app.open("Menu".into(), saved);
    let doc = app.doc.as_ref().unwrap();
    app.layout = doc.layouts.iter().position(|l| l.id == lid).unwrap();
    assert_eq!(
        doc.layouts[app.layout].styles_raw, styles,
        "the layout's styles"
    );
    (app, u64::from(pop))
}

/// Opens the popover through its button: the shapes painted then.
fn open_popover(app: App) -> (Harness<'static, App>, Vec<egui::Shape>) {
    let mut h = browse(app);
    let pb = h.state().doc.as_ref().unwrap().layouts[h.state().layout]
        .objects
        .iter()
        .find(|o| o.kind == kind::POPOVER_BUTTON)
        .map(|o| o.bounds.right - o.bounds.left)
        .unwrap();
    // The button's label is empty: find it by the popover's rectangle.
    let at = h
        .query_all_by_role(egui::accesskit::Role::Button)
        .map(|n| n.rect())
        .find(|r| (r.width() - pb as f32).abs() < 1.0)
        .expect("no popover button")
        .center();
    click_at(&mut h, at);
    h.run_steps(2);
    assert!(h.state().objs.popover.is_some(), "the popover did not open");
    let shapes = painted(&h);
    (h, shapes)
}

fn stroke_color(s: &egui::Shape) -> Option<Color32> {
    match s {
        egui::Shape::Rect(r) if r.stroke.width > 0.0 => Some(r.stroke.color),
        egui::Shape::LineSegment { stroke, .. } => Some(stroke.color),
        egui::Shape::Path(p) if p.stroke.width > 0.0 => match p.stroke.color {
            egui::epaint::ColorMode::Solid(c) => Some(c),
            _ => None,
        },
        _ => None,
    }
}

/// Issue #1: a popover's button shows its icon, its label (in its named
/// style's colour, the style kept in the layout's long value) and its
/// border, all over the popover's fill; with "Show title bar" cleared
/// no title bar covers it.
#[test]
fn popover_buttons_draw_icon_label_and_border() {
    let (app, _) = popover_app();
    let (h, shapes) = open_popover(app);
    let fill = shapes
        .iter()
        .position(|s| matches!(s, egui::Shape::Rect(r) if r.fill == crate::look::color(NAVY)))
        .expect("no popover fill");
    let button = h.get_by_label("Go Sales").rect();
    let i = shapes
        .iter()
        .position(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "Go Sales"))
        .expect("no label drawn");
    assert!(i > fill, "the label is under the popover");
    let glyphs = shapes[i].visual_bounding_rect();
    assert!(button.contains_rect(glyphs.shrink(1.0)));
    assert!(!covered(&shapes, i, glyphs), "the label is painted over");
    let egui::Shape::Text(t) = &shapes[i] else {
        unreachable!()
    };
    assert_eq!(
        t.fallback_color,
        Color32::WHITE,
        "the named style's text colour"
    );
    let icon = shapes
        .iter()
        .position(|s| {
            matches!(s, egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default()
                && button.contains_rect(m.calc_bounds()))
        })
        .expect("no icon drawn");
    assert!(icon > fill, "the icon is under the popover");
    assert!(
        shapes[icon].visual_bounding_rect().max.x <= glyphs.min.x,
        "the icon is left of the label"
    );
    let red = crate::look::color(RED);
    assert!(
        shapes[fill..].iter().any(|s| stroke_color(s) == Some(red)),
        "no border drawn"
    );
    assert!(
        !shapes
            .iter()
            .any(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "Popover")),
        "a hidden title bar was drawn"
    );
}

/// Issue #1: under the pointer, a button takes its named style's hover
/// text and fill colours.
#[test]
fn popover_buttons_take_their_hover_look() {
    let (app, _) = popover_app();
    let (mut h, _) = open_popover(app);
    let button = h.get_by_label("Go Sales").rect();
    h.event(egui::Event::PointerMoved(button.center()));
    h.run_steps(2);
    let shapes = painted(&h);
    let label = shapes
        .iter()
        .find_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == "Go Sales" => Some(t.fallback_color),
            _ => None,
        })
        .expect("no label drawn");
    assert_eq!(label, crate::look::color(NAVY), "the hover text colour");
    assert!(
        shapes.iter().any(|s| matches!(s, egui::Shape::Rect(r)
            if r.fill == Color32::WHITE && r.rect.expand(0.5).contains_rect(button.shrink(1.0)))),
        "no hover fill"
    );
}

/// Issue #1: a one-word label wider than its button's text box but not
/// than the box inside its border runs into the padding (CSS: a word is
/// not broken): "Id" is drawn whole, not cut to "I".
#[test]
fn narrow_button_keeps_its_short_label_whole() {
    let (mut app, _) = menu_app();
    let top = body_top(&app) + 200.0;
    let step = set_var(&app, "$$x", "1");
    add(
        &mut app,
        button("Id", at(top, 20.0, 20.0, 18.0), None, step),
    );
    let h = browse(app);
    let button = h.get_by_label("Id").rect();
    let texts: Vec<_> = painted(&h)
        .into_iter()
        .filter_map(|s| match s {
            egui::Shape::Text(t) if button.intersects(t.visual_bounding_rect()) => {
                Some(t.galley.text().to_string())
            }
            _ => None,
        })
        .collect();
    assert!(texts.iter().any(|t| t == "Id"), "{texts:?}");
}

/// Under the pointer, a button keeps its conditional fill over its named
/// style's hover fill.
#[test]
fn hovered_buttons_keep_their_conditional_fill() {
    use fmp12::layouts::{Condition, MASK_FILL, MASK_ON, op};
    use fmp12::theme::{NORMAL, SELF, Value, prop, with_local_prop};
    let (mut app, _) = popover_app();
    let doc = app.doc.as_mut().unwrap();
    let names = fmp12::calc::FileNames::load(&doc.file).unwrap();
    let k = Condition {
        op: op::FORMULA,
        calc: Some(fmp12::calc::compile("1", 0, &names).unwrap().tokens),
        ..Default::default()
    };
    let fill = Some(&Value::Color(RED));
    let style = with_local_prop(&[], SELF, NORMAL, prop::BACKGROUND_COLOR, fill);
    let k = Condition {
        format: k.with_style(&style, MASK_ON | MASK_FILL),
        ..k
    };
    let lid = doc.layouts[app.layout].id;
    let db = doc.db.layouts.iter_mut().find(|l| l.id == lid).unwrap();
    for l in [&mut doc.layouts[app.layout], db] {
        for o in l.objects.iter_mut().filter(|o| o.kind == kind::BUTTON) {
            o.conditions = vec![k.clone()];
        }
    }
    let (mut h, _) = open_popover(app);
    let button = h.get_by_label("Go Sales").rect();
    h.event(egui::Event::PointerMoved(button.center()));
    h.run_steps(2);
    let fill = |c| {
        painted(&h).iter().any(|s| {
            matches!(s, egui::Shape::Rect(r)
            if r.fill == c && (r.rect.min - button.min).length() < 2.0
                && (r.rect.max - button.max).length() < 2.0)
        })
    };
    assert!(fill(crate::look::color(RED)), "no conditional fill");
    assert!(!fill(Color32::WHITE), "the hover fill covers it");
}

/// The popover's title bar follows its "Show title bar" flag (18.1 bit 2),
/// not whether it has a title.
#[test]
fn popover_title_bar_follows_its_flag() {
    let (mut app, pop) = popover_app();
    let li = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[li];
    let p = l.objects.iter_mut().find(|o| o.id == pop).unwrap();
    assert!(p.label.is_some(), "the title is kept");
    p.flags &= !fmp12::layouts::popover::NO_TITLE_BAR;
    let (_, shapes) = open_popover(app);
    assert!(
        shapes
            .iter()
            .any(|s| matches!(s, egui::Shape::Text(t) if t.galley.text() == "Popover")),
        "no title bar"
    );
}

/// Issue #1: a single button whose own step is Go to Layout by name
/// calculation (parameter 5, as FileMaker stores it), written to the file
/// and opened again, goes to that layout when clicked in Browse mode.
#[test]
fn issue1_button_goes_to_layout_by_name() {
    use fmstore::layouts as fl;
    let (app, _) = menu_app();
    let d = app.doc.as_ref().unwrap();
    let lid = d.layouts[app.layout].id;
    let top = body_top(&app);
    let source = compile(&app, "\"Me\" & \"nu\"").0;
    let exec = fmp12::calc::compiled(&source).unwrap();
    let step = fmstore::scripts::go_to_layout_by_name(fmstore::scripts::Calc { source, exec });
    let b = fl::Bounds {
        top: top + 20.0,
        left: 20.0,
        bottom: top + 50.0,
        right: 140.0,
    };
    let go = fl::button_record(b, &step, Some("Go Menu")).unwrap();
    let mut bytes = d.file.bytes().to_vec();
    let who = fmp12::save::AUTHOR;
    fl::add_object(
        &mut bytes,
        lid,
        go,
        fl::Place::Auto,
        who,
        Default::default(),
    )
    .unwrap();
    let mut app = App::default();
    app.open("Menu".into(), bytes);
    let doc = app.doc.as_ref().unwrap();
    app.layout = doc.layouts.iter().position(|l| l.id == lid).unwrap();
    let menu = doc.layouts.iter().position(|l| l.name == "Menu").unwrap();
    let mut h = browse(app);
    let at = buttons(&h, "Go Menu");
    assert_eq!(at.len(), 1);
    click_at(&mut h, at[0]);
    h.run_steps(2);
    assert_eq!(h.state().layout, menu, "the button went nowhere");
}

/// Label of each Menu record, in creation order.
fn labels(h: &Harness<'_, App>, mto: u32) -> Vec<String> {
    let db = &h.state().doc.as_ref().unwrap().db;
    let t = db.table_of(mto).unwrap();
    let f = t.field_by_name("Label").unwrap().id;
    (0..t.records.len())
        .map(|r| db.value(t.id, r, f).to_text())
        .collect()
}

/// Set Field [ Menu::Label ; `value` ].
fn set_label(app: &App, mto: u32, value: &str) -> Step {
    let db = &app.doc.as_ref().unwrap().db;
    let label = db.table_of(mto).unwrap().field_by_name("Label").unwrap().id;
    let mut s = Step::new(id::SET_FIELD);
    s.params = StepParams::SetField {
        field: Some(fmp12::scripts::FieldRef {
            to: mto,
            field: label,
            repetition: 1,
        }),
        value: Some(compile(app, value)),
        repetition: None,
    };
    s
}

/// Set Field from a button in portal row 2 writes the record its
/// calculation reads, not the first related one.
#[test]
fn portal_row_button_sets_its_own_record() {
    let (mut app, mto) = menu_app();
    let steps = vec![set_label(&app, mto, "Menu::Label & \"!\"")];
    let set = script(&mut app, 900, steps);
    let p = portal(&mut app, mto);
    let b = button("Set", at(4.0, 10.0, 20.0, 100.0), Some(p), set);
    add(&mut app, b);
    let mut h = browse(app);
    let rows = buttons(&h, "Set");
    click_at(&mut h, rows[1]);
    assert_eq!(labels(&h, mto), ["Home", "Sales!", "Stock"]);
}

/// Two portals on one occurrence, the second filtered to « Stock »: a
/// click in its only row makes that portal's row 1 active, for reads,
/// Delete Portal Row and the menu's « deletion allowed » check.
#[test]
fn two_portals_on_one_occurrence() {
    let (mut app, mto) = menu_app();
    portal(&mut app, mto);
    let p = portal(&mut app, mto);
    let filter = compile(&app, "Menu::Label = \"Stock\"").0;
    let li = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[li];
    use fmp12::layouts::portal_flags as pf;
    // The first portal allows deletion, the second does not.
    let first = l.objects.iter_mut().rev().nth(1).unwrap();
    first.portal_flags = pf::NEW | pf::ALLOW_DELETE;
    let o = l.objects.iter_mut().find(|o| o.id == p).unwrap();
    o.bounds.top += 100.0;
    o.bounds.bottom += 100.0;
    o.portal_flags = pf::NEW | pf::FILTER;
    o.portal_filter = Some(filter);
    let mut del = Step::new(104);
    del.options = fmp12::scripts::opt::NO_DIALOG;
    let steps = vec![
        set_var(&app, "$$row", "Get ( ActivePortalRowNumber )"),
        set_var(&app, "$$picked", "Menu::Label"),
        del,
    ];
    let pick = script(&mut app, 900, steps);
    let b = button("Pick", at(4.0, 10.0, 20.0, 100.0), Some(p), pick);
    add(&mut app, b);
    // Scripts read the database's copy.
    let doc = app.doc.as_mut().unwrap();
    let l = doc.layouts[li].clone();
    let db = doc.db.layouts.iter_mut().find(|x| x.id == l.id).unwrap();
    *db = l;
    let mut h = browse(app);
    let rows = buttons(&h, "Pick");
    assert_eq!(rows.len(), 1);
    // Beside the button: the row is selected, in a portal that locks it.
    click_at(&mut h, rows[0] + egui::vec2(120.0, 0.0));
    assert!(h.state().m8.portal_row.is_some());
    assert!(h.state().portal_row_locked());
    click_at(&mut h, rows[0]);
    assert_eq!(global(&h, "$$row"), "1");
    assert_eq!(global(&h, "$$picked"), "Stock");
    assert_eq!(labels(&h, mto), ["Home", "Sales"]);
}

/// GAPS C10: the field clicked in portal row 2 makes the row active, for
/// its OnObjectEnter script and for a script run later.
#[test]
fn clicked_portal_field_row_number() {
    let (mut app, mto) = menu_app();
    let label = {
        let db = &app.doc.as_ref().unwrap().db;
        db.table_of(mto).unwrap().field_by_name("Label").unwrap().id
    };
    let p = portal(&mut app, mto);
    let f = LayoutObject {
        kind: kind::FIELD,
        bounds: at(4.0, 10.0, 20.0, 100.0),
        parent: Some(p),
        field: Some((mto as u64, label as u64, 1)),
        ..Default::default()
    };
    let f = add(&mut app, f);
    let enter = vec![
        set_var(&app, "$$enter", "Get ( ActivePortalRowNumber )"),
        set_var(&app, "$$entered", "Menu::Label"),
    ];
    script(&mut app, 900, enter);
    let lid = app.doc.as_ref().unwrap().layouts[app.layout].id;
    let trigger = fmp12::triggers::Trigger {
        event: fmp12::triggers::event::OBJECT_ENTER,
        script: 900,
        modes: fmp12::triggers::mode::BROWSE,
        parameter: None,
    };
    let d = app.doc.as_mut().unwrap();
    d.triggers.objects.insert((lid, f), vec![trigger]);
    let later = vec![set_var(&app, "$$row", "Get ( ActivePortalRowNumber )")];
    script(&mut app, 901, later);
    let mut h = browse(app);
    let mut inputs: Vec<egui::Pos2> = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .map(|n| n.rect().center())
        .collect();
    inputs.sort_by(|a, b| a.y.total_cmp(&b.y));
    let row2 = inputs[inputs.len() - 2];
    click_at(&mut h, row2);
    assert_eq!(global(&h, "$$enter"), "2");
    assert_eq!(global(&h, "$$entered"), "Sales");
    let mut run = Step::new(id::PERFORM_SCRIPT);
    run.params = StepParams::PerformScript {
        script: Some(901),
        parameter: None,
    };
    h.state_mut().pending_step = Some(run);
    h.run_steps(3);
    assert_eq!(global(&h, "$$row"), "2");
}

/// Copies the shown layout to the database's, which scripts read.
fn sync_layout(app: &mut App) {
    let doc = app.doc.as_mut().unwrap();
    let l = doc.layouts[app.layout].clone();
    let db = doc.db.layouts.iter_mut().find(|x| x.id == l.id).unwrap();
    *db = l;
}

/// Two portals show the same records in opposite orders: a field entered
/// in the first makes its own portal's row active, not the row of the
/// portal drawn last, for the deletion check and Delete Portal Row.
#[test]
fn focused_field_names_its_own_portal() {
    use fmp12::layouts::portal_flags as pf;
    let (mut app, mto) = menu_app();
    let label = {
        let db = &app.doc.as_ref().unwrap().db;
        db.table_of(mto).unwrap().field_by_name("Label").unwrap().id
    };
    // The first of the list is drawn last.
    let b = portal(&mut app, mto);
    let a = portal(&mut app, mto);
    let f = LayoutObject {
        kind: kind::FIELD,
        bounds: at(4.0, 10.0, 20.0, 100.0),
        parent: Some(a),
        field: Some((mto as u64, label as u64, 1)),
        ..Default::default()
    };
    add(&mut app, f);
    let li = app.layout;
    for o in &mut app.doc.as_mut().unwrap().layouts[li].objects {
        if o.id == a {
            o.portal_flags = pf::NEW;
        } else if o.id == b {
            o.portal_flags = pf::NEW | pf::ALLOW_DELETE;
            o.bounds.top += 100.0;
            o.bounds.bottom += 100.0;
            o.portal_sort = vec![fmp12::graph::SortKey {
                to: mto,
                field: label,
                descending: true,
            }];
        }
    }
    sync_layout(&mut app);
    let mut del = Step::new(104);
    del.options = fmp12::scripts::opt::NO_DIALOG;
    let del = script(&mut app, 900, vec![del]);
    let mut h = browse(app);
    let mut inputs: Vec<egui::Pos2> = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .map(|n| n.rect().center())
        .collect();
    inputs.sort_by(|a, b| a.y.total_cmp(&b.y));
    // The portal's three rows come last: its first one, Home.
    let row1 = inputs[inputs.len() - 3];
    click_at(&mut h, row1);
    assert_eq!(h.state().m8.portal_row.map(|p| p.3), Some(a));
    assert!(h.state().portal_row_locked());
    h.state_mut().pending_step = Some(del);
    h.run_steps(3);
    assert_eq!(labels(&h, mto), ["Sales", "Stock"]);
}

/// A script's portal row outlives a dialog even in a portal not drawn (a
/// back tab panel): Next goes on from it.
#[test]
fn script_row_of_a_hidden_portal_outlives_a_dialog() {
    let (mut app, mto) = menu_app();
    let top = body_top(&app) + 200.0;
    let tabs = LayoutObject {
        kind: 11,
        bounds: at(top, 10.0, 150.0, 400.0),
        ..Default::default()
    };
    let tabs = add(&mut app, tabs);
    let panel = |parent| LayoutObject {
        kind: 12,
        parent: Some(parent),
        bounds: at(20.0, 0.0, 130.0, 400.0),
        ..Default::default()
    };
    add(&mut app, panel(tabs));
    let back = add(&mut app, panel(tabs));
    let p = portal(&mut app, mto);
    let li = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[li];
    l.objects.iter_mut().find(|o| o.id == p).unwrap().parent = Some(back);
    sync_layout(&mut app);
    let mut next = Step::new(id::GO_TO_PORTAL_ROW);
    next.arg = 4;
    let mut dialog = Step::new(id::SHOW_CUSTOM_DIALOG);
    dialog.params = StepParams::ShowCustomDialog {
        title: None,
        message: Some(compile(&app, "\"Next?\"")),
        buttons: vec![fmp12::scripts::DialogButton {
            label: Some(compile(&app, "\"Go on\"")),
            commit: true,
        }],
        inputs: Default::default(),
    };
    let row = set_var(&app, "$$row", "Get ( ActivePortalRowNumber )");
    let steps = vec![next.clone(), dialog, next, row];
    let run = script(&mut app, 900, steps);
    let mut h = browse(app);
    h.state_mut().pending_step = Some(run);
    h.run_steps(3);
    assert!(h.state().active.is_some(), "the dialog waits");
    h.get_by_label("Go on").click();
    h.run_steps(3);
    assert_eq!(global(&h, "$$row"), "2");
    // Not drawn, the row goes once the script has ended.
    assert_eq!(h.state().m8.portal_row, None);
}
