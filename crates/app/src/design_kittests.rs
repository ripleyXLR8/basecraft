//! Layout mode's charts, button icons and themes driven through
//! `egui_kittest` (CHT-01/02, LAY-10, LAY-04, ADD-02), written through
//! `fmstore` and read back.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use fmstore::undo::Action;

use super::*;
use crate::ui_tests::{harness_for, shop_app, shot};

fn designer<'a>(h: &'a Harness<'_, App>) -> &'a design::Designer {
    h.state().designer.as_ref().unwrap()
}

/// Layout mode on the Invoices layout of [`shop_app`].
fn layout_mode() -> Harness<'static, App> {
    layout_mode_in(harness_for(shop_app()))
}

/// [`layout_mode`] in `h`.
fn layout_mode_in(mut h: Harness<'static, App>) -> Harness<'static, App> {
    h.run_steps(3);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    h
}

/// A mouse drag on the layout canvas, from and to layout coordinates.
fn drag_canvas(h: &mut Harness<'_, App>, from: (f32, f32), to: (f32, f32)) {
    let o = designer(h).canvas_origin;
    let (a, b) = (o + egui::vec2(from.0, from.1), o + egui::vec2(to.0, to.1));
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.event(egui::Event::PointerMoved(a));
    h.run_steps(1);
    h.event(button(a, true));
    h.run_steps(1);
    for i in 1..=4 {
        h.event(egui::Event::PointerMoved(a + (b - a) * (i as f32 / 4.0)));
        h.run_steps(1);
    }
    h.event(button(b, false));
    h.run_steps(2);
}

fn type_at(h: &mut Harness<'_, App>, at: egui::Pos2, text: &str) {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.event(egui::Event::PointerMoved(at));
    h.event(button(true));
    h.event(button(false));
    h.run_steps(2);
    h.event(egui::Event::Text(text.into()));
    h.run_steps(2);
}

/// Chart Setup's type list: picks `kind`.
fn pick_kind(h: &mut Harness<'_, App>, from: &'static str, kind: &'static str) {
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some(tr(from)))
        .unwrap()
        .click();
    h.run_steps(2);
    h.get_by_label(tr(kind)).click();
    h.run_steps(2);
}

/// The Chart tool, Chart Setup (type, title, series), OK (« Nouveau »),
/// Chart Setup again to change the type (« Formatage »), then File ›
/// Save's bytes: `fmstore::charts::read_chart` gives the chart back.
#[test]
fn chart_created_retyped_and_saved() {
    let mut h = layout_mode();
    h.get_by_label(tr("Chart tool")).click();
    h.run_steps(2);
    drag_canvas(&mut h, (20.0, 140.0), (380.0, 380.0));
    h.run_steps(4);
    shot(&mut h, "cht_setup_new");
    pick_kind(&mut h, "Column", "Bar");
    // The title and the Y data (series 1), by their names (VIS-48).
    let fr = crate::i18n::french();
    let input = |h: &Harness<'_, App>, en: &str, f: &str| {
        let name = if fr { f } else { en };
        h.get_all_by_role(egui::accesskit::Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some(name))
            .unwrap()
            .rect()
            .center()
    };
    let at = input(&h, "Chart title", "Titre du graphique");
    type_at(&mut h, at, "\"Sizes\"");
    let at = input(&h, "Y-axis data", "Données de l’axe Y");
    type_at(&mut h, at, "1");
    let done = if fr { "Fin" } else { "Done" };
    h.get_by_label(done).click();
    h.run_steps(3);
    let chart = |h: &Harness<'_, App>| {
        let o = designer(h)
            .layout
            .objects
            .iter()
            .find(|o| o.chart.is_some());
        o.map(|o| (o.id, o.chart.as_deref().unwrap().clone()))
    };
    let (id, c) = chart(&h).expect("OK inserts the chart");
    let kind = |c: &fmstore::charts::Chart| c.settings.as_ref().and_then(|s| s.kind());
    assert_eq!(kind(&c), Some(fmstore::charts::ChartKind::Bar));
    let steps = h.state_mut().designer.as_mut().unwrap().undo_steps();
    assert_eq!(steps.0, Some(Action::New));
    // Format › Chart Setup… on the selected chart: Bar → Line.
    let app = h.state_mut();
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    ds.select([id]);
    ds.open_chart_setup_selected(doc);
    h.run_steps(2);
    pick_kind(&mut h, "Bar", "Line");
    h.get_by_label(done).click();
    h.run_steps(3);
    let (_, c) = chart(&h).unwrap();
    assert_eq!(kind(&c), Some(fmstore::charts::ChartKind::Line));
    let steps = h.state_mut().designer.as_mut().unwrap().undo_steps();
    assert_eq!(steps.0, Some(Action::Format));
    // Layouts › Save Layout, then the bytes File › Save writes.
    save_layout(&mut h);
    let lid = designer(&h).layout.id;
    let out = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    let back = fmstore::charts::read_chart(&out, lid, id as u32).unwrap();
    let bytes = |c: &fmstore::charts::Chart| c.settings.as_ref().map(|s| s.bytes.clone());
    assert_eq!((&back.calcs, bytes(&back)), (&c.calcs, bytes(&c)));
    assert_eq!(kind(&back), Some(fmstore::charts::ChartKind::Line));
}

/// Layout mode on the 14 charts of `fmp12/tests/fixtures/charts.fmp12`.
fn charts_layout() -> Harness<'static, App> {
    let bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fmp12/tests/fixtures/charts.fmp12"
    ))
    .unwrap();
    let mut app = App::default();
    app.open("charts".into(), bytes);
    layout_mode_in(harness_for(app))
}

/// Format › Chart Setup… on chart `id`.
fn chart_setup(h: &mut Harness<'_, App>, id: u64) {
    let app = h.state_mut();
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    ds.select([id]);
    ds.open_chart_setup_selected(doc);
    h.run_steps(2);
}

fn chart_done(h: &mut Harness<'_, App>) {
    let fr = crate::i18n::french();
    h.get_by_label(if fr { "Fin" } else { "Done" }).click();
    h.run_steps(3);
}

fn chart_of(h: &Harness<'_, App>, id: u64) -> fmstore::charts::Chart {
    let o = designer(h).layout.objects.iter().find(|o| o.id == id);
    o.and_then(|o| o.chart.as_deref()).unwrap().clone()
}

/// Every text painted in the last frame, with its angle.
fn painted(h: &Harness<'_, App>) -> Vec<(String, f32)> {
    fn walk(s: &egui::Shape, out: &mut Vec<(String, f32)>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
            egui::Shape::Text(t) => out.push((t.galley.text().to_string(), t.angle)),
            _ => {}
        }
    }
    let mut out = vec![];
    h.output()
        .shapes
        .iter()
        .for_each(|s| walk(&s.shape, &mut out));
    out
}

/// Chart Setup opened and closed with Done changes nothing: the block and
/// the calculations keep their bytes, for FileMaker's 14 charts and for a
/// *Bulles* chart with its own X, radius and labels (CHT-01 v1.1 H10), and
/// no undo step is made.
#[test]
fn chart_setup_without_change_keeps_every_byte() {
    use fmstore::charts::{bubble_labels, bubble_radius, bubble_x};
    let mut h = charts_layout();
    let ids: Vec<u64> = designer(&h)
        .layout
        .objects
        .iter()
        .filter(|o| o.chart.is_some())
        .map(|o| o.id)
        .collect();
    assert_eq!(ids.len(), 14);
    // Chart 11 (Bubble, two series) gets the sub-nodes of H10.
    let ds = h.state_mut().designer.as_mut().unwrap();
    let o = ds.layout.objects.iter_mut().find(|o| o.id == 11).unwrap();
    let c = o.chart.as_mut().unwrap();
    let y = c.calc(fmstore::charts::y_data(1)).cloned();
    for p in 1..=2 {
        for sub in [bubble_x(2, p), bubble_radius(2, p), bubble_labels(2, p)] {
            c.set_calc(sub, y.clone());
        }
    }
    // A byte no spec explains.
    c.settings.as_mut().unwrap().bytes[300] = 0x5A;
    for id in ids {
        let before = chart_of(&h, id);
        chart_setup(&mut h, id);
        chart_done(&mut h);
        assert_eq!(chart_of(&h, id), before, "chart {id}");
    }
    let steps = h.state_mut().designer.as_mut().unwrap().undo_steps();
    assert_eq!(steps.0, None);
}

/// Chart Setup's text box named `name`.
fn chart_box(h: &Harness<'_, App>, name: &str) -> egui::Rect {
    h.get_all_by_role(egui::accesskit::Role::TextInput)
        .find(|n| n.accesskit_node().label().as_deref() == Some(name))
        .unwrap_or_else(|| panic!("{name}"))
        .rect()
}

/// Replaces the text of Chart Setup's box `name`.
fn retype(h: &mut Harness<'_, App>, name: &str, text: &str) {
    let at = chart_box(h, name).center();
    type_at(h, at, "");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.run_steps(1);
    match text {
        "" => h.key_press(egui::Key::Delete),
        t => h.event(egui::Event::Text(t.into())),
    }
    h.run_steps(2);
}

/// Opens Chart Setup's section `en` / `fr`.
fn chart_section(h: &mut Harness<'_, App>, en: &'static str, fr: &'static str) {
    let name = if crate::i18n::french() { fr } else { en };
    h.get_all_by_label(name).last().unwrap().click();
    h.run_steps(2);
}

/// The *Bulles* boxes' name for series `k`.
fn bubble_box(en: &'static str, k: u8) -> String {
    let fr = crate::i18n::french();
    format!("{} ({} {k})", tr(en), if fr { "Série" } else { "Series" })
}

/// A calculation from its text.
fn calc_from(h: &Harness<'_, App>, s: &str) -> fmstore::scripts::Calc {
    let source = design::objects::compile(h.state().doc.as_ref().unwrap(), s).unwrap();
    let exec = fmp12::calc::compiled(&source).unwrap();
    fmstore::scripts::Calc { source, exec }
}

/// The chart's calculations from the X data on, as text.
fn chart_calcs(h: &Harness<'_, App>, c: &fmstore::charts::Chart) -> Vec<(u16, String)> {
    let doc = h.state().doc.as_ref().unwrap();
    let text = |k: &fmstore::scripts::Calc| design::objects::calc_text(doc, &k.source);
    c.calcs
        .iter()
        .filter(|k| k.0 > fmstore::charts::X_DATA)
        .map(|k| (k.0, text(&k.1)))
        .collect()
}

/// Gives chart 11 (*Bulles*, two series) `calcs` in place of every series
/// calculation.
fn set_bubbles(h: &mut Harness<'_, App>, calcs: &[(u16, &str)]) {
    let calcs: Vec<_> = calcs.iter().map(|(k, s)| (*k, calc_from(h, s))).collect();
    let ds = h.state_mut().designer.as_mut().unwrap();
    let o = ds.layout.objects.iter_mut().find(|o| o.id == 11).unwrap();
    let c = o.chart.as_mut().unwrap();
    c.calcs.retain(|k| k.0 <= fmstore::charts::X_DATA);
    for (sub, k) in calcs {
        c.set_calc(sub, Some(k));
    }
}

/// Chart 11 as File › Save writes it.
fn saved_bubbles(h: &mut Harness<'_, App>) -> fmstore::charts::Chart {
    save_layout(h);
    let lid = designer(h).layout.id;
    let out = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    fmstore::charts::read_chart(&out, lid, 11).unwrap()
}

/// A *Bulles* chart of two series: two added, the first removed, one radius
/// edited. Every calculation is renumbered for three series (CHT-01 v1.1
/// §2.4), nothing is left at the old numbers.
#[test]
fn bubble_series_edited_and_saved() {
    use fmstore::charts::{bubble_labels, bubble_radius, bubble_unseen, bubble_x};
    use fmstore::charts::{series_name, y_data};
    let mut h = charts_layout();
    let texts: Vec<[String; 6]> = (1..=2)
        .map(|p| [1, 2, 3, 4, 5, 6].map(|i| format!("{}", 10 * p + i)))
        .collect();
    let slots = |n: u16, p: u16| {
        [
            y_data(p),
            series_name(p),
            bubble_x(n, p),
            bubble_unseen(n, p),
            bubble_radius(n, p),
            bubble_labels(n, p),
        ]
    };
    let calcs: Vec<(u16, &str)> = (1..=2)
        .flat_map(|p| {
            let t = texts[usize::from(p) - 1].iter().map(String::as_str);
            slots(2, p).into_iter().zip(t)
        })
        .collect();
    set_bubbles(&mut h, &calcs);
    let fr = crate::i18n::french();
    let l = |en: &'static str, f: &'static str| if fr { f } else { en };
    let y = l("Y-axis data", "Données de l’axe Y");
    chart_setup(&mut h, 11);
    for (k, v) in [(3, "31"), (4, "41")] {
        h.get_by_label(l("Add Y Series", "Ajouter une série de Y"))
            .click();
        h.run_steps(2);
        retype(&mut h, y, v);
        if k == 3 {
            chart_section(&mut h, "Data Source", "Source de données");
            retype(&mut h, &bubble_box("X-axis data", 3), "33");
            retype(&mut h, &bubble_box("Radius data", 3), "35");
            retype(&mut h, &bubble_box("Label data", 3), "36");
            chart_section(&mut h, "Chart", "Graphique");
        }
    }
    // The first series, by the list, then « − ».
    let name = |k: u8| format!("{} {k}", l("Series", "Série"));
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some(name(4).as_str()))
        .unwrap()
        .click();
    h.run_steps(2);
    h.get_by_label(&name(1)).click();
    h.run_steps(2);
    h.get_by_label("−").click();
    h.run_steps(2);
    chart_section(&mut h, "Data Source", "Source de données");
    retype(&mut h, &bubble_box("Radius data", 1), "99");
    chart_done(&mut h);
    let c = saved_bubbles(&mut h);
    let mut want: Vec<(u16, String)> = [
        (1, ["21", "22", "23", "24", "99", "26"]),
        (2, ["31", "", "33", "", "35", "36"]),
        (3, ["41", "", "", "", "", ""]),
    ]
    .into_iter()
    .flat_map(|(p, t)| slots(3, p).into_iter().zip(t.map(String::from)))
    .filter(|k| !k.1.is_empty())
    .collect();
    want.sort();
    assert_eq!(chart_calcs(&h, &c), want);
    let s = c.settings.unwrap();
    assert_eq!((s.bytes.len(), s.y_series()), (1110 + 2 * 75, Some(3)));
}

/// The size earlier BaseCraft versions wrote in sub-node 0004: shown as each
/// series' radius, kept as stored without a change; clearing one series'
/// radius moves it to the other's and removes 0004.
#[test]
fn old_bubble_size_is_shown_and_moved() {
    use fmstore::charts::{SUB_0004, bubble_radius, y_data};
    let mut h = charts_layout();
    set_bubbles(
        &mut h,
        &[(y_data(1), "1"), (y_data(2), "2"), (SUB_0004, "7")],
    );
    let before = chart_of(&h, 11);
    chart_setup(&mut h, 11);
    chart_section(&mut h, "Data Source", "Source de données");
    let radius = bubble_box("Radius data", 1);
    let shown = |h: &Harness<'_, App>| {
        h.get_all_by_role(egui::accesskit::Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some(radius.as_str()))
            .unwrap()
            .accesskit_node()
            .value()
    };
    assert_eq!(shown(&h).as_deref(), Some("7"));
    chart_done(&mut h);
    assert_eq!(chart_of(&h, 11), before);
    chart_setup(&mut h, 11);
    chart_section(&mut h, "Data Source", "Source de données");
    retype(&mut h, &radius, "");
    chart_done(&mut h);
    let c = saved_bubbles(&mut h);
    let want = [
        (y_data(1), "1"),
        (y_data(2), "2"),
        (bubble_radius(2, 2), "7"),
    ];
    assert_eq!(chart_calcs(&h, &c), want.map(|(k, s)| (k, s.to_string())));
}

/// Chart Setup's colours have no opacity to pick (the PDF draws none): a
/// colour typed keeps the stored one.
#[test]
fn chart_colours_keep_their_opacity() {
    let mut h = charts_layout();
    let ds = h.state_mut().designer.as_mut().unwrap();
    let o = ds.layout.objects.iter_mut().find(|o| o.id == 2).unwrap();
    let s = o.chart.as_mut().unwrap().settings.as_mut().unwrap();
    s.set_background_colour([10, 20, 30, 128]).unwrap();
    chart_setup(&mut h, 2);
    chart_section(&mut h, "Styles", "Styles");
    let spins = |h: &Harness<'_, App>| -> Vec<egui::Rect> {
        h.get_all_by_role(egui::accesskit::Role::SpinButton)
            .map(|n| n.rect())
            .collect()
    };
    let behind = h
        .query_all_by_role(egui::accesskit::Role::SpinButton)
        .count();
    h.get_all_by_label(tr("Background color"))
        .find(|n| n.accesskit_node().role() != egui::accesskit::Role::Label)
        .unwrap()
        .click();
    h.run_steps(3);
    let all = spins(&h);
    assert_eq!(all.len() - behind, 3, "red, green, blue");
    let red = all[behind].center();
    type_at(&mut h, red, "");
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("200".into()));
    h.run_steps(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    chart_done(&mut h);
    let c = chart_of(&h, 2).settings.unwrap().background_colour();
    assert_eq!(c, Some([200, 20, 30, 128]));
}

/// Chart Setup's Styles and label angle write CHT-02's bytes and no other,
/// and Layout mode draws the chart with them over its sample data.
#[test]
fn chart_styles_are_set_and_drawn() {
    let mut h = charts_layout();
    let fr = crate::i18n::french();
    let l = |en: &'static str, f: &'static str| if fr { f } else { en };
    let drawn = painted(&h);
    assert!(drawn.iter().any(|t| t.0 == tr("SAMPLE DATA")));
    assert!(!drawn.iter().any(|t| t.1 != 0.0 && t.0 == "E"));
    let before = chart_of(&h, 2).settings.unwrap().bytes;
    chart_setup(&mut h, 2);
    let name = l("Label angle", "Angle d'étiquette");
    let at = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .find(|n| n.accesskit_node().label().as_deref() == Some(name))
        .unwrap()
        .rect()
        .center();
    type_at(&mut h, at, "45");
    // The Inspector behind has a Styles button too.
    h.get_all_by_label("Styles").last().unwrap().click();
    h.run_steps(2);
    shot(&mut h, "cht_setup_styles");
    for (list, pick) in [
        ("Chart style", "Shaded - 3D"),
        ("Color scheme", "Pastel"),
        ("Chart background", "Solid fill"),
        ("Legend position", "Bottom"),
        ("Legend frame", "Rectangular frame"),
    ] {
        h.get_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|n| n.accesskit_node().label().as_deref() == Some(tr(list)))
            .unwrap_or_else(|| panic!("{list}"))
            .click();
        h.run_steps(2);
        // The list's entry (the Inspector behind has a « Bottom » box too).
        h.get_by_role_and_label(egui::accesskit::Role::Button, tr(pick))
            .click();
        h.run_steps(2);
    }
    h.get_by_label(tr("Major grid")).click();
    h.run_steps(2);
    chart_done(&mut h);
    let after = chart_of(&h, 2).settings.unwrap().bytes;
    let changed: Vec<(usize, u8)> = (0..before.len())
        .filter(|&i| before[i] != after[i])
        .map(|i| (i, after[i]))
        .collect();
    // 398 is at 473 in a block of two series (CHT-02 §2.3).
    let want = [
        (15, 1),
        (19, 1),
        (23, 5),
        (27, 0),
        (55, 1),
        (80, 1),
        (161, 45),
        (473, 2),
    ];
    assert_eq!((before.len(), changed), (after.len(), want.to_vec()));
    let turned = |t: &(String, f32)| t.0 == "E" && (t.1.to_degrees() + 45.0).abs() < 0.1;
    assert!(painted(&h).iter().any(turned));
    shot(&mut h, "cht_styles_layout");
}

/// Layouts › Save Layout through the menu.
fn save_layout(h: &mut Harness<'_, App>) {
    h.get_by_label(tr("Layouts")).click();
    h.run_steps(2);
    h.get_by_label_contains(if i18n::french() {
        "Enregistrer modèle"
    } else {
        "Save Layout"
    })
    .click();
    h.run_steps(3);
}

/// The button bar tool (segments at LAY-10's edges), then the
/// Inspector's built-in icon on the first segment (« Formatage »): File ›
/// Save's bytes hold it in the icon library and the segment's field 16
/// (`fmstore::layouts::Object::button_icon`).
#[test]
fn button_icon_set_and_read_back() {
    let mut h = layout_mode();
    h.get_by_label(tr("Button bar tool")).click();
    h.run_steps(2);
    drag_canvas(&mut h, (20.0, 140.0), (306.0, 170.0));
    h.run_steps(2);
    let ds = designer(&h);
    let bar = ds.selection()[0];
    let mut segs: Vec<&fmp12::layouts::LayoutObject> = ds
        .layout
        .objects
        .iter()
        .filter(|o| o.parent == Some(bar))
        .collect();
    segs.sort_by(|a, b| a.bounds.left.total_cmp(&b.bounds.left));
    let edges: Vec<(f64, f64)> = segs
        .iter()
        .map(|o| (o.bounds.left, o.bounds.right))
        .collect();
    assert_eq!(edges, [(1.0, 96.0), (96.0, 190.0), (190.0, 285.0)]);
    let seg = segs[0].id;
    h.state_mut().designer.as_mut().unwrap().select([seg]);
    h.run_steps(2);
    h.get_by_label(tr("Data")).click();
    h.run_steps(2);
    h.get_by_label(fmstore::icons::DEFAULT_ICON_NAME).click();
    h.run_steps(2);
    shot(&mut h, "lay10_icon_set");
    let icon = designer(&h)
        .layout
        .objects
        .iter()
        .find(|o| o.id == seg)
        .and_then(|o| o.icon)
        .expect("the segment has the icon");
    let steps = h.state_mut().designer.as_mut().unwrap().undo_steps();
    assert_eq!(steps.0, Some(Action::Format));
    save_layout(&mut h);
    let lid = designer(&h).layout.id;
    let out = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    let lib = fmstore::icons::read_icons(&out).unwrap();
    let objs = fmstore::layouts::read_objects(&out, lid).unwrap();
    let o = objs
        .objects
        .iter()
        .find(|o| u64::from(o.id) == seg)
        .unwrap();
    let b = o.button_icon().unwrap();
    assert_eq!(b.icon, Some(icon.picture));
    let want = (u64::from(icon.size), u64::from(icon.position));
    assert_eq!((b.size, b.display), want);
    assert_eq!(lib[&icon.picture].name, fmstore::icons::DEFAULT_ICON_NAME);
    assert!(lib[&icon.picture].svg.contains("fm_fill"));
}

/// A second file in memory with one personal theme, « Serein » (BaseCraft's
/// theme saved under another identity), beside the blank file's own plain
/// theme (`org.basecraft.theme.plain`; it holds no Claris theme).
fn theme_source() -> Vec<u8> {
    use fmstore::themes as th;
    let mut src = fmp12::schema_edit::new_file("Source").unwrap();
    let t = th::Theme {
        name: "Serein".into(),
        internal_id: format!("{}test", th::CUSTOM_ID_PREFIX),
        previous_id: Some(th::BASECRAFT_ID.into()),
        family: th::CUSTOM_FAMILY.into(),
        ..th::basecraft_theme()
    };
    let who = fmp12::save::AUTHOR;
    th::add_theme(&mut src, &t, who, Default::default()).unwrap();
    src
}

fn window<'a>(h: &'a Harness<'_, App>, title: &str) -> Option<egui_kittest::Node<'a>> {
    h.query_all_by_role(egui::accesskit::Role::Window)
        .find(|w| w.accesskit_node().label().as_deref() == Some(title))
}

/// Layouts › Change Theme… › Import Themes… from a second in-memory file
/// (ADD-02): only its personal theme is offered; Cancel in Change Theme
/// drops the import, OK keeps it and gives the layout the theme
/// (« Formatage »); File › Save writes it.
#[test]
fn import_personal_theme() {
    let src = theme_source();
    let offered = fmstore::themes::importable_themes(&src).unwrap();
    assert_eq!(offered.len(), 1, "only the personal theme");
    let mut h = layout_mode();
    let themes = |h: &Harness<'_, App>| {
        let d = h.state().doc.as_ref().unwrap();
        fmstore::themes::read_theme_catalogue(d.file.bytes()).unwrap()
    };
    let before = themes(&h);
    let change = |h: &mut Harness<'_, App>| {
        h.get_by_label(tr("Layouts")).click();
        h.run_steps(3);
        // The menu's first click can miss here while the menu stays open:
        // a second one.
        for _ in 0..2 {
            if h.query_by_label(tr("Change Theme")).is_some() {
                break;
            }
            h.get_by_label_contains(if i18n::french() {
                "Modifier le thème"
            } else {
                "Change Theme"
            })
            .click();
            h.run_steps(3);
        }
        assert!(h.query_by_label(tr("Change Theme")).is_some());
    };
    let import = |h: &mut Harness<'_, App>| {
        let ds = h.state_mut().designer.as_mut().unwrap();
        ds.import_themes_from("Source.fmp12".into(), theme_source());
        h.run_steps(2);
        assert!(h.query_by_label(tr("Import Themes")).is_some());
        assert_eq!(
            h.get_all_by_role(egui::accesskit::Role::CheckBox).count(),
            1
        );
        h.get_by_label("Serein").click();
        h.run_steps(2);
        h.get_all_by_label(tr("OK")).last().unwrap().click();
        h.run_steps(2);
        assert!(h.query_by_label(tr("Import Themes")).is_none());
        // The imported theme is listed and selected.
        h.get_by_label("Serein");
    };
    // Cancel: nothing reaches the file.
    change(&mut h);
    import(&mut h);
    shot(&mut h, "add02_imported");
    h.get_by_label(tr("Cancel")).click();
    h.run_steps(2);
    assert_eq!(themes(&h), before);
    // OK: the theme is added and the layout takes it.
    change(&mut h);
    import(&mut h);
    h.get_by_label(tr("OK")).click();
    h.run_steps(3);
    let after = themes(&h);
    assert_eq!(after.len(), before.len() + 1);
    let (id, t) = after.iter().find(|(_, t)| t.name == "Serein").unwrap();
    assert!(t.personal());
    assert_eq!(designer(&h).layout.theme, *id);
    let steps = h.state_mut().designer.as_mut().unwrap().undo_steps();
    assert_eq!(steps.0, Some(Action::Format));
    save_layout(&mut h);
    let lid = designer(&h).layout.id;
    let out = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    let entries = fmstore::layouts::read_layouts(&out).unwrap();
    assert_eq!(entries[&lid].theme, Some(*id));
}

/// LAY-04: a new layout gets BaseCraft's own theme, added once.
#[test]
fn new_layout_gets_basecraft_theme() {
    let mut app = shop_app();
    let d = app.doc.as_mut().unwrap();
    let to = d.layouts[app.layout].table_occurrence as u32 & 0xFFF;
    let op = design::LayoutOp::New {
        name: "Fresh".into(),
        to,
    };
    let i = design::run_layout_op(d, app.layout, &op).unwrap();
    let id = d.layouts[i].id;
    let cat = fmstore::themes::read_theme_catalogue(d.file.bytes()).unwrap();
    let ours: Vec<u32> = cat
        .iter()
        .filter(|(_, t)| t.internal_id == fmstore::themes::BASECRAFT_ID)
        .map(|(k, _)| *k)
        .collect();
    assert_eq!(ours.len(), 1);
    let entries = fmstore::layouts::read_layouts(d.file.bytes()).unwrap();
    assert_eq!(entries[&id].theme, Some(ours[0]));
    assert_eq!(d.layouts[i].theme, ours[0]);
}

/// LAY-04: Browse mode draws a field of a new layout (BaseCraft's theme)
/// with the theme's white fill and 1 pt grey border
/// (`fmstore::themes::neutral_styles`), not the defaults (neither).
#[test]
fn basecraft_theme_draws_fields() {
    let mut app = shop_app();
    let d = app.doc.as_mut().unwrap();
    let occ = d.layouts[app.layout].table_occurrence as u32;
    let to = occ & 0xFFF;
    let op = design::LayoutOp::New {
        name: "Fresh".into(),
        to,
    };
    let i = design::run_layout_op(d, app.layout, &op).unwrap();
    let (id, body) = (d.layouts[i].id, &d.layouts[i].parts);
    let top = body.iter().find(|p| p.kind == 4).unwrap().top + 10.0;
    let field = d.db.table_of(to).unwrap().fields[0].id;
    let mut bytes = d.file.bytes().to_vec();
    let b = fmstore::layouts::Bounds {
        top,
        left: 20.0,
        bottom: top + 22.0,
        right: 200.0,
    };
    let fr = fmstore::scripts::FieldRef {
        occurrence: occ,
        field,
    };
    let rec = fmstore::layouts::field_record(b, fr, fmstore::layouts::DISPLAY_EDIT, None);
    let place = fmstore::layouts::Place::Auto;
    let st = fmstore::update::Layout::default();
    fmstore::layouts::add_object(&mut bytes, id, rec, place, fmp12::save::AUTHOR, st).unwrap();
    app.open("Shop".into(), bytes);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.id == id).unwrap();
    let mut h = harness_for(app);
    h.run_steps(3);
    shot(&mut h, "lay04_basecraft_field");
    let input = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .find(crate::ui_tests::below_toolbar)
        .unwrap()
        .rect();
    // The field's box: a rectangle around its editor, narrower than the page.
    let boxes: Vec<&egui::epaint::RectShape> = h
        .output()
        .shapes
        .iter()
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.rect.contains(input.center()) && r.rect.width() < 250.0 => {
                Some(r)
            }
            _ => None,
        })
        .collect();
    let grey = egui::Color32::from_gray(153);
    assert!(
        boxes.iter().any(|r| r.fill == egui::Color32::WHITE),
        "{boxes:?}"
    );
    assert!(
        boxes
            .iter()
            .any(|r| r.stroke.width == 1.0 && r.stroke.color == grey),
        "{boxes:?}"
    );
}

/// Clients (Id, Name) and Lines (ClientId, Item, Qty) related by
/// Clients::Id = Lines::ClientId, creating Lines records; Ada (1) has
/// lines b 2, a 5, c 1, Bob (2) x 9, Cy (3) none. With `calc_key`,
/// Lines::ClientId is the calculation `Div ( Qty ; 10 )` (APP-07 P10)
/// and Ada has one line, a 12. Opened on the Clients layout. Returns the
/// app, the Lines occurrence and its fields Item and Qty.
fn lines_app(calc_key: bool) -> (App, u32, u32, u32) {
    use fmp12::schema::DataType;
    use fmp12::schema_edit::{FieldSpec, RelationshipSpec};
    let mut file =
        fmp12::File::from_bytes(fmp12::schema_edit::new_file("Clients").unwrap()).unwrap();
    let mut db = engine::Database::load(&file).unwrap();
    let c = db.tables[0].id;
    let num = |n: &str| FieldSpec::new(n, DataType::Number);
    let text = |n: &str| FieldSpec::new(n, DataType::Text);
    let id = db.add_field(&mut file, c, &num("Id")).unwrap();
    let name = db.add_field(&mut file, c, &text("Name")).unwrap();
    let l = db.add_table(&mut file, "Lines").unwrap();
    let item = db.add_field(&mut file, l, &text("Item")).unwrap();
    let qty = db.add_field(&mut file, l, &num("Qty")).unwrap();
    let key = if calc_key {
        FieldSpec::calculated("ClientId", DataType::Number, "Div ( Qty ; 10 )")
    } else {
        num("ClientId")
    };
    let cid = db.add_field(&mut file, l, &key).unwrap();
    let to =
        |db: &engine::Database, n: &str| db.occurrences.iter().find(|o| o.name == n).unwrap().id;
    let (cto, lto) = (to(&db, "Clients"), to(&db, "Lines"));
    let mut rel = RelationshipSpec::equal(cto, id, lto, cid);
    rel.right_options.create = true;
    db.add_relationship(&mut file, &rel).unwrap();
    for (k, n) in [("1", "Ada"), ("2", "Bob"), ("3", "Cy")] {
        let r = db.new_record(c).unwrap();
        db.set_values(c, r, &[(id, k.into()), (name, n.into())]);
    }
    let lines: &[(&str, &str, &str)] = if calc_key {
        &[("", "a", "12")]
    } else {
        &[
            ("1", "b", "2"),
            ("1", "a", "5"),
            ("1", "c", "1"),
            ("2", "x", "9"),
        ]
    };
    for (k, i, q) in lines {
        let r = db.new_record(l).unwrap();
        db.set_values(l, r, &[(item, (*i).into()), (qty, (*q).into())]);
        if !calc_key {
            db.set_values(l, r, &[(cid, (*k).into())]);
        }
    }
    let mut app = App::default();
    app.open("Lines".into(), db.save(&file).unwrap());
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.name == "Clients").unwrap();
    (app, lto, item, qty)
}

/// Layout mode: a 4-row portal on Lines (Item, Qty) below the fields, its
/// fields 100 points wide (a gap after each), saved; still in Layout
/// mode. Returns the portal's id and bounds.
fn with_portal(
    h: &mut Harness<'_, App>,
    lto: u32,
    fields: &[u32],
) -> (u64, fmp12::layouts::Bounds) {
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    let app = h.state_mut();
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    let body = ds.layout.parts.iter().find(|p| p.kind == 4).unwrap();
    let top = body.top + 200.0;
    let rect = fmp12::layouts::Bounds {
        top,
        left: 20.0,
        bottom: top + 120.0,
        right: 320.0,
    };
    ds.insert_portal(doc, rect.clone(), lto, 4, fields);
    let id = ds.selection()[0];
    for o in ds
        .layout
        .objects
        .iter_mut()
        .filter(|o| o.parent == Some(id))
    {
        o.bounds.right = o.bounds.left + 100.0;
    }
    h.run_steps(2);
    save_layout(h);
    (id, rect)
}

/// The rows a client's portal shows: (Item, Qty).
fn portal_shows(h: &Harness<'_, App>, portal: u64, lto: u32, rec: usize) -> Vec<(String, String)> {
    let app = h.state();
    let d = app.doc.as_ref().unwrap();
    let l = &d.layouts[app.layout];
    let o = l.objects.iter().find(|o| o.id == portal).unwrap();
    let from = (l.table_occurrence & 0xFFF) as u32;
    let t = d.db.table_of(lto).unwrap();
    let f = |n: &str| t.fields.iter().find(|f| f.name == n).unwrap().id;
    crate::portal_rows(d, o, from, rec, lto, &[])
        .into_iter()
        .map(|r| {
            let v = |n| d.db.value(t.id, r, f(n)).to_text();
            (v("Item"), v("Qty"))
        })
        .collect()
}

/// Text inputs on screen, top to bottom then left to right.
fn text_inputs(h: &Harness<'_, App>) -> Vec<egui::Pos2> {
    let mut v: Vec<egui::Pos2> = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .map(|n| n.rect().center())
        .collect();
    v.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    v
}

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
    h.run_steps(2);
}

/// The Item box of the portal's last drawn row (the lowest inputs).
fn last_row_item(h: &Harness<'_, App>) -> egui::Pos2 {
    let v = text_inputs(h);
    let low = v.iter().map(|p| p.y).fold(f32::MIN, f32::max);
    *v.iter().find(|p| (p.y - low).abs() < 1.0).unwrap()
}

/// Lines as (ClientId, Item).
fn lines(h: &Harness<'_, App>, lto: u32) -> Vec<(String, String)> {
    let db = &h.state().doc.as_ref().unwrap().db;
    let t = db.table_of(lto).unwrap();
    let f = |n: &str| t.fields.iter().find(|f| f.name == n).unwrap().id;
    (0..t.records.len())
        .map(|r| {
            (
                db.value(t.id, r, f("ClientId")).to_text(),
                db.value(t.id, r, f("Item")).to_text(),
            )
        })
        .collect()
}

/// APP-07's texts in French.
#[test]
fn app07_french_texts() {
    i18n::set_french(Some(true));
    assert_eq!(tr("Portal Setup"), "Table externe");
    assert_eq!(tr("Show related records from"), "Afficher enreg. de :");
    assert_eq!(
        tr("The value must be between 1 and 1000 inclusive."),
        "La valeur doit être comprise entre 1 et 1000 inclus."
    );
    assert_eq!(
        crate::records::t("Permanently delete this related record?"),
        "Souhaitez-vous supprimer définitivement cet enregistrement lié ?"
    );
    assert_eq!(
        tr("This operation could not be completed because the target field is not modifiable."),
        "Impossible d'effectuer cette opération car cette rubrique n'est pas modifiable."
    );
    assert_eq!(
        (tr("Always"), tr("When scrolling")),
        ("Systématiquement", "Pendant le défilement")
    );
    i18n::set_french(None);
}

/// P07–P09 and the creation row: a click beside a row's fields selects
/// it; Ctrl+E asks about the related record (Cancel keeps it, Delete
/// deletes it, Ada stays the current record); typing in the empty last
/// row creates a Lines record with Ada's key; Cy (no related record)
/// gets the empty row first.
#[test]
fn app07_portal_rows_in_browse() {
    let (app, lto, item, qty) = lines_app(false);
    let mut h = harness_for(app);
    h.run_steps(3);
    let (portal, _) = with_portal(&mut h, lto, &[item, qty]);
    h.state_mut().browse_mode();
    h.run_steps(3);
    let rows = |h: &Harness<'_, App>| portal_shows(h, portal, lto, 0);
    assert_eq!(rows(&h).len(), 3);
    // P07: beside Qty of the first row (b): the row is selected.
    let qty0 = text_inputs(&h)
        .into_iter()
        .filter(|p| p.y > 125.0)
        .collect::<Vec<_>>();
    let first_low = qty0.iter().map(|p| p.y).fold(f32::MIN, f32::max) - 3.0 * 30.0;
    let row0: Vec<egui::Pos2> = qty0
        .iter()
        .filter(|p| (p.y - first_low).abs() < 15.0)
        .copied()
        .collect();
    let beside = *row0.iter().max_by(|a, b| a.x.total_cmp(&b.x)).unwrap() + egui::vec2(60.0, 0.0);
    click_at(&mut h, beside);
    shot(&mut h, "app07_row_selected");
    let sel = h.state().m8.portal_row;
    let db = &h.state().doc.as_ref().unwrap().db;
    let lt = db.table_of(lto).unwrap();
    let b = lt.records[0].id;
    assert_eq!(sel, Some((lto, lt.id, b, portal)), "{row0:?} {beside:?}");
    let ask = crate::records::t("Permanently delete this related record?");
    // APP-07 v1.1 §2.4: « Autoriser la suppression » off (15.3 0x04
    // clear, the default): Ctrl+E asks the parent record's question.
    let set_flags = |h: &mut Harness<'_, App>, f: u64| {
        let st = h.state_mut();
        let li = st.layout;
        let l = &mut st.doc.as_mut().unwrap().layouts[li];
        l.objects
            .iter_mut()
            .find(|o| o.id == portal)
            .unwrap()
            .portal_flags = f;
    };
    use fmp12::layouts::portal_flags as pf;
    set_flags(&mut h, pf::NEW);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    h.run_steps(2);
    assert!(h.query_by_label(ask).is_none());
    h.get_by_label(crate::records::t("Permanently delete this ENTIRE record?"));
    h.get_by_label(crate::records::t("Cancel")).click();
    h.run_steps(2);
    assert_eq!(lines(&h, lto).len(), 4);
    assert_eq!(h.state().m8.portal_row, sel, "the row stays selected");
    set_flags(&mut h, pf::NEW | pf::ALLOW_DELETE);
    // Ctrl+E: the related record question; Cancel keeps it.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    h.run_steps(2);
    h.get_by_label(ask);
    h.get_by_label(crate::records::t("Cancel")).click();
    h.run_steps(2);
    assert_eq!(lines(&h, lto).len(), 4);
    // P08: Delete: b goes, Ada stays current.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::E);
    h.run_steps(2);
    h.get_all_by_label(crate::records::t("Delete"))
        .last()
        .unwrap()
        .click();
    h.run_steps(3);
    assert!(!lines(&h, lto).contains(&("1".into(), "b".into())));
    assert_eq!(lines(&h, lto).len(), 3);
    assert_eq!(h.state_mut().current_record(), Some(0));
    assert_eq!(rows(&h).len(), 2);
    // The empty row after a and c: typing creates the line, the cursor
    // follows into it.
    let at = last_row_item(&h);
    click_at(&mut h, at);
    h.event(egui::Event::Text("d".into()));
    h.run_steps(3);
    h.event(egui::Event::Text("x".into()));
    h.run_steps(3);
    shot(&mut h, "app07_new_row");
    let r = rows(&h);
    assert_eq!((r.len(), r[2].0.as_str()), (3, "dx"), "{r:?}");
    assert!(lines(&h, lto).contains(&("1".into(), "dx".into())));
    // P09: Cy has no line: the first row takes a new one.
    h.state_mut().go_to(2);
    h.run_steps(3);
    assert!(portal_shows(&h, portal, lto, 2).is_empty());
    let at = last_row_item(&h);
    click_at(&mut h, at);
    h.event(egui::Event::Text("e".into()));
    h.run_steps(3);
    assert!(lines(&h, lto).contains(&("3".into(), "e".into())));
}

/// P10: the related match field is a calculation: typing in the
/// creation row gives the « not modifiable » message and creates nothing.
#[test]
fn app07_creation_refused_on_calculated_key() {
    let (app, lto, item, qty) = lines_app(true);
    let mut h = harness_for(app);
    h.run_steps(3);
    with_portal(&mut h, lto, &[item, qty]);
    h.state_mut().browse_mode();
    h.run_steps(3);
    let at = last_row_item(&h);
    click_at(&mut h, at);
    h.event(egui::Event::Text("n".into()));
    h.run_steps(3);
    let msg =
        tr("This operation could not be completed because the target field is not modifiable.");
    assert!(h.state().messages.iter().any(|m| m.1 == msg));
    assert_eq!(lines(&h, lto).len(), 1);
}

/// P01, P02, P04, P05 and Portal Setup's sort and filter: Format › Portal
/// Setup… opens « Table externe »; the occurrence list; rows 0,
/// 100000, `x` and empty are refused, 1000 accepted; sort by Item and
/// filter `Lines::Qty > 1` give a 5, b 2 in Browse, one « Formatage »
/// step, and the saved file holds them (read back by fmp12 and fmstore).
#[test]
fn app07_portal_setup() {
    let (app, lto, item, qty) = lines_app(false);
    let mut h = harness_for(app);
    h.run_steps(3);
    let (portal, _) = with_portal(&mut h, lto, &[item, qty]);
    h.run_steps(2);
    // P01: Format › Portal Setup… (a double-click on the portal calls the
    // same `open_portal_setup`; egui_kittest's synthetic double-click does
    // not reach the canvas) shows « Table externe ».
    let app = h.state_mut();
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    ds.select([portal]);
    assert!(ds.can_portal_setup());
    ds.open_portal_setup_selected(doc);
    h.run_steps(2);
    assert!(h.get_all_by_label(tr("Portal Setup")).count() > 0);
    // P02: Current Table, Related Tables (Lines), Unrelated Tables (<None>).
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some("Lines"))
        .unwrap()
        .click();
    h.run_steps(2);
    h.get_by_label(&format!("{} (“Clients”)", tr("Current Table")));
    h.get_by_label(tr("Related Tables"));
    h.get_by_label(tr("Unrelated Tables"));
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    // P04 / P05: the number of rows.
    let rows_box = |h: &Harness<'_, App>, v: &str| {
        h.get_all_by_role(egui::accesskit::Role::TextInput)
            .rfind(|n| n.accesskit_node().value().as_deref() == Some(v))
            .unwrap()
            .rect()
            .center()
    };
    let limit = tr("The value must be between 1 and 1000 inclusive.");
    let mut cur = "4".to_string();
    for bad in ["0", "100000", "x", ""] {
        let at = rows_box(&h, &cur);
        click_at(&mut h, at);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.key_press(egui::Key::Backspace);
        if !bad.is_empty() {
            h.event(egui::Event::Text(bad.into()));
        }
        h.run_steps(2);
        h.get_all_by_label(tr("OK")).last().unwrap().click();
        h.run_steps(3);
        h.get_by_label(limit);
        cur = bad.to_string();
    }
    // An empty box has no value to find: retype through the label.
    let _ = cur;
    let empty = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .rfind(|n| {
            n.accesskit_node()
                .value()
                .as_deref()
                .unwrap_or("")
                .is_empty()
        })
        .unwrap()
        .rect()
        .center();
    type_at(&mut h, empty, "4");
    // Sort by Item, filter Qty > 1.
    h.get_by_label(tr("Sort portal records")).click();
    h.run_steps(2);
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some("Item"))
        .unwrap();
    // The check box opened the sort order over the dialog: its OK.
    h.get_all_by_label(tr("OK")).last().unwrap().click();
    h.run_steps(2);
    h.get_by_label(tr("Filter portal records")).click();
    h.run_steps(2);
    let at = h
        .get_all_by_role(egui::accesskit::Role::MultilineTextInput)
        .last()
        .unwrap()
        .rect()
        .center();
    type_at(&mut h, at, "Lines::Qty > 1");
    // The filter's OK, then the dialog's.
    for _ in 0..2 {
        h.get_all_by_label(tr("OK")).last().unwrap().click();
        h.run_steps(3);
    }
    assert!(h.query_by_label(limit).is_none());
    shot(&mut h, "app07_portal_setup");
    let ds = designer(&h);
    let o = ds.layout.objects.iter().find(|o| o.id == portal).unwrap();
    assert_eq!(o.portal.map(|p| (p.1, p.2)), Some((4, 1)));
    assert_eq!(o.portal_sort.len(), 1);
    assert_eq!(o.portal_sort[0].field, item);
    use fmp12::layouts::portal_flags as pf;
    assert_eq!(
        o.portal_flags & (pf::SORT | pf::FILTER),
        pf::SORT | pf::FILTER
    );
    let steps = h.state_mut().designer.as_mut().unwrap().undo_steps();
    assert_eq!(steps.0, Some(Action::Format));
    save_layout(&mut h);
    h.state_mut().browse_mode();
    h.run_steps(3);
    let want = [("a", "5"), ("b", "2")].map(|(i, q)| (i.to_string(), q.to_string()));
    assert_eq!(portal_shows(&h, portal, lto, 0), want);
    // The saved file, read back by fmp12 and by fmstore.
    let lid = h.state().doc.as_ref().unwrap().layouts[h.state().layout].id;
    let out = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    let f = fmp12::File::from_bytes(out.clone()).unwrap();
    let back = fmp12::layouts::layouts(&f).unwrap();
    let l = back.iter().find(|l| l.id == lid).unwrap();
    let p = l.objects.iter().find(|o| o.id == portal).unwrap();
    assert_eq!(p.portal_sort.len(), 1);
    assert!(p.portal_filter.is_some());
    let objs = fmstore::layouts::read_objects(&out, lid).unwrap();
    let so = objs
        .objects
        .iter()
        .find(|o| u64::from(o.id) == portal)
        .unwrap();
    assert!(so.portal.unwrap().filter_on());
    assert!(so.filter.is_some());
    let sort = so.sort.as_ref().unwrap();
    assert_eq!((sort.len(), sort[0].field), (1, item));
    // P05: 1000 rows are accepted.
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    let app = h.state_mut();
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    ds.select([portal]);
    ds.open_portal_setup_selected(doc);
    h.run_steps(2);
    let at = rows_box(&h, "4");
    click_at(&mut h, at);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text("1000".into()));
    h.run_steps(2);
    h.get_all_by_label(tr("OK")).last().unwrap().click();
    h.run_steps(3);
    let ds = designer(&h);
    let o = ds.layout.objects.iter().find(|o| o.id == portal).unwrap();
    assert_eq!(o.portal.map(|p| p.1), Some(1000));
}

/// A mouse drag from `a` to `b` (screen) with `m` held.
fn drag_with(h: &mut Harness<'_, App>, a: egui::Pos2, b: egui::Pos2, m: egui::Modifiers) {
    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: m,
    };
    h.event(egui::Event::ModifiersChanged(m));
    h.event(egui::Event::PointerMoved(a));
    h.run_steps(1);
    h.event(button(a, true));
    h.run_steps(1);
    for i in 1..=4 {
        h.event(egui::Event::PointerMoved(a + (b - a) * (i as f32 / 4.0)));
        h.run_steps(1);
    }
    h.event(button(b, false));
    h.run_steps(2);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(1);
}

/// A click at `at` (screen) with `m` held.
fn click_with(h: &mut Harness<'_, App>, at: egui::Pos2, m: egui::Modifiers) {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: m,
    };
    h.event(egui::Event::ModifiersChanged(m));
    h.event(egui::Event::PointerMoved(at));
    h.event(button(true));
    h.event(button(false));
    h.run_steps(1);
    h.event(egui::Event::ModifiersChanged(egui::Modifiers::NONE));
    h.run_steps(1);
}

/// A double click at `at` (screen): both clicks in one frame.
fn double_click(h: &mut Harness<'_, App>, at: egui::Pos2) {
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.event(egui::Event::PointerMoved(at));
    h.run_steps(1);
    for _ in 0..2 {
        h.event(button(true));
        h.event(button(false));
    }
    h.run_steps(5);
}

/// [`layout_mode`] with short steps: a double click's four events take
/// four frames, within 0.3 s.
fn layout_mode_fast() -> Harness<'static, App> {
    layout_mode_in(crate::ui_tests::harness_dt(shop_app(), 0.05))
}

/// The Fields tab's row for field `name`.
fn field_row(h: &Harness<'_, App>, name: &str) -> egui::Pos2 {
    h.get_all_by_role(egui::accesskit::Role::Button)
        .find(|n| n.accesskit_node().label().as_deref() == Some(name))
        .unwrap()
        .rect()
        .center()
}

fn fields_on(h: &Harness<'_, App>, f: u64) -> usize {
    designer(h)
        .layout
        .objects
        .iter()
        .filter(|o| o.kind == fmp12::layouts::kind::FIELD && o.field.map(|x| x.1) == Some(f))
        .count()
}

fn field_id(h: &Harness<'_, App>, name: &str) -> u64 {
    let d = h.state().doc.as_ref().unwrap();
    let to = (designer(h).layout.table_occurrence & 0xFFF) as u32;
    d.db.table_of(to)
        .unwrap()
        .fields
        .iter()
        .find(|f| f.name == name)
        .unwrap()
        .id
        .into()
}

/// Book A5: the Objects pane's Fields tab. Click one field, Ctrl-click a
/// second, drag them onto the layout: two fields with their labels, at
/// the drop point, one « Nouveau » step; View › Objects › Fields Tab
/// shows the tab.
#[test]
fn fields_tab_drag_onto_layout() {
    let mut h = layout_mode();
    h.state_mut().designer.as_mut().unwrap().objects_tab = 1;
    h.run_steps(1);
    h.state_mut().designer.as_mut().unwrap().objects_tab = 0;
    h.run_steps(2);
    let (size, cid) = (field_id(&h, "Size"), field_id(&h, "ClientId"));
    let (n_size, n_cid) = (fields_on(&h, size), fields_on(&h, cid));
    let n0 = designer(&h).layout.objects.len();
    let r = field_row(&h, "Size");
    click_with(&mut h, r, egui::Modifiers::NONE);
    let r = field_row(&h, "ClientId");
    click_with(&mut h, r, egui::Modifiers::COMMAND);
    let o = designer(&h).canvas_origin;
    let top = designer(&h)
        .layout
        .parts
        .iter()
        .find(|p| p.kind == 4)
        .unwrap()
        .top as f32;
    let drop = o + egui::vec2(300.0, top + 30.0);
    let r = field_row(&h, "Size");
    drag_with(&mut h, r, drop, egui::Modifiers::NONE);
    assert_eq!(fields_on(&h, size), n_size + 1, "Size dropped");
    assert_eq!(fields_on(&h, cid), n_cid + 1, "ClientId dropped");
    // Two fields and two labels.
    assert_eq!(designer(&h).layout.objects.len(), n0 + 4);
    let lefts: Vec<f64> = designer(&h)
        .layout
        .objects
        .iter()
        .filter(|o| o.kind == fmp12::layouts::kind::FIELD)
        .filter(|o| designer(&h).selection().contains(&o.id))
        .map(|o| o.bounds.left)
        .collect();
    assert_eq!(lefts.len(), 2);
    assert!(lefts.iter().all(|l| (l - 300.0).abs() <= 2.0), "{lefts:?}");
    let steps = h.state_mut().designer.as_mut().unwrap().undo_steps();
    assert_eq!(steps.0, Some(Action::New));
}

/// Book A6: an Alt-drag (or Ctrl-drag) of a field drags a copy; the
/// original stays (one « Nouveau » step).
#[test]
fn alt_drag_duplicates() {
    for m in [egui::Modifiers::ALT, egui::Modifiers::COMMAND] {
        let mut h = layout_mode();
        let b = designer(&h)
            .layout
            .objects
            .iter()
            .find(|o| o.id == 100)
            .unwrap()
            .bounds
            .clone();
        let n0 = designer(&h).layout.objects.len();
        let o = designer(&h).canvas_origin;
        let a = o + egui::vec2(b.left as f32 + 20.0, b.top as f32 + 10.0);
        drag_with(&mut h, a, a + egui::vec2(0.0, 60.0), m);
        let ds = designer(&h);
        assert_eq!(ds.layout.objects.len(), n0 + 1, "{m:?}: a copy");
        let orig = ds.layout.objects.iter().find(|o| o.id == 100).unwrap();
        assert_eq!(orig.bounds, b, "the original stays");
        let copy = ds.selection()[0];
        assert_ne!(copy, 100);
        let c = ds.layout.objects.iter().find(|o| o.id == copy).unwrap();
        assert_eq!((c.field, c.bounds.top - b.top), (orig.field, 60.0));
        let steps = h.state_mut().designer.as_mut().unwrap().undo_steps();
        assert_eq!(steps.0, Some(Action::New));
    }
}

/// Book A6: a double-click on a field opens Specify Field; picking
/// another field and OK changes the object's field (« Formatage »).
/// Inside a group, the first double-click selects the object.
#[test]
fn double_click_field_and_group_member() {
    let mut h = layout_mode_fast();
    let size = field_id(&h, "Size");
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.select([101, 102]);
    ds.group();
    h.run_steps(1);
    let b = designer(&h)
        .layout
        .objects
        .iter()
        .find(|o| o.id == 100)
        .unwrap()
        .bounds
        .clone();
    let o = designer(&h).canvas_origin;
    let at = o + egui::vec2(b.left as f32 + 20.0, b.top as f32 + 10.0);
    double_click(&mut h, at);
    assert!(
        h.query_by_label(tr("Create label")).is_some(),
        "Specify Field opens"
    );
    h.get_all_by_label("Size").last().unwrap().click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let ds = designer(&h);
    let f = ds
        .layout
        .objects
        .iter()
        .find(|o| o.id == 100)
        .unwrap()
        .field;
    assert_eq!(f.map(|x| x.1), Some(size));
    let steps = h.state_mut().designer.as_mut().unwrap().undo_steps();
    assert_eq!(steps.0, Some(Action::Format));
    // The group: a click picks it, a double-click its member under the pointer.
    let b = designer(&h)
        .layout
        .objects
        .iter()
        .find(|o| o.id == 102)
        .unwrap();
    let b = designer(&h).layout.absolute(b);
    let at = o + egui::vec2(b.left as f32 + 20.0, b.top as f32 + 10.0);
    click_with(&mut h, at, egui::Modifiers::NONE);
    let g = designer(&h).selection();
    let kind = |h: &Harness<'_, App>, id: u64| {
        designer(h)
            .layout
            .objects
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .kind
    };
    assert_eq!(g.len(), 1);
    assert_eq!(
        kind(&h, g[0]),
        8, // a group (`design::kind::GROUP`)
        "a click picks the group"
    );
    double_click(&mut h, at);
    assert_eq!(designer(&h).selection(), vec![102]);
}

/// Book A10: Always lock layout tools keeps the tool after drawing; so
/// does a double-click on the tool.
#[test]
fn locked_tools_stay() {
    let draw = |h: &mut Harness<'_, App>| {
        drag_canvas(h, (400.0, 20.0), (460.0, 40.0));
        designer(h).current_tool()
    };
    let mut h = layout_mode_fast();
    h.get_by_label(tr("Shape tool")).click();
    h.run_steps(2);
    assert_eq!(draw(&mut h), design::Tool::Select, "unlocked by default");
    // Double-click on the tool.
    let r = h.get_by_label(tr("Shape tool")).rect().center();
    double_click(&mut h, r);
    assert_eq!(draw(&mut h), design::Tool::Rect, "double-click locks");
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    // The preference.
    let mut p = crate::prefs::get();
    p.extra.insert("lock_tools".into(), "true".into());
    crate::prefs::set(p.clone());
    h.get_by_label(tr("Shape tool")).click();
    h.run_steps(2);
    let tool = draw(&mut h);
    p.extra.remove("lock_tools");
    crate::prefs::set(p);
    assert_eq!(tool, design::Tool::Rect, "Always lock layout tools");
}

/// LAY-04 v1.2: [`shop_app`] with a new layout « Fresh » (BaseCraft's
/// theme) holding field objects whose field 5 are `styles` in turn (each
/// may name a style to save into the theme, which the object then
/// has); opened on that layout. Returns the app, the layout and
/// the objects' ids.
fn styled_app(styles: &[(fmstore::themes::ObjectStyle, Option<&str>)]) -> (App, u32, Vec<u32>) {
    use fmstore::layouts as fl;
    use fmstore::themes as th;
    let mut app = shop_app();
    let d = app.doc.as_mut().unwrap();
    let occ = d.layouts[app.layout].table_occurrence as u32;
    let op = design::LayoutOp::New {
        name: "Fresh".into(),
        to: occ & 0xFFF,
    };
    let i = design::run_layout_op(d, app.layout, &op).unwrap();
    let (id, body) = (d.layouts[i].id, &d.layouts[i].parts);
    let top = body.iter().find(|p| p.kind == 4).unwrap().top + 10.0;
    let field = d.db.table_of(occ & 0xFFF).unwrap().fields[0].id;
    let mut bytes = d.file.bytes().to_vec();
    let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
    let fr = fmstore::scripts::FieldRef {
        occurrence: occ,
        field,
    };
    let mut ids = vec![];
    for (n, (style, save)) in styles.iter().enumerate() {
        let t = top + 30.0 * n as f64;
        let b = fl::Bounds {
            top: t,
            left: 20.0,
            bottom: t + 22.0,
            right: 200.0,
        };
        let rec = fl::field_record(b, fr, fl::DISPLAY_EDIT, None);
        let o = fl::add_object(&mut bytes, id, rec, fl::Place::Auto, who, st).unwrap();
        th::set_object_style(&mut bytes, id, o, style, who, st).unwrap();
        if let Some(name) = save {
            th::save_style_to_theme(&mut bytes, id, o, name, who, st).unwrap();
        }
        ids.push(o);
    }
    app.open("Shop".into(), bytes);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.id == id).unwrap();
    (app, id, ids)
}

/// A field style with `prop` = `rgba` in block (`part`, `state`).
fn override_style(at: (u64, u64), prop: u64, rgba: [f64; 4]) -> fmstore::themes::ObjectStyle {
    let mut s = fmstore::themes::ObjectStyle::default_for(fmstore::themes::CLASS_FIELD);
    let p = fmstore::layouts::Prop::Color(rgba);
    match at {
        (1, 1) => s.local.insert(prop, p),
        _ => s.states.entry(at).or_default().insert(prop, p),
    };
    s
}

/// The menu item labelled `en` (translated): whether it is enabled.
fn item_enabled(h: &Harness<'_, App>, en: &'static str) -> bool {
    !h.get_by_label(tr(en)).accesskit_node().is_disabled()
}

/// Types `text` in the only text box of window `title` (its text
/// replaced), then OK.
fn name_dialog(h: &mut Harness<'_, App>, title: &'static str, text: &str) {
    // A new window's first frame is its sizing pass.
    h.run_steps(2);
    window(h, tr(title))
        .unwrap()
        .get_by_role(egui::accesskit::Role::TextInput)
        .click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text(text.into()));
    h.run_steps(2);
    window(h, tr(title)).unwrap().get_by_label(tr("OK")).click();
    h.run_steps(3);
    assert!(window(h, tr(title)).is_none(), "{title} still open");
}

/// LAY-04 v1.2 §2.7 (T14–T17) in Layout mode's Inspector › Styles: the
/// style menu's enabled states; *Restaurer modif. dans Style* drops a
/// hover text override (T14); *Enreg. sous Nv style…* through
/// *Définir le nom du style* leaves the theme with changes (`Name*`); a
/// theme style row clicked gives 5.2 / 5.4 and drops a fill (T15); the
/// theme menu's states, *Enreg. sous nv thème…* `ThX` (the layout only
/// switches, T16) and *Renommer thème…* `ThY` (T17); File › Save writes
/// them.
#[test]
fn lay04_style_and_theme_menus() {
    use fmstore::themes as th;
    let red = [1.0, 0.0, 0.0, 1.0];
    let hover = override_style((3, 2), fmstore::layouts::PROP_TEXT_COLOR, red);
    let fill = override_style((1, 1), fmstore::layouts::PROP_FILL, red);
    let (app, lid, ids) = styled_app(&[
        (hover, None),
        (fill.clone(), None),
        (fill.clone(), Some("St1")),
        (fill, None),
    ]);
    let others: Vec<(u32, Option<u32>)> = {
        let d = app.doc.as_ref().unwrap();
        (fmstore::layouts::read_layouts(d.file.bytes()).unwrap())
            .into_iter()
            .filter(|(id, _)| *id != lid)
            .map(|(id, l)| (id, l.theme))
            .collect()
    };
    let mut h = layout_mode_in(harness_for(app));
    let select = |h: &mut Harness<'_, App>, id: u32| {
        h.state_mut()
            .designer
            .as_mut()
            .unwrap()
            .select([u64::from(id)]);
        h.run_steps(2);
    };
    let rules = |h: &Harness<'_, App>, id: u32| {
        let o = designer(h)
            .layout
            .objects
            .iter()
            .find(|o| o.id == u64::from(id));
        fmp12::theme::ObjectStyle::parse(&o.unwrap().style_raw)
    };
    let menu = |h: &mut Harness<'_, App>, which: &'static str| {
        h.get_by_label(crate::design::panes::t(which)).click();
        h.run_steps(2);
    };
    // Escape closes the menu, and may clear the selection: kept.
    let close = |h: &mut Harness<'_, App>| {
        let sel = designer(h).selection();
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        h.state_mut().designer.as_mut().unwrap().select(sel);
        h.run_steps(2);
    };
    select(&mut h, ids[0]);
    h.get_by_label(crate::design::panes::t("Styles")).click();
    h.run_steps(2);
    // An object with local overrides (a hover text colour).
    menu(&mut h, "Style menu");
    shot(&mut h, "lay04_style_menu");
    let states = |h: &Harness<'_, App>| {
        [
            "Save Changes to Current Style",
            "Save as New Style…",
            "Rename Style…",
            "Revert Changes to Style",
            "Delete Style",
        ]
        .map(|i| item_enabled(h, i))
    };
    assert_eq!(states(&h), [false, false, true, true, true]);
    // T14: Restaurer modif. dans Style.
    assert!(rules(&h, ids[0]).local.contains_key(&(3, 2)));
    h.get_by_label(tr("Revert Changes to Style")).click();
    h.run_steps(2);
    let keys: Vec<_> = rules(&h, ids[0]).local.into_keys().collect();
    assert_eq!(keys, [(1, 1)]);
    // No local change left: Rename and Delete only.
    menu(&mut h, "Style menu");
    assert_eq!(states(&h), [false, false, true, false, true]);
    close(&mut h);
    // The theme menu with no unsaved change: Rename only.
    let theme_states = |h: &Harness<'_, App>| {
        [
            "Save Changes to Theme",
            "Save as New Theme…",
            "Rename Theme…",
            "Revert Theme Changes",
        ]
        .map(|i| item_enabled(h, i))
    };
    menu(&mut h, "Theme menu");
    assert_eq!(theme_states(&h), [false, false, true, false]);
    close(&mut h);
    // Save as New Style on a filled field: the theme now has changes.
    select(&mut h, ids[1]);
    menu(&mut h, "Style menu");
    assert_eq!(states(&h), [false, true, true, true, true]);
    h.get_by_label(tr("Save as New Style…")).click();
    h.run_steps(2);
    name_dialog(&mut h, "Set Style Name", "St2");
    assert!(rules(&h, ids[1]).name.starts_with("FM-"));
    menu(&mut h, "Theme menu");
    shot(&mut h, "lay04_theme_menu");
    assert_eq!(theme_states(&h), [true, true, false, true]);
    close(&mut h);
    // T15: theme style « St1 » applied to a filled field.
    select(&mut h, ids[3]);
    h.get_all_by_label("St1")
        .find(|n| n.accesskit_node().role() == egui::accesskit::Role::ListItem)
        .unwrap()
        .click();
    h.run_steps(2);
    let st = rules(&h, ids[3]);
    assert!(st.name.starts_with("FM-"));
    assert_eq!(st.local.keys().collect::<Vec<_>>(), [&(1, 1)]);
    // T16: Save as New Theme « ThX »: the layout takes it, no change left.
    let before = designer(&h).layout.theme;
    menu(&mut h, "Theme menu");
    h.get_by_label(tr("Save as New Theme…")).click();
    h.run_steps(2);
    name_dialog(&mut h, "Set Theme Name", "ThX");
    let new = designer(&h).layout.theme;
    assert_ne!(new, before);
    menu(&mut h, "Theme menu");
    assert_eq!(theme_states(&h), [false, false, true, false]);
    // T17: Rename Theme « ThY ».
    h.get_by_label(tr("Rename Theme…")).click();
    h.run_steps(2);
    name_dialog(&mut h, "Set Theme Name", "ThY");
    save_layout(&mut h);
    let out = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    let cat = th::read_theme_catalogue(&out).unwrap();
    let (base, t) = (&cat[&before], &cat[&new]);
    assert_eq!(t.name, "ThY");
    assert_eq!(t.previous_id.as_deref(), Some(base.internal_id.as_str()));
    assert_eq!(t.family, th::CUSTOM_FAMILY);
    let entries = fmstore::layouts::read_layouts(&out).unwrap();
    assert_eq!(entries[&lid].theme, Some(new));
    for (id, theme) in others {
        assert_eq!(entries[&id].theme, theme, "layout {id} kept its theme");
    }
    let objs = fmstore::layouts::read_objects(&out, lid).unwrap();
    let style = |id: u32| th::object_style(objs.get(id).unwrap()).unwrap();
    let zero =
        std::collections::BTreeMap::from([(th::PROP_ROTATION, fmstore::layouts::Prop::Int(0))]);
    let (s0, s3) = (style(ids[0]), style(ids[3]));
    assert!(s0.states.is_empty() && s0.local == zero, "{s0:?}");
    assert_eq!(s3.name.as_deref(), Some("St1"));
    assert!(
        s3.custom.is_some() && s3.local == zero && s3.states.is_empty(),
        "{s3:?}"
    );
}

/// LAY-04 v1.4 §2.9 (T26–T28) in the Inspector › Styles: *Supprimer
/// style* hides the row, marks the theme `*` and is held by the layout's
/// key `21` (saved with the layout, the theme unchanged); *Restaurer
/// modifications thème* empties it; *Enreg. modif. dans thème* asks, then
/// drops the style from the theme and empties key `21`.
#[test]
fn lay04_delete_style_and_theme_changes() {
    use fmstore::themes as th;
    let fill = override_style((1, 1), fmstore::layouts::PROP_FILL, [1.0, 0.0, 0.0, 1.0]);
    let (app, lid, ids) = styled_app(&[(fill.clone(), Some("St1")), (fill, None)]);
    let mut h = layout_mode_in(harness_for(app));
    let select = |h: &mut Harness<'_, App>| {
        let ds = h.state_mut().designer.as_mut().unwrap();
        ds.select([u64::from(ids[0])]);
        h.run_steps(2);
    };
    let menu = |h: &mut Harness<'_, App>, which: &'static str| {
        h.get_by_label(crate::design::panes::t(which)).click();
        h.run_steps(2);
    };
    let rows = |h: &Harness<'_, App>| {
        h.query_all_by_label("St1")
            .filter(|n| n.accesskit_node().role() == egui::accesskit::Role::ListItem)
            .count()
    };
    let theme_states = |h: &Harness<'_, App>| {
        [
            "Save Changes to Theme",
            "Save as New Theme…",
            "Rename Theme…",
            "Revert Theme Changes",
        ]
        .map(|i| item_enabled(h, i))
    };
    let saved = |h: &mut Harness<'_, App>| {
        save_layout(h);
        let out = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
        let file = fmp12::File::from_bytes(out.clone()).unwrap();
        let l = fmp12::layouts::layouts(&file).unwrap();
        let raw = l.into_iter().find(|l| l.id == lid).unwrap().styles_raw;
        (out, raw)
    };
    select(&mut h);
    h.get_by_label(crate::design::panes::t("Styles")).click();
    h.run_steps(2);
    assert_eq!(rows(&h), 1);
    let key = fmp12::theme::ObjectStyle::parse(
        &designer(&h)
            .layout
            .objects
            .iter()
            .find(|o| o.id == u64::from(ids[0]))
            .unwrap()
            .style_raw,
    )
    .name;
    let theme = designer(&h).layout.theme;
    let cat = |b: &[u8]| th::read_theme_catalogue(b).unwrap().remove(&theme).unwrap();
    let before = cat(h.state().doc.as_ref().unwrap().file.bytes());
    // T26.
    menu(&mut h, "Style menu");
    h.get_by_label(tr("Delete Style")).click();
    h.run_steps(2);
    assert_eq!(rows(&h), 0);
    assert!(designer(&h).theme_dirty());
    menu(&mut h, "Theme menu");
    assert_eq!(theme_states(&h), [true, true, false, true]);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    let (out, raw) = saved(&mut h);
    assert_eq!(th::deleted_styles(&raw).first().map(|x| &x.0), Some(&key));
    assert_eq!(cat(&out), before, "the theme entry is not changed");
    // T27.
    select(&mut h);
    menu(&mut h, "Theme menu");
    h.get_by_label(tr("Revert Theme Changes")).click();
    h.run_steps(2);
    assert_eq!(rows(&h), 1);
    assert!(!designer(&h).theme_dirty());
    let (_, raw) = saved(&mut h);
    assert!(raw.is_empty());
    // T28.
    select(&mut h);
    menu(&mut h, "Style menu");
    h.get_by_label(tr("Delete Style")).click();
    h.run_steps(2);
    menu(&mut h, "Theme menu");
    h.get_by_label(tr("Save Changes to Theme")).click();
    h.run_steps(3);
    h.get_by_label(tr(
        "Changes will apply to all layouts using this theme. This action cannot be undone.",
    ));
    h.get_all_by_label(tr("Save")).last().unwrap().click();
    h.run_steps(3);
    assert!(!designer(&h).theme_dirty());
    let (out, raw) = saved(&mut h);
    assert!(raw.is_empty());
    let after = cat(&out);
    assert_eq!((after.id, &after.name), (before.id, &before.name));
    let gone = |t: &th::Theme| {
        t.styles()
            .unwrap()
            .iter()
            .all(|s| s.custom.as_ref() != Some(&key))
    };
    assert!(!gone(&before) && gone(&after));
    select(&mut h);
    menu(&mut h, "Theme menu");
    assert_eq!(theme_states(&h), [false, false, true, false]);
}

/// LAY-04 v1.2 §2.6 in Browse mode: a field whose overrides fill it red
/// on hover and blue with the focus is drawn white, red under the
/// pointer, blue once clicked into.
#[test]
fn lay04_hover_and_focus_drawn() {
    let red = [1.0, 0.0, 0.0, 1.0];
    let mut s = override_style((1, 2), fmstore::layouts::PROP_FILL, red);
    let blue = fmstore::layouts::Prop::Color([0.0, 0.0, 1.0, 1.0]);
    s.states
        .entry((1, 4))
        .or_default()
        .insert(fmstore::layouts::PROP_FILL, blue);
    let (app, _, _) = styled_app(&[(s, None)]);
    let mut h = harness_for(app);
    h.run_steps(3);
    let input = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .find(crate::ui_tests::below_toolbar)
        .unwrap()
        .rect();
    let fills = |h: &Harness<'_, App>| -> Vec<egui::Color32> {
        h.output()
            .shapes
            .iter()
            .filter_map(|c| match &c.shape {
                egui::Shape::Rect(r)
                    if r.rect.contains(input.center()) && r.rect.width() < 250.0 =>
                {
                    Some(r.fill)
                }
                _ => None,
            })
            .collect()
    };
    let away = input.center() + egui::vec2(0.0, 300.0);
    h.event(egui::Event::PointerMoved(away));
    h.run_steps(2);
    let normal = fills(&h);
    assert!(normal.contains(&egui::Color32::WHITE), "{normal:?}");
    assert!(!normal.contains(&egui::Color32::RED), "{normal:?}");
    h.event(egui::Event::PointerMoved(input.center()));
    h.run_steps(2);
    shot(&mut h, "lay04_hover");
    let over = fills(&h);
    assert!(over.contains(&egui::Color32::RED), "{over:?}");
    click_at(&mut h, input.center());
    h.event(egui::Event::PointerMoved(away));
    h.run_steps(2);
    let focus = fills(&h);
    assert!(focus.contains(&egui::Color32::BLUE), "{focus:?}");
}

/// LAY-13 §2.1: Insert › Field/Control › Drop-down List opens Specify
/// Field with Create label on; a field picked and OK make a drop-down
/// list of it with its label, both selected.
#[test]
fn insert_field_control_through_the_dialog() {
    let mut h = layout_mode_fast();
    let size = field_id(&h, "Size");
    let ds = h.state_mut().designer.as_mut().unwrap();
    // A click first: with none there is no label (LAY-13 v1.1 §2.3).
    ds.set_place(egui::pos2(500.0, 100.0));
    ds.open_insert_control(1);
    h.run_steps(2);
    assert!(
        h.query_by_label(tr("Create label")).is_some(),
        "Specify Field opens"
    );
    h.get_all_by_label("Size").last().unwrap().click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let ds = designer(&h);
    let sel = ds.selection();
    let o = ds
        .layout
        .objects
        .iter()
        .find(|o| sel.contains(&o.id) && o.kind == fmp12::layouts::kind::FIELD)
        .unwrap();
    assert_eq!((o.display, o.field.map(|f| f.1)), (1, Some(size)));
    assert!(o.label_key.is_some_and(|k| sel.contains(&k)));
}

/// LAY-09 v1.10 §2.1.1 (P18): Insert › Merge Field… opens Specify Field
/// with Create label greyed and unchecked and OK greyed until a field is
/// picked; OK with nothing selected makes a text object holding the
/// merge field.
#[test]
fn insert_merge_field_dialog() {
    let mut h = layout_mode_fast();
    let n = designer(&h).layout.objects.len();
    h.state_mut().designer.as_mut().unwrap().open_merge_field();
    h.run_steps(2);
    let label = h.get_by_label(tr("Create label"));
    assert!(label.accesskit_node().is_disabled(), "P18 greyed");
    assert_ne!(
        label.accesskit_node().toggled(),
        Some(egui::accesskit::Toggled::True),
        "P18 unchecked"
    );
    assert!(
        h.get_by_label("OK").accesskit_node().is_disabled(),
        "P18 OK"
    );
    h.get_all_by_label("Size").last().unwrap().click();
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    let ds = designer(&h);
    assert_eq!(ds.layout.objects.len(), n + 1);
    let t = ds.layout.objects.iter().find(|o| {
        o.text
            .as_deref()
            .is_some_and(|t| t.starts_with("<<\u{1}\u{1}\u{e}"))
    });
    assert!(t.is_some(), "a merge field text object");
}

/// Set Tab Order's panel (VIS-78): the button `label` (the layout's own
/// panes may have one of the same name).
fn tab_panel_button(h: &mut Harness<'_, App>, label: &str) {
    h.get_all_by_label(label)
        .rfind(|n| n.accesskit_node().role() == egui::accesskit::Role::Button)
        .unwrap()
        .click();
    h.run_steps(2);
}

/// A click on the tab-order arrow of `id` (VIS-78b §4: a field's left of
/// it, the popover button's over it).
fn click_arrow(h: &mut Harness<'_, App>, id: u64) {
    let d = designer(h);
    let o = d.layout.objects.iter().find(|o| o.id == id).unwrap();
    let b = d.layout.absolute(o);
    let dx = if o.kind == fmp12::layouts::kind::POPOVER_BUTTON {
        25.0
    } else {
        -12.0
    };
    let at = d.canvas_origin + egui::vec2(b.left as f32 + dx, b.top as f32 + 11.0);
    click_at(h, at);
}

fn tab_nums(h: &Harness<'_, App>) -> Vec<(u64, u32)> {
    let t = designer(h).tab_edit().unwrap();
    t.iter().map(|(k, v)| (*k, *v)).collect()
}

/// Layouts › Set Tab Order… on the Invoices layout.
fn open_tab_order(h: &mut Harness<'_, App>) {
    h.get_by_label(tr("Layouts")).click();
    h.run_steps(2);
    h.get_by_label(tr("Set Tab Order…")).click();
    h.run_steps(3);
}

/// LAY-06 v1.10 §2.2.1: Set Tab Order drawn as FileMaker's arrows. Tout
/// effacer; clicks number the empty arrows 1, 2, 3; typing renumbers
/// (the ones between shift), an out-of-range number stays as typed,
/// erasing takes an object out, a letter is ignored, Tab goes to the
/// next number; Ajouter restant in reading order; Supprimer without
/// renumbering; OK compacts to 1…n. Saved: key 15 of the layout node
/// (§2.3); reopened, Tab in Browse mode follows it.
#[test]
fn tab_order_arrows_journey() {
    let mut h = layout_mode();
    // A popover button (its arrow points left), its panel closed.
    let app = h.state_mut();
    let ds = app.designer.as_mut().unwrap();
    // A click first: with none it lands right of the layout (APP-09 v1.2).
    ds.set_place(egui::pos2(20.0, 20.0));
    ds.insert_now(crate::design::Tool::PopoverButton);
    ds.controls.popover = None;
    let pb = ds.selection()[0];
    h.run_steps(2);
    let (cid, cname, size) = (100, 101, 102);
    open_tab_order(&mut h);
    shot(&mut h, "lay06_tab_order_open");
    assert!(designer(&h).tab_order_open());
    tab_panel_button(&mut h, tr("Clear All"));
    assert!(tab_nums(&h).is_empty());
    // A click outside any arrow does nothing.
    let o = designer(&h).canvas_origin;
    click_at(&mut h, o + egui::vec2(600.0, 400.0));
    assert!(tab_nums(&h).is_empty());
    for id in [size, cid, cname] {
        click_arrow(&mut h, id);
    }
    assert_eq!(tab_nums(&h), [(cid, 2), (cname, 3), (size, 1)]);
    // A numbered arrow keeps its number; 1 typed moves it first.
    click_arrow(&mut h, cname);
    h.event(egui::Event::Text("1".into()));
    h.run_steps(1);
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    assert_eq!(tab_nums(&h), [(cid, 3), (cname, 1), (size, 2)]);
    // Tab went to the arrow numbered after 3 before the edit: round to 1.
    let sel = |h: &Harness<'_, App>| designer(h).tab_selected();
    assert_eq!(sel(&h), Some(size));
    // 9 is past the count: shown as typed, nothing else moves.
    h.event(egui::Event::Text("9".into()));
    h.run_steps(1);
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    assert_eq!(tab_nums(&h), [(cid, 3), (cname, 1), (size, 9)]);
    assert_eq!(sel(&h), Some(cid));
    // The number erased: out of the order, the others kept.
    h.key_press(egui::Key::Backspace);
    h.run_steps(1);
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    assert_eq!(tab_nums(&h), [(cname, 1), (size, 9)]);
    assert_eq!(sel(&h), Some(size));
    // A letter is ignored; Enter keeps the arrow selected.
    h.event(egui::Event::Text("a".into()));
    h.run_steps(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(tab_nums(&h), [(cname, 1), (size, 9)]);
    assert_eq!(sel(&h), Some(size));
    // Ajouter restant (Objets): the others in reading order, after 9.
    tab_panel_button(&mut h, tr("Add"));
    assert_eq!(tab_nums(&h), [(cid, 11), (cname, 1), (size, 9), (pb, 10)]);
    // Supprimer (Toutes les rubriques): the button keeps its 10.
    tab_panel_button(&mut h, tr("Remove"));
    assert_eq!(tab_nums(&h), [(pb, 10)]);
    // Ajouter restant, Rubriques uniquement.
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some(tr("Objects")))
        .unwrap()
        .click();
    h.run_steps(2);
    h.get_by_label(tr("Fields only")).click();
    h.run_steps(2);
    tab_panel_button(&mut h, tr("Add"));
    assert_eq!(tab_nums(&h), [(cid, 11), (cname, 12), (size, 13), (pb, 10)]);
    click_arrow(&mut h, size);
    h.event(egui::Event::Text("1".into()));
    h.run_steps(1);
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    assert_eq!(tab_nums(&h), [(cid, 12), (cname, 13), (size, 1), (pb, 11)]);
    shot(&mut h, "lay06_tab_order_edited");
    // OK: 1…n in the order shown, no alert.
    tab_panel_button(&mut h, "OK");
    assert!(!designer(&h).tab_order_open());
    let order = vec![size, pb, cid, cname];
    assert_eq!(designer(&h).layout.tab_order, order);
    save_layout(&mut h);
    let lid = h.state().doc.as_ref().unwrap().layouts[h.state().layout].id;
    let out = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    // Key 15: `0001`… = `00 02 01` + the object's id + `00000000 01`.
    let at = [
        vec![4],
        vec![5],
        fmstore::tables::key_number(lid).unwrap(),
        vec![0x15],
    ];
    let mut stored: Vec<(Vec<u8>, Vec<u8>)> = fmstore::tree::scan_items(&out)
        .unwrap()
        .into_iter()
        .filter(|(k, _)| k.full.len() == 5 && k.full[..4] == at)
        .map(|(k, v)| (k.full[4].clone(), v))
        .collect();
    stored.sort();
    let want: Vec<(Vec<u8>, Vec<u8>)> = (1u16..)
        .zip(&order)
        .map(|(pos, id)| {
            let mut v = vec![0, 2];
            v.extend(fmstore::tables::id_value(*id as u32).unwrap());
            v.extend([0, 0, 0, 0, 1]);
            (pos.to_be_bytes().to_vec(), v)
        })
        .collect();
    assert_eq!(stored, want);
    assert_eq!(
        stored[2].1,
        [0, 2, 1, 100, 0, 0, 0, 0, 1],
        "000201640000000001"
    );
    // Reopened: the order, and Tab in Browse mode loops through the
    // fields in it.
    let mut app = App::default();
    app.open("Shop".into(), out);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.id == lid).unwrap();
    assert_eq!(d.layouts[app.layout].tab_order, order);
    let mut h = harness_for(app);
    h.run_steps(3);
    // In the first field of the order, entered as a click enters it.
    h.ctx
        .data_mut(|x| x.insert_temp(crate::objects::focus_id(), size));
    h.run_steps(3);
    assert_eq!(h.state().objs.focus, Some(size));
    for want in [cid, cname, size, cid] {
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
        assert_eq!(h.state().objs.focus, Some(want));
    }
}

/// LAY-06 v1.10 §2.2.1: Annuler drops every change; the saved file is
/// the same, byte for byte.
#[test]
fn tab_order_cancel_leaves_file() {
    let mut h = layout_mode();
    save_layout(&mut h);
    let before = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    let order = designer(&h).layout.tab_order.clone();
    open_tab_order(&mut h);
    click_arrow(&mut h, 101);
    h.event(egui::Event::Text("1".into()));
    h.run_steps(1);
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    tab_panel_button(&mut h, tr("Clear All"));
    click_arrow(&mut h, 102);
    tab_panel_button(&mut h, tr("Cancel"));
    assert!(!designer(&h).tab_order_open());
    assert_eq!(designer(&h).layout.tab_order, order);
    save_layout(&mut h);
    let after = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    assert!(before == after, "Annuler changed the file");
}

/// Every control of Layout mode that takes a click or the keyboard has a
/// name for screen readers: the toolbars and the Inspector's four tabs,
/// with nothing, each kind of object and two objects selected.
#[test]
fn layout_mode_controls_have_names() {
    use design::Tool;
    let mut h = layout_mode_fast();
    let app = h.state_mut();
    let (ds, d) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    ds.set_place(egui::pos2(300.0, 100.0));
    ds.insert_new_text("Words".into(), 0);
    for k in [4, 5, 7] {
        ds.insert_shape(k);
    }
    for tool in [Tool::PopoverButton, Tool::ButtonBar, Tool::SlideControl] {
        ds.insert_now(tool);
    }
    let rect = |top| fmp12::layouts::Bounds {
        top,
        left: 300.0,
        bottom: top + 60.0,
        right: 500.0,
    };
    let to = (ds.layout.table_occurrence & 0xFFF) as u32;
    ds.insert_portal(d, rect(200.0), to, 2, &[]);
    ds.insert_tab_control(rect(300.0), &["A".into(), "B".into()]);
    h.run_steps(2);
    let mut kinds = std::collections::BTreeSet::new();
    let objects = &designer(&h).layout.objects;
    let mut picks: Vec<Vec<u64>> = (objects.iter())
        .filter(|o| kinds.insert(o.kind))
        .map(|o| vec![o.id])
        .collect();
    picks.push(objects[..2].iter().map(|o| o.id).collect());
    picks.push(vec![]);
    assert!(kinds.len() > 9, "{kinds:?}");
    let mut found = std::collections::BTreeSet::new();
    for ids in picks {
        let kind = |i: &u64| designer(&h).layout.objects.iter().find(|o| o.id == *i);
        let what: Vec<u64> = ids.iter().filter_map(kind).map(|o| o.kind).collect();
        for tab in ["Position", "Styles", "Appearance", "Data"] {
            let ds = h.state_mut().designer.as_mut().unwrap();
            ds.select(ids.clone());
            h.run_steps(2);
            h.get_by_label(crate::design::panes::t(tab)).click();
            h.run_steps(3);
            let bad = crate::ui_tests::unnamed(&h);
            found.extend(bad.into_iter().map(|b| format!("{what:?} {tab}: {b}")));
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}
