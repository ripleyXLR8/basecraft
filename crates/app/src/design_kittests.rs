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
    // 400 × 200 where the drag began; the series' default name stored.
    let b = &(designer(&h).layout.objects.iter())
        .find(|o| o.id == id)
        .unwrap()
        .bounds;
    assert_eq!(
        (b.left, b.top, b.right, b.bottom),
        (20.0, 140.0, 420.0, 340.0)
    );
    let name = c.calc(fmstore::charts::series_name(1)).unwrap();
    let name = design::objects::calc_text(h.state().doc.as_ref().unwrap(), &name.source);
    assert_eq!(name, if fr { "\"Série 1\"" } else { "\"Series 1\"" });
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

/// VIS-48 §5: Done is Chart Setup's default button: Enter presses it, also
/// from a text box, whose text is kept.
#[test]
fn enter_closes_chart_setup() {
    let mut h = charts_layout();
    let id = designer(&h)
        .layout
        .objects
        .iter()
        .find(|o| o.chart.is_some());
    let id = id.unwrap().id;
    let fr = crate::i18n::french();
    let done = if fr { "Fin" } else { "Done" };
    chart_setup(&mut h, id);
    assert!(h.query_by_label(done).is_some());
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.query_by_label(done).is_none());
    chart_setup(&mut h, id);
    let title = if fr {
        "Titre du graphique"
    } else {
        "Chart title"
    };
    let at = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .find(|n| n.accesskit_node().label().as_deref() == Some(title))
        .unwrap()
        .rect()
        .center();
    type_at(&mut h, at, "\"Zebra\"");
    h.key_press(egui::Key::Enter);
    h.run_steps(3);
    assert!(h.query_by_label(done).is_none());
    let doc = h.state().doc.as_ref().unwrap();
    let c = chart_of(&h, id);
    let title = c.calcs.iter().find(|k| k.0 == fmstore::charts::TITLE);
    let text = design::objects::calc_text(doc, &title.unwrap().1.source);
    assert!(text.contains("Zebra"), "{text}");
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

/// The *Bulles* boxes' name.
fn bubble_box(en: &'static str) -> &'static str {
    match en {
        "X-axis data" if crate::i18n::french() => "Données de l’axe X",
        _ => tr(en),
    }
}

/// Chart Setup's list of series: from the one shown, `from`, to `to`.
fn pick_series(h: &mut Harness<'_, App>, from: u8, to: u8) {
    let word = if crate::i18n::french() {
        "Série"
    } else {
        "Series"
    };
    let name = |k: u8| format!("{word} {k}");
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some(name(from).as_str()))
        .unwrap()
        .click();
    h.run_steps(2);
    h.get_by_label(&name(to)).click();
    h.run_steps(2);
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
    let leftover = chart_of(&h, 11).calc(fmstore::charts::X_DATA).cloned();
    chart_setup(&mut h, 11);
    // (A series is added after the one shown.)
    pick_series(&mut h, 1, 2);
    for (k, v) in [(3, "31"), (4, "41")] {
        h.get_by_label(l("Add Y Series", "Ajouter une série de Y"))
            .click();
        h.run_steps(2);
        retype(&mut h, y, v);
        if k == 3 {
            retype(&mut h, bubble_box("X-axis data"), "33");
            retype(&mut h, bubble_box("Radius data"), "35");
            retype(&mut h, bubble_box("Label data"), "36");
        }
    }
    // The first series, by the list, then « − ».
    pick_series(&mut h, 4, 1);
    h.get_by_label("−").click();
    h.run_steps(2);
    retype(&mut h, bubble_box("Radius data"), "99");
    chart_done(&mut h);
    let c = saved_bubbles(&mut h);
    // The X data of the types before *Bulles* stays (CHT-01 §2.4).
    assert_eq!(c.calc(fmstore::charts::X_DATA), leftover.as_ref());
    let named = |k: u8| format!("\"{} {k}\"", l("Series", "Série"));
    let (third, fourth) = (named(3), named(4));
    let mut want: Vec<(u16, String)> = [
        (1, ["21", "22", "23", "24", "99", "26"]),
        (2, ["31", &third, "33", "", "35", "36"]),
        (3, ["41", &fourth, "", "", "", ""]),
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

/// The Y axis' limits (CHT-02 v1.6 §2.8) of a
/// two-series chart: Done keeps them, unchanged and with one more series.
#[test]
fn chart_limits_are_kept_by_setup() {
    let mut h = charts_layout();
    let limits = [calc_from(&h, "10"), calc_from(&h, "200")];
    let ds = h.state_mut().designer.as_mut().unwrap();
    let o = ds.layout.objects.iter_mut().find(|o| o.id == 2).unwrap();
    let c = o.chart.as_mut().unwrap();
    for (sub, k) in c.y_limit_subs().into_iter().zip(&limits) {
        c.set_calc(sub, Some(k.clone()));
    }
    let s = c.settings.as_mut().unwrap();
    s.set_y_minimum(true).unwrap();
    s.set_y_maximum(true).unwrap();
    let before = chart_of(&h, 2);
    chart_setup(&mut h, 2);
    chart_done(&mut h);
    assert_eq!(chart_of(&h, 2), before);
    chart_setup(&mut h, 2);
    let fr = crate::i18n::french();
    let l = |en: &'static str, f: &'static str| if fr { f } else { en };
    h.get_by_label(l("Add Y Series", "Ajouter une série de Y"))
        .click();
    h.run_steps(2);
    retype(&mut h, l("Y-axis data", "Données de l’axe Y"), "3");
    chart_done(&mut h);
    let c = chart_of(&h, 2);
    assert_eq!(c.series_count(), 3);
    assert_eq!(c.y_limits(), [Some(&limits[0]), Some(&limits[1])]);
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
    let radius = bubble_box("Radius data");
    let shown = |h: &Harness<'_, App>| {
        h.get_all_by_role(egui::accesskit::Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some(radius))
            .unwrap()
            .accesskit_node()
            .value()
    };
    assert_eq!(shown(&h).as_deref(), Some("7"));
    chart_done(&mut h);
    assert_eq!(chart_of(&h, 11), before);
    chart_setup(&mut h, 11);
    retype(&mut h, radius, "");
    chart_done(&mut h);
    let c = saved_bubbles(&mut h);
    let want = [
        (y_data(1), "1"),
        (y_data(2), "2"),
        (bubble_radius(2, 2), "7"),
    ];
    assert_eq!(chart_calcs(&h, &c), want.map(|(k, s)| (k, s.to_string())));
}

/// « Ajouter une série de Y » puts the new series after the one shown
/// (CHT-01 H11: 1, 3, 2).
#[test]
fn chart_series_added_after_the_one_shown() {
    let mut h = charts_layout();
    let old = chart_of(&h, 2).series_list();
    chart_setup(&mut h, 2);
    let fr = crate::i18n::french();
    let l = |en: &'static str, f: &'static str| if fr { f } else { en };
    h.get_by_label(l("Add Y Series", "Ajouter une série de Y"))
        .click();
    h.run_steps(2);
    retype(&mut h, l("Y-axis data", "Données de l’axe Y"), "3");
    chart_done(&mut h);
    let now = chart_of(&h, 2).series_list();
    assert_eq!((old.len(), now.len()), (2, 3));
    assert_eq!((&now[0].data, &now[2].data), (&old[0].data, &old[1].data));
    assert_eq!((&now[0].name, &now[2].name), (&old[0].name, &old[1].name));
}

/// Related records: the table is « <inconnu> » until one is picked, and a
/// chart stored so stays so.
#[test]
fn chart_related_table_waits_for_a_pick() {
    let mut h = charts_layout();
    let ds = h.state_mut().designer.as_mut().unwrap();
    let o = ds.layout.objects.iter_mut().find(|o| o.id == 2).unwrap();
    let s = o.chart.as_mut().unwrap().settings.as_mut().unwrap();
    s.set_source(fmstore::charts::Source::Related).unwrap();
    s.set_related_table(None).unwrap();
    let before = chart_of(&h, 2);
    chart_setup(&mut h, 2);
    chart_section(&mut h, "Data Source", "Source de données");
    let unknown = crate::browse::t("<unknown>");
    assert!(
        h.get_all_by_role(egui::accesskit::Role::ComboBox).any(|n| n
            .accesskit_node()
            .value()
            .as_deref()
            == Some(unknown))
    );
    chart_done(&mut h);
    assert_eq!(chart_of(&h, 2), before);
}

/// *Secteurs* (CHT-01 §2.2): its headings and its options in place of the
/// axes'; the triangle folds them.
#[test]
fn pie_chart_setup_has_its_options() {
    let mut h = charts_layout();
    chart_setup(&mut h, 2);
    let fr = crate::i18n::french();
    let l = |en: &'static str, f: &'static str| if fr { f } else { en };
    let axes = l("Axis Options", "Options des axes");
    assert!(h.query_all_by_label(axes).next().is_some());
    pick_kind(&mut h, "Column", "Pie");
    shot(&mut h, "cht_setup_pie");
    h.get_all_by_label(l("Category Labels", "Etiquettes des catégories"))
        .next()
        .unwrap();
    h.get_all_by_label(l("Slice Data", "Données des secteurs"))
        .next()
        .unwrap();
    h.get_by_label(tr("Percentages")).click();
    h.run_steps(2);
    h.get_by_label(tr("Real values")).click();
    h.run_steps(2);
    h.get_by_role_and_label(egui::accesskit::Role::Button, "Options")
        .click();
    h.run_steps(2);
    assert!(h.query_by_label(tr("Real values")).is_none());
    assert!(h.query_all_by_label(axes).next().is_none());
    chart_done(&mut h);
    let s = chart_of(&h, 2).settings.unwrap();
    assert_eq!((s.percentages(), s.real_values()), (Some(true), Some(true)));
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

/// CHT-02 v1.8 §2.9: Chart Setup lists the 20 colour themes by name; the
/// one chosen is drawn, saved in byte 23 alone and shown again after the
/// file is reopened. A byte not in the list shows as « — » and is kept.
#[test]
fn chart_colour_theme_chosen_saved_and_reopened() {
    fn fills(s: &egui::Shape, out: &mut Vec<egui::Color32>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| fills(s, out)),
            egui::Shape::Rect(r) => out.push(r.fill),
            _ => {}
        }
    }
    let drawn = |h: &Harness<'_, App>| {
        let mut out = vec![];
        let shapes = &h.output().shapes;
        shapes.iter().for_each(|s| fills(&s.shape, &mut out));
        // The first two colours of « Gray », one a series.
        [0x19, 0x9B].map(|g| out.contains(&egui::Color32::from_gray(g)))
    };
    let shown = |h: &mut Harness<'_, App>| {
        chart_setup(h, 1);
        h.get_all_by_label("Styles").last().unwrap().click();
        h.run_steps(2);
        let list = h
            .get_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|n| n.accesskit_node().label().as_deref() == Some(tr("Color scheme")))
            .unwrap();
        (list.rect().center(), list.accesskit_node().value())
    };
    let mut h = charts_layout();
    let before = chart_of(&h, 1).settings.unwrap().bytes;
    assert_ne!(before[23], 7);
    assert_ne!(drawn(&h), [true; 2]);
    let (at, _) = shown(&mut h);
    click_at(&mut h, at);
    h.run_steps(2);
    shot(&mut h, "cht_setup_themes");
    h.get_all_by_role(egui::accesskit::Role::Button)
        .rfind(|n| n.accesskit_node().label().as_deref() == Some(tr("Gray")))
        .unwrap()
        .click();
    h.run_steps(2);
    chart_done(&mut h);
    assert_eq!(drawn(&h), [true; 2]);
    save_layout(&mut h);
    let out = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();

    let mut app = App::default();
    app.open("charts".into(), out);
    let mut h = layout_mode_in(harness_for(app));
    let mut want = before;
    want[23] = 7;
    assert_eq!(chart_of(&h, 1).settings.unwrap().bytes, want);
    assert_eq!(drawn(&h), [true; 2]);
    assert_eq!(shown(&mut h).1.as_deref(), Some(tr("Gray")));
    chart_done(&mut h);

    let ds = h.state_mut().designer.as_mut().unwrap();
    let o = ds.layout.objects.iter_mut().find(|o| o.id == 1).unwrap();
    o.chart.as_mut().unwrap().settings.as_mut().unwrap().bytes[20..24].fill(0xFF);
    let before = chart_of(&h, 1);
    let (at, value) = shown(&mut h);
    assert_eq!(value.as_deref(), Some("—"));
    chart_done(&mut h);
    assert_eq!(chart_of(&h, 1), before);
    // A theme chosen then replaces the whole word.
    shown(&mut h);
    click_at(&mut h, at);
    h.run_steps(2);
    h.get_all_by_role(egui::accesskit::Role::Button)
        .rfind(|n| n.accesskit_node().label().as_deref() == Some(tr("Gray")))
        .unwrap()
        .click();
    h.run_steps(2);
    chart_done(&mut h);
    assert_eq!(chart_of(&h, 1).settings.unwrap().bytes, want);
}

/// Chart Setup › Styles: a gradient, the legend on the left in a rounded
/// frame and the minor grid write CHT-02 v1.4's bytes (C40, C41, C43, C44)
/// and no other; on a block with a tick increment's record what cannot be
/// placed is greyed and Done keeps every byte.
#[test]
fn chart_gradient_side_legend_and_minor_grid() {
    let mut h = charts_layout();
    let before = chart_of(&h, 2).settings.unwrap().bytes;
    chart_setup(&mut h, 2);
    h.get_all_by_label("Styles").last().unwrap().click();
    h.run_steps(2);
    for (list, pick) in [
        ("Chart background", "Radial gradient, from upper right"),
        ("Legend position", "Left"),
        ("Legend frame", "Rounded frame"),
    ] {
        h.get_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|n| n.accesskit_node().label().as_deref() == Some(tr(list)))
            .unwrap_or_else(|| panic!("{list}"))
            .click();
        h.run_steps(2);
        shot(&mut h, "cht_setup_list");
        // The list is drawn last (the toolbar has a « Left » button too).
        h.get_all_by_role(egui::accesskit::Role::Button)
            .rfind(|n| n.accesskit_node().label().as_deref() == Some(tr(pick)))
            .unwrap_or_else(|| panic!("{pick}"))
            .click();
        h.run_steps(2);
    }
    shot(&mut h, "cht_setup_gradient");
    h.get_by_label(tr("Minor grid")).click();
    h.run_steps(2);
    chart_done(&mut h);
    shot(&mut h, "cht_gradient_layout");
    let after = chart_of(&h, 2).settings.unwrap().bytes;
    let changed: Vec<(usize, u8)> = (0..before.len())
        .filter(|&i| before[i] != after[i])
        .map(|i| (i, after[i]))
        .collect();
    assert_eq!(before.len(), after.len());
    // 398 is at 473 in a block of two series.
    let grid = before[473] | 1;
    let want = [(27, 1), (31, 1), (39, 3), (55, 2), (80, 2), (473, grid)];
    assert_eq!(changed, want);

    let ds = h.state_mut().designer.as_mut().unwrap();
    let o = ds.layout.objects.iter_mut().find(|o| o.id == 2).unwrap();
    let s = o.chart.as_mut().unwrap().settings.as_mut().unwrap();
    s.bytes[467] |= 1;
    let mut record = [0; 16];
    record[8] = 20;
    s.bytes.splice(468..468, record);
    let before = chart_of(&h, 2);
    chart_setup(&mut h, 2);
    h.get_all_by_label("Styles").last().unwrap().click();
    h.run_steps(2);
    assert!(
        h.get_by_label(tr("Minor grid"))
            .accesskit_node()
            .is_disabled()
    );
    h.get_by_label(tr("Minor grid")).click();
    h.run_steps(2);
    chart_done(&mut h);
    assert_eq!(chart_of(&h, 2), before);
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
        let asked = window(h, tr("Import Themes")).unwrap();
        assert_eq!(
            asked
                .get_all_by_role(egui::accesskit::Role::CheckBox)
                .count(),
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

/// LAY-04 v1.5 §2.10: a new layout takes the file's default theme, the
/// one set in Manage Themes too; no theme is added.
#[test]
fn new_layout_gets_the_default_theme() {
    use fmstore::themes as th;
    let mut app = shop_app();
    let d = app.doc.as_mut().unwrap();
    let to = d.layouts[app.layout].table_occurrence as u32 & 0xFFF;
    let op = design::LayoutOp::New {
        name: "Fresh".into(),
        to,
    };
    let mut bytes = d.file.bytes().to_vec();
    let first = th::default_theme(&bytes).unwrap().unwrap();
    let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
    let second = th::duplicate_theme(&mut bytes, first, "Copy", who, st).unwrap();
    d.file = d.file.replaced(bytes).unwrap();
    for want in [first, second] {
        let mut bytes = d.file.bytes().to_vec();
        th::set_default_theme(&mut bytes, want, st).unwrap();
        d.file = d.file.replaced(bytes).unwrap();
        let i = design::run_layout_op(d, app.layout, &op).unwrap();
        let entries = fmstore::layouts::read_layouts(d.file.bytes()).unwrap();
        assert_eq!(entries[&d.layouts[i].id].theme, Some(want));
        assert_eq!(d.layouts[i].theme, want);
    }
    let cat = th::read_theme_catalogue(d.file.bytes()).unwrap();
    assert!(cat.keys().eq([&first, &second]));
}

/// Gives layout `id` of `bytes` BaseCraft's own theme, added once.
fn basecraft_theme_on(bytes: &mut Vec<u8>, id: u32) {
    use fmstore::themes as th;
    let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
    let cat = th::read_theme_catalogue(bytes).unwrap();
    let ours = cat.values().find(|t| t.internal_id == th::BASECRAFT_ID);
    let t = match ours {
        Some(t) => t.id,
        None => th::add_theme(bytes, &th::basecraft_theme(), who, st).unwrap(),
    };
    fmstore::layouts::set_layout_theme(bytes, id, t, who, st).unwrap();
}

/// A new part has its theme's color at once, the one it has when the saved
/// file is opened again.
#[test]
fn a_new_part_has_its_themes_color() {
    let header = fmp12::layouts::part::HEADER;
    // The fill as wide as the layout and as high as the header, at its place.
    let fill = |h: &Harness<'_, App>| {
        let ds = designer(h);
        let l = &ds.layout;
        let p = l.parts.iter().find(|p| p.kind == header).unwrap();
        let at = ds.canvas_origin + egui::vec2(0.0, p.top as f32);
        let r = egui::Rect::from_min_size(at, egui::vec2(l.width as f32, p.height as f32));
        let near = |a: egui::Pos2, b: egui::Pos2| a.distance(b) < 0.5;
        h.output().shapes.iter().rev().find_map(|c| match &c.shape {
            egui::Shape::Rect(s) if near(s.rect.min, r.min) && near(s.rect.max, r.max) => {
                Some(s.fill)
            }
            _ => None,
        })
    };
    // A new file: its theme colors the parts.
    let open = |bytes| {
        let mut app = App::default();
        app.open("New".into(), bytes);
        layout_mode_in(harness_for(app))
    };
    let mut h = open(crate::launch::blank_file("New").unwrap());
    let ds = h.state_mut().designer.as_mut().unwrap();
    assert!(ds.layout.parts.iter().all(|p| p.kind != header));
    ds.add_part(header, None);
    h.run_steps(2);
    let new = fill(&h);
    assert!(new.is_some(), "no color of its own");

    save_layout(&mut h);
    let out = crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap();
    assert_eq!(fill(&open(out)), new);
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
    basecraft_theme_on(&mut bytes, id);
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

pub(crate) fn click_at(h: &mut Harness<'_, App>, at: egui::Pos2) {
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
        // Its alert, over the dialog, which keeps what was typed.
        h.get_by_label(limit);
        h.get_all_by_label(tr("OK")).last().unwrap().click();
        h.run_steps(3);
        assert!(h.query_by_label(limit).is_none());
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
    // Sort by Item, filter Qty > 1. The box ticked opens « Tri »; Cancel
    // there leaves it off.
    let sorted = |h: &Harness<'_, App>| {
        h.get_by_label(tr("Sort portal records"))
            .accesskit_node()
            .toggled()
            == Some(egui::accesskit::Toggled::True)
    };
    for end in ["Cancel", "OK"] {
        h.get_by_label(tr("Sort portal records")).click();
        h.run_steps(3);
        h.get_all_by_label("Item").last().unwrap().click();
        h.run_steps(2);
        h.get_by_label(crate::browse::t("Move")).click();
        h.run_steps(2);
        let b = h.get_all_by_role_and_label(egui::accesskit::Role::Button, crate::browse::t(end));
        b.last().unwrap().click();
        h.run_steps(3);
        assert_eq!(sorted(&h), end == "OK");
    }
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
pub(crate) fn drag_with(
    h: &mut Harness<'_, App>,
    a: egui::Pos2,
    b: egui::Pos2,
    m: egui::Modifiers,
) {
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
pub(crate) fn double_click(h: &mut Harness<'_, App>, at: egui::Pos2) {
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

/// Book A6: an Alt-drag (or Ctrl-drag, but not Command on a Mac) of a field
/// drags a copy; the original stays (one « Nouveau » step).
#[test]
fn alt_drag_duplicates() {
    use egui::os::OperatingSystem as Os;
    for (os, m) in [
        (Os::Windows, egui::Modifiers::ALT),
        (Os::Windows, egui::Modifiers::COMMAND),
        (Os::Mac, egui::Modifiers::ALT),
    ] {
        let mut h = layout_mode();
        h.ctx.set_os(os);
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

/// Claris help, « Moving objects »: with Shift a drag goes straight across
/// or straight down; the object under the pointer goes with it whether it
/// was selected or not, and only a click takes it out of the selection.
#[test]
fn shift_drags_straight() {
    use egui::Modifiers as M;
    let mut h = layout_mode();
    let o = designer(&h).canvas_origin;
    let at = |h: &Harness<'_, App>, id: u64| {
        let o = designer(h).layout.objects.iter().find(|o| o.id == id);
        let b = &o.unwrap().bounds;
        (b.left, b.top)
    };
    let row = at(&h, 100).1;
    let on = |left: f32, top: f64| o + egui::vec2(left + 20.0, top as f32 + 10.0);
    // Selected before the drag, mostly down.
    click_with(&mut h, on(10.0, row), M::NONE);
    let from = on(10.0, row);
    drag_with(&mut h, from, from + egui::vec2(16.0, 60.0), M::SHIFT);
    assert_eq!(at(&h, 100), (10.0, row + 60.0));
    assert_eq!(designer(&h).selection(), [100]);
    // Added by the press of the drag, mostly across: both move.
    let from = on(270.0, row);
    drag_with(&mut h, from, from + egui::vec2(60.0, 16.0), M::SHIFT);
    assert_eq!(designer(&h).selection(), [100, 102]);
    assert_eq!(at(&h, 102), (330.0, row));
    assert_eq!(at(&h, 100), (70.0, row + 60.0));
    click_with(&mut h, on(330.0, row), M::SHIFT);
    assert_eq!(designer(&h).selection(), [100]);
}

/// Claris help, « Moving objects »: on a Mac, Command drags an object, or
/// its handle, past what it would snap to, and makes no copy.
#[test]
fn command_drags_without_snapping_on_a_mac() {
    use egui::Modifiers as M;
    let command = M::MAC_CMD | M::COMMAND;
    for (m, left, right) in [(M::NONE, 150.0, 270.0), (command, 144.0, 276.0)] {
        let mut h = layout_mode();
        h.ctx.set_os(egui::os::OperatingSystem::Mac);
        let o = designer(&h).canvas_origin;
        let n = designer(&h).layout.objects.len();
        let bounds = |h: &Harness<'_, App>| {
            let o = designer(h).layout.objects.iter().find(|o| o.id == 101);
            o.unwrap().bounds.clone()
        };
        let row = bounds(&h).top as f32;
        // Its right edge comes 6 points from the left edge of the next field.
        let from = o + egui::vec2(160.0, row + 10.0);
        drag_with(&mut h, from, from + egui::vec2(4.0, 60.0), m);
        assert_eq!(bounds(&h).left, left, "{m:?}: moved");
        assert_eq!(designer(&h).layout.objects.len(), n, "{m:?}: a copy");
        h.state_mut().designer.as_mut().unwrap().undo();
        h.run_steps(1);
        let from = o + egui::vec2(260.0, row + 11.0);
        drag_with(&mut h, from, from + egui::vec2(16.0, 0.0), m);
        assert_eq!(bounds(&h).right, right, "{m:?}: resized");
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

/// Claris help, « Layout mode keyboard shortcuts »: a selection box takes
/// every object it touches, with Ctrl (Command on a Mac) only those it
/// encloses, with Shift what was selected too.
#[test]
fn a_selection_box_takes_what_it_touches() {
    use egui::Modifiers as M;
    let mut h = layout_mode();
    let o = designer(&h).canvas_origin;
    let row = {
        let all = &designer(&h).layout.objects;
        all.iter().find(|o| o.id == 100).unwrap().bounds.top as f32
    };
    // The fields are 120 wide at 10, 140 and 270: the box goes around the
    // last one and over the right end of the one before.
    let from = o + egui::vec2(420.0, row + 40.0);
    let to = o + egui::vec2(200.0, row - 5.0);
    let mut pick = |m: M| {
        drag_with(&mut h, from, to, m);
        designer(&h).selection()
    };
    assert_eq!(pick(M::NONE), [101, 102]);
    assert_eq!(pick(M::COMMAND), [102]);
    drag_canvas(&mut h, (5.0, row + 40.0), (30.0, row + 10.0));
    assert_eq!(designer(&h).selection(), [100]);
    drag_with(&mut h, from, to, M::SHIFT);
    assert_eq!(designer(&h).selection(), [100, 101, 102]);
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

/// FileMaker 26: for several objects, the Inspector's position boxes show
/// the rectangle around them, grey where an object has another number. A
/// number typed, even the one shown, goes to each object, and a side's moves
/// it without resizing it. Tab alone changes nothing.
#[test]
fn position_boxes_of_several_objects() {
    let mut h = layout_mode();
    let ds = h.state_mut().designer.as_mut().unwrap();
    // A column of three fields: the second is wider, the third higher.
    for (id, width, height) in [(100, 120.0, 22.0), (101, 160.0, 22.0), (102, 120.0, 40.0)] {
        let o = ds.layout.objects.iter_mut().find(|o| o.id == id).unwrap();
        let b = &mut o.bounds;
        b.top += 50.0 * (id - 100) as f64;
        (b.left, b.right, b.bottom) = (10.0, 10.0 + width, b.top + height);
    }
    ds.select([100, 101, 102]);
    h.run_steps(2);
    // The box's number, and whether it is grey.
    let shown = |h: &Harness<'_, App>, name: &'static str| {
        let r = chart_box(h, tr(name));
        let mut texts = all_shapes(h).into_iter().filter_map(|s| match s {
            egui::Shape::Text(t) if r.contains(t.visual_bounding_rect().center()) => Some(t),
            _ => None,
        });
        let t = texts.next_back().unwrap();
        let grey = t.galley.job.sections[0].format.color == chrome::TEXT_OFF;
        (t.galley.text().to_owned(), grey)
    };
    // Each object's left, top, width and height.
    let boxes = |h: &Harness<'_, App>| {
        [100, 101, 102].map(|id| {
            let l = &designer(h).layout;
            let b = &l.objects.iter().find(|o| o.id == id).unwrap().bounds;
            [b.left, b.top, b.right - b.left, b.bottom - b.top]
        })
    };
    let was = boxes(&h);
    assert_eq!(shown(&h, "Left"), ("10".into(), false));
    assert_eq!(shown(&h, "Width"), ("160".into(), true));
    assert_eq!(shown(&h, "Height"), ("140".into(), true));
    let at = chart_box(&h, tr("Width")).center();
    type_at(&mut h, at, "");
    h.key_press(egui::Key::Tab);
    h.run_steps(2);
    assert_eq!(boxes(&h), was);
    for (name, v) in [("Width", "160"), ("Height", "30")] {
        retype(&mut h, tr(name), v);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
    }
    let resized = was.map(|[left, top, ..]| [left, top, 160.0, 30.0]);
    assert_eq!(boxes(&h), resized);
    assert_eq!(shown(&h, "Width"), ("160".into(), false));
    assert_eq!(shown(&h, "Height"), ("130".into(), true));
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.undo();
    assert_eq!(boxes(&h), was, "one step");
    for (name, v) in [("Right", "300"), ("Bottom", "200")] {
        retype(&mut h, tr(name), v);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
    }
    let moved = was.map(|[.., w, high]| [300.0 - w, 200.0 - high, w, high]);
    assert_eq!(boxes(&h), moved);
    // A locked object stays as it is.
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.select([102]);
    ds.set_locked(true);
    ds.select([100, 101, 102]);
    h.run_steps(2);
    retype(&mut h, tr("Width"), "90");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(boxes(&h).map(|b| b[2]), [90.0, 90.0, 120.0]);
}

/// LAY-04 v1.2: [`styled_layout`] « Fresh » in [`shop_app`].
fn styled_app(styles: &[(fmstore::themes::ObjectStyle, Option<&str>)]) -> (App, u32, Vec<u32>) {
    styled_layout(shop_app(), "Fresh", styles)
}

/// `app` with a new layout `name` (BaseCraft's theme) holding field objects whose field 5 are `styles` in turn (each
/// may name a style to save into the theme, which the object then
/// has); opened on that layout. Returns the app, the layout and
/// the objects' ids.
fn styled_layout(
    mut app: App,
    name: &str,
    styles: &[(fmstore::themes::ObjectStyle, Option<&str>)],
) -> (App, u32, Vec<u32>) {
    use fmstore::layouts as fl;
    use fmstore::themes as th;
    let d = app.doc.as_mut().unwrap();
    let occ = d.layouts[app.layout].table_occurrence as u32;
    let op = design::LayoutOp::New {
        name: name.into(),
        to: occ & 0xFFF,
    };
    let i = design::run_layout_op(d, app.layout, &op).unwrap();
    let (id, body) = (d.layouts[i].id, &d.layouts[i].parts);
    let top = body.iter().find(|p| p.kind == 4).unwrap().top + 10.0;
    let field = d.db.table_of(occ & 0xFFF).unwrap().fields[0].id;
    let mut bytes = d.file.bytes().to_vec();
    basecraft_theme_on(&mut bytes, id);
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
    assert_eq!(states(&h), [true, false, false, true, false]);
    // T14: Restaurer modif. dans Style.
    assert!(rules(&h, ids[0]).local.contains_key(&(3, 2)));
    h.get_by_label(tr("Revert Changes to Style")).click();
    h.run_steps(2);
    let keys: Vec<_> = rules(&h, ids[0]).local.into_keys().collect();
    assert_eq!(keys, [(1, 1)]);
    // No local change left, on *Default* (v1.6: never renamed, deleted).
    menu(&mut h, "Style menu");
    assert_eq!(states(&h), [false; 5]);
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
    assert_eq!(states(&h), [true, true, false, true, false]);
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
    let gone = |t: &th::Theme| !t.style.windows(key.len()).any(|w| w == key.as_bytes());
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

/// Claris help, « Adding text »: a click with the text tool shows an
/// insertion point, and the new text is what is typed there, on one line.
/// One undo step takes it away; with nothing typed, no object stays.
#[test]
fn text_tool_starts_empty() {
    const TITLE: &str = "Riverside Singers";
    let mut h = layout_mode();
    let texts = |h: &Harness<'_, App>| -> Vec<String> {
        let all = &designer(h).layout.objects;
        all.iter().filter_map(|o| o.text.clone()).collect()
    };
    let before = texts(&h);
    let row = {
        let all = &designer(&h).layout.objects;
        all.iter().find(|o| o.id == 100).unwrap().bounds.top as f32
    };
    let place =
        |x: f32, h: &Harness<'_, App>| designer(h).canvas_origin + egui::vec2(x, row + 50.0);
    let start = |h: &mut Harness<'_, App>| {
        h.get_by_label(tr("Text tool")).click();
        h.run_steps(2);
        let at = place(40.0, h);
        click_at(h, at);
        h.run_steps(1);
    };
    start(&mut h);
    h.event(egui::Event::Text(TITLE.into()));
    h.run_steps(3);
    let rows: Vec<usize> = (all_shapes(&h).iter())
        .filter_map(|s| match s {
            egui::Shape::Text(t) if t.galley.text() == TITLE => Some(t.galley.rows.len()),
            _ => None,
        })
        .collect();
    assert_eq!(rows, [1], "typed on one line");
    let away = place(500.0, &h);
    click_at(&mut h, away);
    h.run_steps(1);
    let mut now = texts(&h);
    now.retain(|t| !before.contains(t));
    assert_eq!(now, [TITLE]);
    let undo = |h: &mut Harness<'_, App>| {
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
        h.run_steps(2);
    };
    undo(&mut h);
    assert_eq!(texts(&h), before, "one step");
    start(&mut h);
    click_at(&mut h, away);
    h.run_steps(1);
    assert_eq!(texts(&h), before, "nothing typed");
    assert!(!designer(&h).changed());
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
            inspect(&mut h, &ids, tab);
            let bad = crate::ui_tests::unnamed(&h);
            found.extend(bad.into_iter().map(|b| format!("{what:?} {tab}: {b}")));
        }
    }
    assert!(found.is_empty(), "{found:#?}");
}

/// Every shape of the last frame, groups opened.
fn all_shapes(h: &Harness<'_, App>) -> Vec<egui::Shape> {
    fn open(s: &egui::Shape, out: &mut Vec<egui::Shape>) {
        match s {
            egui::Shape::Vec(v) => v.iter().for_each(|s| open(s, out)),
            s => out.push(s.clone()),
        }
    }
    let mut out = vec![];
    h.output()
        .shapes
        .iter()
        .for_each(|c| open(&c.shape, &mut out));
    out
}

/// The Inspector's *Outer shadow* and *Inner shadow* boxes store
/// `box-shadow` on `.self` and `.inner_border`; the pencil opens the
/// values (LAY-08 v1.3 §2.8: all 0, black, opacity 100 at first); Browse
/// mode draws them around and in the field; unticked, only the values kept
/// are stored (v1.3.1 §2.8.1), and ticked again they are back.
#[test]
fn shadows_set_in_the_inspector_and_drawn() {
    use fmp12::theme::{INNER_BORDER, NORMAL, SELF, Value, prop};
    let mut h = layout_mode_fast();
    h.state_mut().designer.as_mut().unwrap().select([100]);
    h.run_steps(2);
    h.get_by_label(tr("Appearance")).click();
    h.run_steps(3);
    let t = design::panes::t;
    let stored = |h: &Harness<'_, App>, element| {
        let ds = designer(h);
        let o = ds.layout.objects.iter().find(|o| o.id == 100).unwrap();
        let s = fmp12::theme::ObjectStyle::parse(&o.style_raw);
        s.local
            .get(&(element, NORMAL))?
            .get(&prop::BOX_SHADOW)
            .cloned()
    };
    // A rotated object stays so with a shadow, and turns on from there.
    let turned = |h: &Harness<'_, App>| {
        let o = designer(h).layout.objects.iter().find(|o| o.id == 100);
        fmstore::themes::style_rotation(&o.unwrap().style_raw)
    };
    let quarter = |h: &mut Harness<'_, App>| h.state_mut().designer.as_mut().unwrap().rotate();
    quarter(&mut h);
    assert_eq!(turned(&h), 2700);
    h.get_by_label(t("Outer shadow")).click();
    h.run_steps(2);
    assert_eq!(turned(&h), 2700);
    for left in [1800, 900, 0] {
        quarter(&mut h);
        assert_eq!(turned(&h), left);
    }
    h.run_steps(2);
    h.get_by_label(t("Inner shadow")).click();
    h.run_steps(2);
    let inset = |v| matches!(v, Some(Value::Shadow { inset: true, .. }));
    assert!(matches!(
        stored(&h, SELF),
        Some(Value::Shadow { inset: false, .. })
    ));
    assert!(inset(stored(&h, INNER_BORDER)));
    // R40, R42: the first values.
    let values = |v: Option<Value>| match v {
        Some(Value::Shadow {
            color: c,
            x,
            y,
            blur,
            spread,
            ..
        }) => (
            [c.r, c.g, c.b, c.a],
            [x, y, blur, spread].map(|l| (l.value, l.unit)),
        ),
        v => panic!("{v:?}"),
    };
    let pt = |v: [f64; 4]| v.map(|v| (v, fmp12::theme::Unit::Pt));
    for e in [SELF, INNER_BORDER] {
        let first = ([0.0, 0.0, 0.0, 1.0], pt([0.0; 4]));
        assert_eq!(values(stored(&h, e)), first);
    }
    // R41, R44: each pencil's panel.
    let enter = |h: &mut Harness<'_, App>, nth, list: &[(&'static str, f64)]| {
        h.get_all_by_label(t("Pencil")).nth(nth).unwrap().click();
        h.run_steps(3);
        for (name, v) in list {
            h.get_by_role_and_label(egui::accesskit::Role::SpinButton, t(name))
                .set_value_accesskit(*v);
            h.run_steps(2);
        }
        // Escape closes the panel, and deselects the field.
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        h.state_mut().designer.as_mut().unwrap().select([100]);
        h.run_steps(2);
    };
    // Opacity 0 leaves the shadow ticked, and more than 100 is 100.
    enter(&mut h, 0, &[("Opacity", 0.0)]);
    assert_eq!(values(stored(&h, SELF)).0[3], 0.0);
    enter(&mut h, 0, &[("Opacity", 300.0)]);
    assert_eq!(values(stored(&h, SELF)).0[3], 1.0);
    let (across, down) = ("Horizontal offset", "Vertical offset");
    let list = [
        (across, 5.0),
        (down, 5.0),
        ("Blur", 10.0),
        ("Opacity", 50.0),
    ];
    enter(&mut h, 0, &list);
    enter(&mut h, 1, &[(across, 3.0), (down, 3.0), ("Blur", 6.0)]);
    let outer = ([0.0, 0.0, 0.0, 0.5], pt([5.0, 5.0, 10.0, 0.0]));
    assert_eq!(values(stored(&h, SELF)), outer);
    let inner = ([0.0, 0.0, 0.0, 1.0], pt([3.0, 3.0, 6.0, 0.0]));
    assert_eq!(values(stored(&h, INNER_BORDER)), inner);
    save_layout(&mut h);
    h.state_mut().browse_mode();
    h.run_steps(3);
    // Two textures: one past the field's box, one in it.
    let pictures: Vec<egui::Rect> = all_shapes(&h)
        .iter()
        .filter_map(|s| match s {
            egui::Shape::Rect(r) if r.brush.is_some() => Some(r.rect),
            egui::Shape::Mesh(m) if m.texture_id != egui::TextureId::default() => {
                Some(m.calc_bounds())
            }
            _ => None,
        })
        .filter(|r| r.height() < 100.0)
        .collect();
    assert_eq!(pictures.len(), 2, "{pictures:?}");
    assert!(pictures[0].contains_rect(pictures[1]), "{pictures:?}");
    assert!(pictures[0].height() > pictures[1].height());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    h.state_mut().designer.as_mut().unwrap().select([100]);
    h.run_steps(2);
    h.get_by_label(tr("Appearance")).click();
    h.run_steps(3);
    h.get_by_label(t("Outer shadow")).click();
    h.run_steps(2);
    assert_eq!(stored(&h, SELF), None);
    let o = designer(&h).layout.objects.iter().find(|o| o.id == 100);
    let own = fmp12::theme::ObjectStyle::parse(&o.unwrap().style_raw).local;
    let kept = own[&(SELF, NORMAL)].get(&prop::BOX_SHADOW_PERSIST).cloned();
    assert_eq!(values(kept), outer);
    assert!(inset(stored(&h, INNER_BORDER)));
    // R43: ticked again, the values are back.
    h.get_by_label(t("Outer shadow")).click();
    h.run_steps(2);
    assert_eq!(values(stored(&h, SELF)), outer);
}

/// Claris themes' fields: a line under the box only (no line on the other
/// sides), another border colour with the focus by the theme's own rule.
#[test]
fn one_sided_border_and_theme_focus_drawn() {
    use fmp12::theme::{Length, Rgba, SELF, Unit, Value, prop};
    let color = |r, b| {
        Value::Color(Rgba {
            r,
            g: 0.0,
            b,
            a: 1.0,
        })
    };
    let (mut app, _, ids) = styled_app(&[(
        fmstore::themes::ObjectStyle::default_for(fmstore::themes::CLASS_FIELD),
        None,
    )]);
    let i = app.layout;
    let d = app.doc.as_mut().unwrap();
    let l = &d.layouts[i];
    let o = l
        .objects
        .iter()
        .find(|o| o.id == u64::from(ids[0]))
        .unwrap();
    let ty = fmp12::theme::ObjectStyle::parse(&o.style_raw).object_type;
    let number = l.theme;
    let th = d.db.themes.iter_mut().find(|t| t.number == number).unwrap();
    let rules = th.styles.entry((ty, String::new())).or_default();
    let own = rules.entry((SELF, fmp12::theme::NORMAL)).or_default();
    for side in 0..4 {
        let w = Value::Length(Length {
            value: 1.0,
            unit: Unit::Pt,
        });
        own.insert(prop::BORDER_WIDTH + side, w);
        own.insert(prop::BORDER_COLOR + side, color(1.0, 0.0));
        let style = if side == 2 { 5 } else { 1 };
        own.insert(prop::BORDER_STYLE + side, Value::Enum(style));
    }
    let focus = rules.entry((SELF, look::FOCUS)).or_default();
    focus.insert(prop::BORDER_COLOR + 2, color(0.0, 1.0));
    let mut h = harness_for(app);
    h.run_steps(3);
    let input = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .find(crate::ui_tests::below_toolbar)
        .unwrap()
        .rect();
    // The lines in `c`: whether each is level, and where.
    let lines = |h: &Harness<'_, App>, c: egui::Color32| -> Vec<(bool, f32)> {
        all_shapes(h)
            .iter()
            .filter_map(|s| match s {
                egui::Shape::LineSegment { points, stroke } if stroke.color == c => {
                    Some((points[0].y == points[1].y, points[0].y))
                }
                egui::Shape::Path(p) if p.stroke.color == egui::epaint::ColorMode::Solid(c) => {
                    // Up the rounded corners at its ends.
                    let b = egui::Rect::from_points(&p.points);
                    Some((b.width() > 20.0 * b.height(), b.bottom()))
                }
                egui::Shape::Rect(r) if r.stroke.color == c && r.stroke.width > 0.0 => {
                    Some((false, r.rect.top()))
                }
                _ => None,
            })
            .collect()
    };
    let red = lines(&h, egui::Color32::RED);
    assert_eq!(red.len(), 1, "{red:?}");
    assert!(red[0].0 && red[0].1 > input.center().y, "{red:?}");
    assert!(lines(&h, egui::Color32::BLUE).is_empty());
    click_at(&mut h, input.center());
    h.run_steps(2);
    let blue = lines(&h, egui::Color32::BLUE);
    assert_eq!(blue, red);
}

/// A portal's rows in its row looks: `.row_alt` for the second and fourth
/// with the alternate state on, `.row_active` for the row clicked.
#[test]
fn portal_row_looks_in_browse() {
    use fmp12::theme::{NORMAL, ROW, ROW_ACTIVE, ROW_ALT, Rgba, SELF, Value, prop};
    let (app, lto, item, qty) = lines_app(false);
    let mut h = harness_for(app);
    h.run_steps(3);
    let (portal, _) = with_portal(&mut h, lto, &[item, qty]);
    h.state_mut().browse_mode();
    let i = h.state().layout;
    let d = h.state_mut().doc.as_mut().unwrap();
    let objects = &mut d.layouts[i].objects;
    let o = objects.iter_mut().find(|o| o.id == portal).unwrap();
    let grey = |n: u8| {
        let v = f32::from(n) / 255.0;
        Value::Color(Rgba {
            r: v,
            g: v,
            b: v,
            a: 1.0,
        })
    };
    for (e, id, v) in [
        (ROW, prop::BACKGROUND_COLOR, grey(11)),
        (ROW_ALT, prop::BACKGROUND_COLOR, grey(22)),
        (ROW_ACTIVE, prop::BACKGROUND_COLOR, grey(33)),
        (SELF, 610, Value::Enum(1)),
        (SELF, 620, Value::Enum(1)),
    ] {
        o.style_raw = fmp12::theme::with_local_prop(&o.style_raw, e, NORMAL, id, Some(&v));
    }
    h.run_steps(3);
    let rows = |h: &Harness<'_, App>| -> Vec<(u8, egui::Rect)> {
        let mut v: Vec<_> = all_shapes(h)
            .iter()
            .filter_map(|s| match s {
                egui::Shape::Rect(r) if [11, 22, 33].contains(&r.fill.r()) => {
                    Some((r.fill.r(), r.rect))
                }
                _ => None,
            })
            .collect();
        v.sort_by(|a, b| a.1.top().total_cmp(&b.1.top()));
        v
    };
    let v = rows(&h);
    let shades = |v: &[(u8, egui::Rect)]| v.iter().map(|r| r.0).collect::<Vec<_>>();
    assert_eq!(shades(&v), [11, 22, 11, 22]);
    let beside = v[0].1.left_center() + egui::vec2(260.0, 0.0);
    click_at(&mut h, beside);
    h.run_steps(2);
    assert_eq!(shades(&rows(&h)), [33, 22, 11, 22]);
    // From the second related record on, the alternate look comes first:
    // in Browse, Preview and Layout mode alike.
    let d = h.state_mut().doc.as_mut().unwrap();
    let o = d.layouts[i].objects.iter_mut().find(|o| o.id == portal);
    let p = o.unwrap().portal.as_mut().unwrap();
    *p = (p.0, p.1, 2);
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    assert_eq!(shades(&rows(&h)), [22, 11, 22, 11]);
    h.state_mut().mode = Some(Mode::Browse);
    h.run_steps(3);
    let v = rows(&h);
    assert_eq!(v[0].0, 22);
    assert_eq!(v[3].0, 11);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    assert_eq!(shades(&rows(&h)), [22]);
}

/// Text in a style's capitals, underlined and struck out.
#[test]
fn text_case_and_lines_drawn() {
    use fmp12::theme::{NORMAL, TEXT, Value, prop};
    let mut app = shop_app();
    let i = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[i];
    let top = l.parts.iter().find(|p| p.kind == 4).unwrap().top + 200.0;
    let mut o = fmp12::layouts::LayoutObject {
        id: 900,
        kind: fmp12::layouts::kind::TEXT,
        bounds: fmp12::layouts::Bounds {
            top,
            left: 20.0,
            bottom: top + 20.0,
            right: 200.0,
        },
        text: Some("Straße".into()),
        ..Default::default()
    };
    for (id, v) in [
        (prop::TEXT_TRANSFORM, 3),
        (prop::UNDERLINE, 1),
        (prop::STRIKETHROUGH, 1),
    ] {
        let v = Value::Enum(v);
        o.style_raw = fmp12::theme::with_local_prop(&o.style_raw, TEXT, NORMAL, id, Some(&v));
    }
    l.objects.push(o);
    let mut h = harness_for(app);
    h.run_steps(3);
    let shapes = all_shapes(&h);
    let at = shapes.iter().find_map(|s| match s {
        egui::Shape::Text(t) if t.galley.text() == "STRASSE" => Some(s.visual_bounding_rect()),
        _ => None,
    });
    let at = at.expect("the text in capitals");
    let across = |s: &&egui::Shape| {
        matches!(s, egui::Shape::LineSegment { points, .. }
            if points[0].y == points[1].y
                && points[0].x >= at.left() - 1.0
                && points[1].x <= at.right() + 2.0
                && at.expand(3.0).y_range().contains(points[0].y))
    };
    let galley = shapes.iter().any(|s| {
        matches!(s, egui::Shape::Text(t) if t.galley.text() == "STRASSE"
            && crate::display::marks_of(&t.galley.rows[0]).len() == 2)
    });
    assert!(galley || shapes.iter().filter(across).count() == 2);
}

/// The fills of `color` drawn over a field's width (each place once).
fn filled(h: &Harness<'_, App>, color: egui::Color32) -> usize {
    let mut tops: Vec<i32> = (h.output().shapes.iter())
        .filter_map(|c| match &c.shape {
            egui::Shape::Rect(r) if r.fill == color && (100.0..250.0).contains(&r.rect.width()) => {
                Some(r.rect.center().y.round() as i32)
            }
            _ => None,
        })
        .collect();
    tops.sort_unstable();
    tops.dedup_by(|a, b| *a - *b < 5);
    tops.len()
}

/// Selects object `id` and opens the Inspector's Styles.
fn styles_of(h: &mut Harness<'_, App>, id: u32) {
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.select([u64::from(id)]);
    h.run_steps(2);
    h.get_by_label(crate::design::panes::t("Styles")).click();
    h.run_steps(2);
}

/// Opens the Inspector's menu `which`, then clicks `item`.
fn styles_menu(h: &mut Harness<'_, App>, which: &'static str, item: &'static str) {
    h.get_by_label(crate::design::panes::t(which)).click();
    h.run_steps(2);
    h.get_by_label(tr(item)).click();
    h.run_steps(3);
}

/// Save Changes to Theme, its question answered Save.
fn save_theme_ui(h: &mut Harness<'_, App>) {
    styles_menu(h, "Theme menu", "Save Changes to Theme");
    h.get_all_by_label(tr("Save")).last().unwrap().click();
    h.run_steps(3);
    assert!(!designer(h).theme_dirty());
}

/// Layout `id` shown in Layout mode, from Layout mode, `answer`ing the
/// save question when there is one.
fn show_in_layout_mode(h: &mut Harness<'_, App>, id: u32, answer: Option<&'static str>) {
    let d = h.state().doc.as_ref().unwrap();
    let i = d.layouts.iter().position(|l| l.id == id).unwrap();
    let ds = h.state_mut().designer.as_mut().unwrap();
    assert_eq!(ds.changed(), answer.is_some());
    ds.pending = Some(design::Then::Switch(i));
    h.run_steps(3);
    if let Some(a) = answer {
        h.get_by_label(tr(a)).click();
        h.run_steps(3);
    }
    assert_eq!(designer(h).layout.id, id);
}

fn stored_layout(bytes: &[u8], id: u32) -> fmp12::layouts::Layout {
    let file = fmp12::File::from_bytes(bytes.to_vec()).unwrap();
    let all = fmp12::layouts::layouts(&file).unwrap();
    all.into_iter().find(|l| l.id == id).unwrap()
}

/// [`crate::saved_bytes`] of the app.
fn file_of(h: &Harness<'_, App>) -> Vec<u8> {
    crate::saved_bytes(h.state().doc.as_ref().unwrap(), None).unwrap()
}

/// LAY-04 v1.6 §2.11 (T29–T35, with a fill for the bold): *Enregistrer
/// modif. dans style actuel* moves a field's fill into *Par défaut*:
/// every field of the layout shows it, in every mode, but those with
/// their own fill; the layout holds it (key `21`) through save and
/// reopening, the other layout has it once the theme is saved.
#[test]
fn lay04_save_to_current_style() {
    use egui::Color32 as C;
    use fmp12::layouts::setup;
    use fmstore::themes as th;
    let fill = |c| override_style((1, 1), fmstore::layouts::PROP_FILL, c);
    let (red, blue) = (fill([1.0, 0.0, 0.0, 1.0]), fill([0.0, 0.0, 1.0, 1.0]));
    let plain = || th::ObjectStyle::default_for(th::CLASS_FIELD);
    let (app, other, _) = styled_layout(
        shop_app(),
        "Other",
        &[(plain(), None), (blue.clone(), None)],
    );
    let (app, lid, ids) = styled_layout(
        app,
        "Fresh",
        &[(red.clone(), None), (plain(), None), (blue, None)],
    );
    let mut h = layout_mode_in(harness_for(app));
    styles_of(&mut h, ids[0]);
    h.get_by_label(crate::design::panes::t("Style menu"))
        .click();
    h.run_steps(2);
    // T29.
    let states = [
        "Save Changes to Current Style",
        "Save as New Style…",
        "Rename Style…",
        "Revert Changes to Style",
        "Delete Style",
    ]
    .map(|i| item_enabled(&h, i));
    assert_eq!(states, [true, true, false, true, false]);
    assert_eq!((filled(&h, C::RED), filled(&h, C::BLUE)), (1, 1));
    let theme = designer(&h).layout.theme;
    let cat = |b: &[u8]| th::read_theme_catalogue(b).unwrap().remove(&theme).unwrap();
    let before = cat(&file_of(&h));
    // T30: no question, drawn on both plain fields, pending.
    h.get_by_label(tr("Save Changes to Current Style")).click();
    h.run_steps(3);
    assert!(designer(&h).theme_dirty());
    assert_eq!((filled(&h, C::RED), filled(&h, C::BLUE)), (2, 1));
    // One undo step.
    h.state_mut().designer.as_mut().unwrap().undo();
    h.run_steps(2);
    assert!(!designer(&h).theme_dirty());
    assert_eq!(filled(&h, C::RED), 1);
    h.state_mut().designer.as_mut().unwrap().redo();
    h.run_steps(2);
    // T31: held by the layout, the theme as it was.
    save_layout(&mut h);
    let out = file_of(&h);
    let l = stored_layout(&out, lid);
    let want = th::with_style_change(&[], "", th::CLASS_FIELD, &red.encode().encode());
    assert_eq!(Some(&l.styles_raw), want.as_ref());
    let first = l.objects.iter().find(|o| o.id == u64::from(ids[0]));
    let own = plain().encode().encode();
    assert_eq!(first.unwrap().style_raw, own, "only 613 left");
    assert_eq!(cat(&out), before);
    assert!(stored_layout(&out, other).styles_raw.is_empty());
    // T32: reopened, in Browse and Preview mode, then Layout mode. (With
    // « Delineate fields on current record only » off, or Preview shows no
    // field's fill.)
    let mut app = App::default();
    app.open("Shop".into(), out);
    let d = app.doc.as_mut().unwrap();
    let both = d.layouts.iter_mut().chain(d.db.layouts.iter_mut());
    for l in both.filter(|l| l.id == lid) {
        l.options = setup::USUAL & !setup::DELINEATE;
    }
    app.layout = d.layouts.iter().position(|l| l.id == lid).unwrap();
    let mut h = harness_for(app);
    h.run_steps(3);
    // Browse needs a record; the shop has some.
    assert_eq!((filled(&h, C::RED), filled(&h, C::BLUE)), (2, 1), "Browse");
    h.state_mut().mode = Some(crate::Mode::Preview);
    h.run_steps(3);
    let pages = filled(&h, C::BLUE);
    assert!(pages > 0);
    assert_eq!(filled(&h, C::RED), 2 * pages, "Preview");
    h.state_mut().browse_mode();
    h.run_steps(2);
    let mut h = layout_mode_in(h);
    assert_eq!(filled(&h, C::RED), 2);
    assert!(designer(&h).theme_dirty());
    show_in_layout_mode(&mut h, other, None);
    assert!(!designer(&h).theme_dirty());
    assert_eq!((filled(&h, C::RED), filled(&h, C::BLUE)), (0, 1));
    // T33, T35: saved to the theme; leaving the layout asks; the other
    // layout has it, but on the field with its own fill.
    show_in_layout_mode(&mut h, lid, None);
    styles_of(&mut h, ids[1]);
    save_theme_ui(&mut h);
    assert_eq!((filled(&h, C::RED), filled(&h, C::BLUE)), (2, 1));
    show_in_layout_mode(&mut h, other, Some("Save"));
    assert_eq!((filled(&h, C::RED), filled(&h, C::BLUE)), (1, 1));
    let out = file_of(&h);
    assert!(stored_layout(&out, lid).styles_raw.is_empty());
    assert_ne!(cat(&out).style, before.style);
    // T34: a later change alone is pending.
    let d = h.state().doc.as_ref().unwrap();
    assert!(d.layouts.iter().all(|l| l.styles_raw.is_empty()));
}

/// LAY-04 v1.6 §2.11 (T36–T42): *Renommer style…*: the refused names'
/// alerts, `Par défaut` accepted, the name held by the layout (key `17`)
/// alone and in alphabetical place; Revert Layout and Revert Theme
/// Changes drop it; Save Changes to Theme names the style everywhere,
/// 5.4 rewritten on this layout only.
#[test]
fn lay04_rename_style() {
    use egui::accesskit::Role::ListItem;
    use fmstore::themes as th;
    let plain = || th::ObjectStyle::default_for(th::CLASS_FIELD);
    // Both made before the theme becomes the file's own: one theme.
    let (app, other, there) = styled_layout(shop_app(), "Other", &[(plain(), None)]);
    let (mut app, lid, ids) = styled_layout(
        app,
        "Fresh",
        &[(plain(), Some("Alpha")), (plain(), Some("Centré"))],
    );
    let mut bytes = app.doc.as_ref().unwrap().file.bytes().to_vec();
    let objs = fmstore::layouts::read_objects(&bytes, lid).unwrap();
    let alpha = th::object_style(objs.get(ids[0]).unwrap()).unwrap();
    let key = alpha.custom.clone().unwrap();
    let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
    th::set_object_style(&mut bytes, other, there[0], &alpha, who, st).unwrap();
    app.open("Shop".into(), bytes);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.id == lid).unwrap();
    let mut h = layout_mode_in(harness_for(app));
    let rows = |h: &Harness<'_, App>| -> Vec<String> {
        let mut v: Vec<(i32, String)> = (h.query_all_by_role(ListItem))
            .filter_map(|n| Some((n.rect().top() as i32, n.accesskit_node().label()?)))
            .collect();
        v.sort();
        v.into_iter().map(|r| r.1).collect()
    };
    let default = tr("Default");
    styles_of(&mut h, ids[0]);
    let list = rows(&h);
    let at = list.iter().position(|r| r == default).unwrap();
    assert!(list.len() >= at + 3, "{list:?}");
    let names = |h: &Harness<'_, App>| rows(h)[at..at + 3].to_vec();
    assert_eq!(names(&h), [default, "Alpha", "Centré"]);
    // T36: prefilled.
    styles_menu(&mut h, "Style menu", "Rename Style…");
    let value = window(&h, tr("Set Style Name"))
        .unwrap()
        .get_by_role(egui::accesskit::Role::TextInput)
        .accesskit_node()
        .value();
    assert_eq!(value.as_deref(), Some("Alpha"));
    window(&h, tr("Set Style Name"))
        .unwrap()
        .get_by_label(tr("Cancel"))
        .click();
    h.run_steps(2);
    // T37, T38: refused, the dialog closed, nothing changed.
    let (long, used) = (
        "You must specify a name of no more than 100 characters for this item.",
        "This name is already in use. Please specify a unique name.",
    );
    let x101 = "x".repeat(101);
    for (name, why) in [
        (" ", long),
        ("   ", long),
        (x101.as_str(), long),
        ("CENTRÉ", used),
    ] {
        styles_menu(&mut h, "Style menu", "Rename Style…");
        name_dialog(&mut h, "Set Style Name", name);
        h.get_by_label(tr(why));
        h.get_by_label(tr("OK")).click();
        h.run_steps(2);
        assert!(h.query_by_label(tr(why)).is_none());
        assert!(!designer(&h).changed());
        assert_eq!(names(&h), [default, "Alpha", "Centré"]);
    }
    // T39: the default style's name.
    let rename = |h: &mut Harness<'_, App>, name: &str| {
        styles_menu(h, "Style menu", "Rename Style…");
        name_dialog(h, "Set Style Name", name);
    };
    rename(&mut h, default);
    let two = names(&h).iter().filter(|n| *n == default).count();
    assert_eq!(two, 2);
    // T41: Layouts › Revert Layout….
    let undone = |h: &Harness<'_, App>| {
        assert!(!designer(h).theme_dirty());
        assert!(!designer(h).changed());
    };
    assert!(designer(&h).theme_dirty());
    h.state_mut().designer.as_mut().unwrap().ask = Some(design::Then::Revert);
    h.run_steps(3);
    h.get_by_label(tr("Yes")).click();
    h.run_steps(3);
    undone(&h);
    styles_of(&mut h, ids[0]);
    assert_eq!(names(&h), [default, "Alpha", "Centré"]);
    // Revert Theme Changes.
    rename(&mut h, "Zed");
    assert_eq!(names(&h), [default, "Centré", "Zed"]);
    styles_menu(&mut h, "Theme menu", "Revert Theme Changes");
    undone(&h);
    assert_eq!(names(&h), [default, "Alpha", "Centré"]);
    // T40: `StR`, saved with the layout and reopened.
    rename(&mut h, "StR");
    assert_eq!(names(&h), [default, "Centré", "StR"]);
    save_layout(&mut h);
    let out = file_of(&h);
    let l = stored_layout(&out, lid);
    assert_eq!(
        l.names_raw,
        th::with_style_renamed(&[], &key, "StR").unwrap()
    );
    assert!(l.styles_raw.is_empty());
    let name4 = |b: &[u8], l: u32, o: u32| {
        let objs = fmstore::layouts::read_objects(b, l).unwrap();
        th::object_style(objs.get(o).unwrap())
            .unwrap()
            .name
            .unwrap()
    };
    assert_eq!(name4(&out, lid, ids[0]), "Alpha");
    let mut app = App::default();
    app.open("Shop".into(), out);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.id == other).unwrap();
    let mut h = layout_mode_in(harness_for(app));
    styles_of(&mut h, there[0]);
    assert_eq!(names(&h), [default, "Alpha", "Centré"]);
    show_in_layout_mode(&mut h, lid, None);
    styles_of(&mut h, ids[0]);
    assert_eq!(names(&h), [default, "Centré", "StR"]);
    // T42.
    save_theme_ui(&mut h);
    assert_eq!(names(&h), [default, "Centré", "StR"]);
    show_in_layout_mode(&mut h, other, Some("Save"));
    styles_of(&mut h, there[0]);
    assert_eq!(names(&h), [default, "Centré", "StR"]);
    let out = file_of(&h);
    assert!(stored_layout(&out, lid).names_raw.is_empty());
    assert_eq!(name4(&out, lid, ids[0]), "StR");
    assert_eq!(name4(&out, other, there[0]), "Alpha");
}

/// LAY-04 §2.5, §2.9 on a compiled theme supplied with the application:
/// Save as New Style touches neither the file nor the layout's other
/// edits; Revert Theme Changes gives the object its look back; Save
/// Changes to Theme gives the theme the style, and only then can the
/// theme be renamed (T27).
#[test]
fn lay04_new_style_is_pending() {
    use egui::Color32 as C;
    use fmstore::themes as th;
    let fill = |c| override_style((1, 1), fmstore::layouts::PROP_FILL, c);
    let (mut app, lid, ids) = styled_app(&[(fill([1.0, 0.0, 0.0, 1.0]), None)]);
    let mut bytes = app.doc.as_ref().unwrap().file.bytes().to_vec();
    let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
    let cat = th::read_theme_catalogue(&bytes).unwrap();
    let plain = |t: &&th::Theme| t.internal_id == "org.basecraft.theme.plain";
    let plain = cat.values().find(plain).unwrap().id;
    fmstore::layouts::set_layout_theme(&mut bytes, lid, plain, who, st).unwrap();
    app.open("Shop".into(), bytes);
    let d = app.doc.as_ref().unwrap();
    app.layout = d.layouts.iter().position(|l| l.id == lid).unwrap();
    let mut h = layout_mode_in(harness_for(app));
    styles_of(&mut h, ids[0]);
    // An edit of the layout, not saved.
    h.key_press(egui::Key::ArrowRight);
    h.run_steps(2);
    assert!(designer(&h).changed());
    let raw = |h: &Harness<'_, App>| {
        let o = designer(h).layout.objects.iter();
        o.clone()
            .find(|o| o.id == u64::from(ids[0]))
            .unwrap()
            .style_raw
            .clone()
    };
    let bytes = |h: &Harness<'_, App>| h.state().doc.as_ref().unwrap().file.bytes().to_vec();
    let (file, own) = (bytes(&h), raw(&h));
    let rename = |h: &mut Harness<'_, App>| {
        h.get_by_label(crate::design::panes::t("Theme menu"))
            .click();
        h.run_steps(2);
        let on = item_enabled(h, "Rename Theme…");
        h.key_press(egui::Key::Escape);
        h.run_steps(2);
        styles_of(h, ids[0]);
        on
    };
    assert!(!rename(&mut h));
    let make = |h: &mut Harness<'_, App>| {
        styles_menu(h, "Style menu", "Save as New Style…");
        name_dialog(h, "Set Style Name", "St2");
        assert!(designer(h).theme_dirty() && designer(h).changed());
        assert!(!fmp12::theme::ObjectStyle::parse(&raw(h)).name.is_empty());
        assert_eq!(filled(h, C::RED), 1);
    };
    make(&mut h);
    assert!(bytes(&h) == file, "the file was written");
    styles_menu(&mut h, "Theme menu", "Revert Theme Changes");
    assert!(!designer(&h).theme_dirty());
    assert_eq!(raw(&h), own);
    make(&mut h);
    save_theme_ui(&mut h);
    assert_eq!(filled(&h, C::RED), 1);
    save_layout(&mut h);
    let out = file_of(&h);
    let t = th::read_theme_catalogue(&out)
        .unwrap()
        .remove(&plain)
        .unwrap();
    assert!(th::style_names(&t.metadata).values().any(|n| n == "St2"));
    assert!(stored_layout(&out, lid).styles_raw.is_empty());
    styles_of(&mut h, ids[0]);
    assert!(rename(&mut h));
}

/// FileMaker 26: Layouts › Revert Layout… asks whether to discard the
/// changes. No, Return (🔸) and Escape keep them; Yes undoes them and stays
/// in Layout mode.
#[test]
fn revert_layout_asks_to_discard() {
    let mut h = layout_mode();
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.select([100]);
    ds.nudge(5.0, 0.0);
    for (answer, kept) in [
        ("No", true),
        ("Return", true),
        ("Escape", true),
        ("Yes", false),
    ] {
        h.get_by_label(tr("Layouts")).click();
        h.run_steps(2);
        h.get_by_label_contains(if i18n::french() {
            "Rétablir modèle"
        } else {
            "Revert Layout"
        })
        .click();
        h.run_steps(3);
        h.get_by_label(i18n::revert_layout_question());
        match answer {
            "Return" => h.key_press(egui::Key::Enter),
            "Escape" => h.key_press(egui::Key::Escape),
            _ => h.get_by_label(tr(answer)).click(),
        }
        h.run_steps(3);
        assert!(h.query_by_label(i18n::revert_layout_question()).is_none());
        assert_eq!(designer(&h).changed(), kept, "{answer}");
    }
    assert_eq!(h.state().mode(), Mode::Layout);
}

/// *Enreg. sous nv thème…* gives the new theme what the layout holds; the
/// theme it is made from stays as it was.
#[test]
fn lay04_new_theme_takes_pending_changes() {
    use fmstore::themes as th;
    let red = override_style((1, 1), fmstore::layouts::PROP_FILL, [1.0, 0.0, 0.0, 1.0]);
    let plain = th::ObjectStyle::default_for(th::CLASS_FIELD);
    let (app, lid, ids) = styled_app(&[(red, None), (plain, None)]);
    let mut h = layout_mode_in(harness_for(app));
    styles_of(&mut h, ids[0]);
    let from = designer(&h).layout.theme;
    let before = th::read_theme_catalogue(&file_of(&h)).unwrap()[&from].clone();
    styles_menu(&mut h, "Style menu", "Save Changes to Current Style");
    styles_menu(&mut h, "Theme menu", "Save as New Theme…");
    name_dialog(&mut h, "Set Theme Name", "ThX");
    assert!(!designer(&h).theme_dirty());
    assert_eq!(filled(&h, egui::Color32::RED), 2);
    save_layout(&mut h);
    let out = file_of(&h);
    let l = stored_layout(&out, lid);
    assert!(l.theme != from && l.styles_raw.is_empty());
    assert_eq!(th::read_theme_catalogue(&out).unwrap()[&from], before);
}

/// LAY-14 v1.4 §2.10 (G18, G21, G25): a drag held on the canvas shows the
/// tooltip and a blue line, and drops the object on the alignment, one
/// undo step; without Dynamic Guides it stays where it was let go; a few
/// pixels are no drag, and leave no copy with Ctrl.
#[test]
fn lay14_dynamic_guides_drag() {
    use fmp12::layouts::{Bounds, LayoutObject};
    const BLUE: egui::Color32 = egui::Color32::from_rgb(30, 56, 246);
    let mut app = shop_app();
    let i = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[i];
    l.objects.clear();
    let top = l.parts.iter().find(|p| p.kind == 4).unwrap().top + 40.0;
    for (id, top, left) in [(900, top, 60.0), (901, top + 60.0, 260.0)] {
        l.objects.push(LayoutObject {
            id,
            kind: 5,
            bounds: Bounds {
                top,
                left,
                bottom: top + 40.0,
                right: left + 100.0,
            },
            ..Default::default()
        });
    }
    let mut h = layout_mode_in(harness_for(app));
    let bounds = |h: &Harness<'_, App>, id: u64| {
        let o = designer(h).layout.objects.iter().find(|o| o.id == id);
        let b = &o.unwrap().bounds;
        (b.top, b.left, b.bottom, b.right)
    };
    let blue = |h: &Harness<'_, App>| {
        let on = |s: &egui::Shape| matches!(s, egui::Shape::LineSegment { stroke, .. } if stroke.color == BLUE);
        all_shapes(h).iter().filter(|s| on(s)).count()
    };
    let button = |pos, pressed, modifiers| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers,
    };
    // Presses at a layout point, moves by `by` and holds; then lets go.
    let hold = |h: &mut Harness<'_, App>, from: (f64, f64), by: (f32, f32)| {
        let a = designer(h).canvas_origin + egui::vec2(from.0 as f32, from.1 as f32);
        h.event(egui::Event::PointerMoved(a));
        h.run_steps(1);
        h.event(button(a, true, egui::Modifiers::NONE));
        h.run_steps(1);
        let b = a + egui::vec2(by.0, by.1);
        h.event(egui::Event::PointerMoved(b));
        h.run_steps(3);
        b
    };
    let drop = |h: &mut Harness<'_, App>, at: egui::Pos2| {
        h.event(button(at, false, egui::Modifiers::NONE));
        h.run_steps(2);
    };
    let tip = |h: &Harness<'_, App>, s: String| h.query_all_by_label(&s).count();

    // 57 pt up: 3 pt off, then on the line.
    let p = hold(&mut h, (300.0, top + 80.0), (0.0, -57.0));
    assert_eq!(blue(&h), 1);
    assert_eq!(tip(&h, format!("x: 260 pt\ny: {top} pt")), 1);
    drop(&mut h, p);
    assert_eq!(bounds(&h, 901).0, top);
    assert_eq!(blue(&h), 0);
    h.state_mut().designer.as_mut().unwrap().undo();
    h.run_steps(1);
    assert_eq!(bounds(&h, 901).0, top + 60.0);

    // Up to 9 px: a click.
    let p = hold(&mut h, (300.0, top + 80.0), (9.0, 0.0));
    assert_eq!(
        (
            blue(&h),
            tip(&h, format!("x: 260 pt\ny: {} pt", top + 60.0))
        ),
        (0, 0)
    );
    drop(&mut h, p);
    assert_eq!(bounds(&h, 901).1, 260.0);
    let a = designer(&h).canvas_origin + egui::vec2(300.0, top as f32 + 80.0);
    drag_with(
        &mut h,
        a,
        a + egui::vec2(9.0, 0.0),
        egui::Modifiers::COMMAND,
    );
    assert_eq!(designer(&h).layout.objects.len(), 2);
    assert_eq!(designer(&h).selection(), [901]);

    // The bottom handle (the object is selected), and Dynamic Guides off.
    h.state_mut().designer.as_mut().unwrap().dynamic_guides = false;
    let p = hold(&mut h, (310.0, top + 100.0), (0.0, 20.0));
    assert_eq!(blue(&h), 0);
    assert_eq!(tip(&h, "w: 100 pt\nh: 60 pt".into()), 1);
    let cyan = egui::Color32::from_rgb(0, 255, 255);
    let held = |s: &egui::Shape| matches!(s, egui::Shape::Rect(r) if r.fill == cyan);
    assert_eq!(all_shapes(&h).iter().filter(|s| held(s)).count(), 1);
    drop(&mut h, p);
    assert_eq!(bounds(&h, 901).2, top + 120.0);
    let p = hold(&mut h, (300.0, top + 80.0), (0.0, -57.0));
    assert_eq!(blue(&h), 0);
    assert_eq!(tip(&h, format!("x: 260 pt\ny: {} pt", top + 3.0)), 1);
    drop(&mut h, p);
    assert_eq!(bounds(&h, 901).0, top + 3.0);
}

/// LAY-14 G26, G28: page-break lines, mid grey; one vertical line however
/// wide the layout is.
#[test]
fn lay14_page_break_lines() {
    let mut app = shop_app();
    let i = app.layout;
    let l = &mut app.doc.as_mut().unwrap().layouts[i];
    l.width = 1576.0;
    l.parts.last_mut().unwrap().height += 2400.0;
    let mut h = layout_mode_in(harness_for(app));
    h.state_mut().designer.as_mut().unwrap().show_page_breaks = true;
    h.run_steps(2);
    let o = designer(&h).canvas_origin;
    let (mut xs, mut ys) = (
        std::collections::BTreeSet::new(),
        std::collections::BTreeSet::new(),
    );
    for s in all_shapes(&h) {
        if let egui::Shape::LineSegment {
            points: [a, b],
            stroke,
        } = s
            && stroke == egui::Stroke::new(2.0, egui::Color32::from_gray(102))
        {
            if a.x == b.x {
                xs.insert((a.x - o.x).round() as i32);
            } else {
                ys.insert((a.y - o.y).round() as i32);
            }
        }
    }
    assert_eq!(xs.into_iter().collect::<Vec<_>>(), [572]);
    let ys: Vec<i32> = ys.into_iter().collect();
    assert!(ys.len() >= 2 && (ys[1] - ys[0] - 818).abs() <= 1, "{ys:?}");
}

/// APP-09 v1.4 §2.9–2.10, B31–B33, with the mouse and the menus: a text
/// typed after a click in an open popover goes into it, at bounds relative
/// to it, in the file its field 6; the popover's × hides it and what it
/// holds, Format › Show Popover shows it again, twice too.
#[test]
fn popover_contents_and_cross() {
    let mut h = layout_mode_fast();
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.show_inspector = false;
    ds.set_place(egui::pos2(100.0, 250.0));
    ds.insert_now(crate::design::Tool::PopoverButton);
    ds.controls.popover = None;
    let pb = ds.selection()[0];
    let get = |h: &Harness<'_, App>, id: u64| {
        let l = &designer(h).layout;
        l.objects.iter().find(|o| o.id == id).unwrap().clone()
    };
    let pop = get(&h, pb).popover.unwrap();
    h.run_steps(2);
    let p = get(&h, pop).bounds;
    let at = |h: &Harness<'_, App>, x: f64, y: f64| {
        let b = &p;
        designer(h).canvas_origin + egui::vec2((b.left + x) as f32, (b.top + y) as f32)
    };
    // B31: the insertion point is 50 pt left of the click and 7 above.
    let inside = at(&h, 139.0, 191.0);
    click_at(&mut h, inside);
    h.state_mut().designer.as_mut().unwrap().insert_text_point();
    h.run_steps(1);
    h.event(egui::Event::Text("Dedans".into()));
    h.run_steps(2);
    let text = designer(&h)
        .layout
        .objects
        .iter()
        .find(|o| o.kind == fmp12::layouts::kind::TEXT && o.parent == Some(pop));
    let text = text.expect("the text is in the popover").id;
    let away = at(&h, 20.0, 380.0);
    click_at(&mut h, away);
    let b = get(&h, text).bounds;
    assert_eq!((b.top, b.left, b.bottom), (184.0, 89.0, 207.0));
    // B32: its ×.
    let undo = |h: &mut Harness<'_, App>| h.state_mut().designer.as_mut().unwrap().undo_steps().0;
    let before = undo(&mut h);
    let on_text = at(&h, 95.0, 195.0);
    click_at(&mut h, on_text);
    assert_eq!(designer(&h).selection(), [text]);
    let cross = at(&h, 12.0, 11.0);
    click_at(&mut h, cross);
    assert!(h.query_by_label(tr("Hide Popover")).is_none(), "not hidden");
    assert!(designer(&h).selection().is_empty());
    click_at(&mut h, on_text);
    assert!(!designer(&h).selection().contains(&text), "still picked");
    assert_eq!(undo(&mut h), before, "not an edit");
    // B33: shown again, and still shown.
    let o = designer(&h).canvas_origin;
    for _ in 0..2 {
        click_at(&mut h, o + egui::vec2(110.0, 265.0));
        assert_eq!(designer(&h).selection(), [pb]);
        h.get_by_label(tr("Format")).click();
        h.run_steps(2);
        h.get_by_label(tr("Show Popover")).click();
        h.run_steps(3);
        assert!(h.query_by_label(tr("Hide Popover")).is_some(), "not shown");
    }
    click_at(&mut h, on_text);
    assert_eq!(designer(&h).selection(), [text]);
    // Issue 2: closed when the layout is opened again, until its button is
    // double-clicked.
    let app = h.state_mut();
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_mut().unwrap());
    ds.apply(doc);
    let mut again = crate::design::Designer::new(doc, app.layout);
    again.show_inspector = false;
    app.designer = Some(again);
    h.run_steps(3);
    assert!(h.query_by_label(tr("Hide Popover")).is_none(), "open");
    click_at(&mut h, on_text);
    assert!(!designer(&h).selection().contains(&text), "in the way");
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.select_all();
    assert!(ds.selection().contains(&pb) && !ds.selection().contains(&pop));
    // Long enough after the last click not to be a triple one.
    h.run_steps(100);
    let o = designer(&h).canvas_origin;
    double_click(&mut h, o + egui::vec2(110.0, 265.0));
    assert!(h.query_by_label(tr("Hide Popover")).is_some(), "not shown");
    // B36, B40: with its setup panel; another one shown hides it.
    let ds = h.state_mut().designer.as_mut().unwrap();
    assert_eq!(ds.controls.popover, Some(pb));
    ds.controls.popover = None;
    ds.set_place(egui::pos2(20.0, 600.0));
    ds.insert_now(crate::design::Tool::PopoverButton);
    ds.controls.popover = None;
    let other = ds.selection()[0];
    ds.show_popover();
    assert!(ds.controls.hidden.contains(&pop));
    ds.select([pb]);
    ds.show_popover();
    assert!(!ds.controls.hidden.contains(&pop));
    let other = ds.layout.objects.iter().find(|o| o.id == other).unwrap();
    assert!(ds.controls.hidden.contains(&other.popover.unwrap()));
    // The file: 6 = the text, 17.3 and 18.4 link the two.
    let app = h.state_mut();
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_mut().unwrap());
    ds.apply(doc);
    let id = ds.layout.id;
    let bytes = crate::saved_bytes(doc, None).unwrap();
    let os = fmstore::layouts::read_objects(&bytes, id).unwrap();
    let text = os
        .objects
        .iter()
        .find(|o| o.text.as_deref() == Some("Dedans"))
        .unwrap();
    let holder = os.get(os.parent(text.id).unwrap()).unwrap();
    assert_eq!(holder.kind, fmstore::layouts::OBJ_POPOVER);
    assert_eq!(holder.children, [text.id]);
    let b = text.bounds.unwrap();
    assert_eq!((b.top, b.left, b.bottom), (184.0, 89.0, 207.0));
    assert_eq!(
        holder.record.block(18).unwrap().int(4),
        os.button_of(holder.id).map(u64::from)
    );
}

const ON_PANEL: egui::Vec2 = egui::vec2(60.0, 260.0);
const TAB_ONE: egui::Vec2 = egui::vec2(50.0, 212.0);
const TAB_TWO: egui::Vec2 = egui::vec2(110.0, 212.0);

/// [`shop_app`] in Browse mode, its Invoices layout with a tab control
/// (`slide`: a slide control) and one rectangle on each panel, all at the
/// same place: (the control, its panels, their rectangles).
fn panels_app(slide: bool) -> (Harness<'static, App>, u64, Vec<u64>, Vec<u64>) {
    let mut h = layout_mode();
    let app = h.state_mut();
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_mut().unwrap());
    let rect = |top, left, bottom, right| fmp12::layouts::Bounds {
        top,
        left,
        bottom,
        right,
    };
    if slide {
        ds.insert_now(design::Tool::SlideControl);
        ds.controls.slide = None;
    } else {
        ds.insert_tab_control(
            rect(200.0, 20.0, 370.0, 310.0),
            &["One".into(), "Two".into()],
        );
    }
    let c = ds.selection()[0];
    let objs = &mut ds.layout.objects;
    objs.iter_mut().find(|o| o.id == c).unwrap().bounds = rect(200.0, 20.0, 370.0, 310.0);
    let panels: Vec<u64> = (objs.iter().filter(|o| o.parent == Some(c)))
        .map(|o| o.id)
        .collect();
    let mut on = Vec::new();
    for p in &panels {
        let style = objs[0].style_raw.clone();
        on.push(500 + p);
        objs.insert(
            0,
            fmp12::layouts::LayoutObject {
                id: 500 + p,
                kind: 5,
                parent: Some(*p),
                options: fmp12::layouts::anchor::LEFT | fmp12::layouts::anchor::TOP,
                bounds: rect(40.0, 20.0, 80.0, 120.0),
                style_raw: style,
                ..Default::default()
            },
        );
    }
    ds.select([]);
    ds.apply(doc);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    assert_eq!(h.state().mode(), Mode::Browse);
    (h, c, panels, on)
}

fn toggle_layout_mode(h: &mut Harness<'_, App>) {
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
}

/// Clicks the canvas at `at` (layout coordinates); what is selected then.
fn pick(h: &mut Harness<'_, App>, at: egui::Vec2) -> Vec<u64> {
    let o = designer(h).canvas_origin;
    // Not the second click of a double-click.
    h.run_steps(4);
    click_at(h, o + at);
    designer(h).selection()
}

fn browse_tab<'a>(h: &'a Harness<'_, App>, name: &'a str) -> egui_kittest::Node<'a> {
    h.get_by_role_and_label(egui::accesskit::Role::Tab, name)
}

/// LAY-D6 R30, ded2:886: Layout mode opens on the tab Browse mode showed; a
/// click on a tab brings its panel to the front, where objects are picked,
/// moved, inserted and pasted. None of it is an edit but the edits.
#[test]
fn layout_mode_shows_the_tab_clicked() {
    let (mut h, tc, panels, on) = panels_app(false);
    let objects = |h: &Harness<'_, App>| {
        let app = h.state();
        let d = app.doc.as_ref().unwrap();
        let file = fmp12::File::from_bytes(crate::saved_bytes(d, None).unwrap()).unwrap();
        let all = fmp12::layouts::layouts(&file).unwrap();
        let id = d.layouts[app.layout].id;
        all.into_iter().find(|l| l.id == id).unwrap().objects
    };
    let get = |os: &[fmp12::layouts::LayoutObject], id: u64| {
        os.iter().find(|o| o.id == id).unwrap().clone()
    };
    browse_tab(&h, "Two").click();
    h.run_steps(3);
    toggle_layout_mode(&mut h);
    // (The fixture's own insertion is there to undo.)
    let steps = |h: &mut Harness<'_, App>| h.state_mut().designer.as_mut().unwrap().undo_steps();
    let before = steps(&mut h);
    assert_eq!(pick(&mut h, ON_PANEL), [on[1]], "the tab of Browse mode");
    assert_eq!(pick(&mut h, TAB_ONE), [tc], "the control, as before");
    assert_eq!(pick(&mut h, ON_PANEL), [on[0]], "the first tab in front");
    // Shift keeps the rest of the selection, not what is now behind.
    h.run_steps(4);
    let o = designer(&h).canvas_origin;
    let shift = egui::Modifiers::SHIFT;
    h.event(egui::Event::PointerMoved(o + TAB_TWO));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: o + TAB_TWO,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: shift,
        });
    }
    h.run_steps(2);
    assert!(!designer(&h).selection().contains(&on[0]), "hidden");
    assert_eq!(pick(&mut h, ON_PANEL), [on[1]]);
    assert!(!designer(&h).changed(), "only looked at");
    assert_eq!(steps(&mut h), before, "no undo step");
    // Moved there, it stays there.
    let at = |h: &Harness<'_, App>, id: u64| {
        let o = designer(h).layout.objects.iter().find(|o| o.id == id);
        o.map(|o| (o.parent, o.bounds.left, o.bounds.top)).unwrap()
    };
    let from = (ON_PANEL.x, ON_PANEL.y);
    drag_canvas(&mut h, from, (from.0 + 100.0, from.1 + 40.0));
    let (parent, left, top) = at(&h, on[1]);
    assert_eq!(parent, Some(panels[1]));
    assert!(left > 100.0 && top > 60.0, "moved: {left} {top}");
    // Pasted and drawn: on the front panel too.
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.copy();
    ds.paste();
    let copy = ds.selection()[0];
    assert_ne!(copy, on[1]);
    let (parent, x, y) = at(&h, copy);
    assert_eq!((parent, x, y), (Some(panels[1]), left + 10.0, top + 10.0));
    h.state_mut().designer.as_mut().unwrap().undo();
    // Saved and read again: moved, the default tab as it was.
    save_layout(&mut h);
    let ds = designer(&h);
    assert_eq!(get(&ds.layout.objects, tc).active_child, Some(panels[0]));
    let back = objects(&h);
    assert_eq!(
        get(&back, tc).active_child,
        Some(panels[0]),
        "the default tab"
    );
    let moved = get(&back, on[1]);
    assert_eq!((moved.bounds.left, moved.bounds.top), (left, top));
    assert_eq!(moved.parent, Some(panels[1]));
    // LAY-02 §2.9: Browse mode opens on the default tab.
    toggle_layout_mode(&mut h);
    assert!(h.state().tabs.is_empty());
    let toggled = browse_tab(&h, "One").accesskit_node().toggled();
    assert_eq!(toggled, Some(egui::accesskit::Toggled::True));
}

/// VIS-77, vis-k 921: the arrows of Slide Control Setup show the slide
/// they name; a slide added shows, and the last one removed gives way to
/// the one before it (LAY-D6 R3).
#[test]
fn slide_setup_arrows_show_the_slide() {
    let (mut h, c, _, on) = panels_app(true);
    toggle_layout_mode(&mut h);
    let next = design::controls_ui::t("Next panel");
    let press = |h: &mut Harness<'_, App>, name: &str| {
        h.get_by_label(name).click();
        h.run_steps(3);
    };
    assert_eq!(pick(&mut h, ON_PANEL), [on[0]]);
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.select([c]);
    ds.open_slide_setup();
    h.run_steps(3);
    press(&mut h, next);
    assert_eq!(pick(&mut h, ON_PANEL), [on[1]]);
    press(&mut h, next);
    assert!(designer(&h).selection().is_empty(), "it went behind");
    assert_eq!(pick(&mut h, ON_PANEL), [on[2]]);
    press(&mut h, design::controls_ui::t("Previous panel"));
    assert_eq!(pick(&mut h, ON_PANEL), [on[1]]);
    assert!(!designer(&h).changed());
    press(&mut h, design::controls_ui::t("Add panel"));
    assert_eq!(pick(&mut h, ON_PANEL), [c], "the new one, empty");
    press(&mut h, design::controls_ui::t("Remove panel"));
    assert_eq!(pick(&mut h, ON_PANEL), [on[2]]);
}

/// A front panel that goes (undo, Tab Control Setup) leaves another in
/// front, and the choice is not taken to another layout (ded2:874).
#[test]
fn a_front_tab_gone_leaves_another() {
    let (mut h, tc, panels, on) = panels_app(false);
    toggle_layout_mode(&mut h);
    let setup = |h: &mut Harness<'_, App>, f: &dyn Fn(&mut design::controls_ui::TabDlg)| {
        let ds = h.state_mut().designer.as_mut().unwrap();
        ds.select([tc]);
        ds.open_tab_setup_selected();
        let mut d = ds.controls.tabs.take().unwrap();
        f(&mut d);
        ds.apply_tabs(&d);
        h.run_steps(3);
    };
    // A third tab, in front, undone.
    setup(&mut h, &|d| d.tabs.push((None, "Three".into())));
    assert_eq!(pick(&mut h, egui::vec2(180.0, 212.0)), [tc]);
    assert_eq!(pick(&mut h, ON_PANEL), [tc], "empty");
    h.state_mut().designer.as_mut().unwrap().undo();
    h.run_steps(3);
    assert_eq!(pick(&mut h, ON_PANEL), [on[0]], "the default one");
    // R2: the last tab, in front, deleted: the first one; back by undo.
    pick(&mut h, TAB_TWO);
    assert_eq!(pick(&mut h, ON_PANEL), [on[1]]);
    setup(&mut h, &|d| drop(d.tabs.remove(1)));
    assert_eq!(pick(&mut h, ON_PANEL), [on[0]]);
    h.state_mut().designer.as_mut().unwrap().undo();
    // The first one in front, deleted: the next, now the default.
    setup(&mut h, &|d| drop(d.tabs.remove(0)));
    assert_eq!(pick(&mut h, ON_PANEL), [on[1]]);
    let o = designer(&h).layout.objects.iter().find(|o| o.id == tc);
    assert_eq!(o.unwrap().active_child, Some(panels[1]));
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.undo();
    toggle_layout_mode(&mut h);
    // Another layout and back: the default tab.
    browse_tab(&h, "Two").click();
    h.run_steps(3);
    let here = h.state().layout;
    let other = (0..h.state().doc.as_ref().unwrap().layouts.len()).find(|i| *i != here);
    h.state_mut().go_to_layout(other.unwrap());
    h.run_steps(2);
    assert!(h.state().tabs.is_empty(), "kept on another layout");
    h.state_mut().go_to_layout(here);
    h.run_steps(2);
    let toggled = browse_tab(&h, "One").accesskit_node().toggled();
    assert_eq!(toggled, Some(egui::accesskit::Toggled::True));
}

/// APP-01 §2.3: the shortcuts that the View, Layouts and Arrange menus show
/// run their commands, with Command on a Mac, and none acts as the same key
/// with fewer keys held: Ctrl+Alt+L locks, or does nothing with nothing
/// selected, and never leaves Layout mode as Ctrl+L does.
#[test]
fn layout_shortcuts_run_their_commands() {
    use egui::{Key as K, Modifiers as M, os::OperatingSystem as Os};
    type On = fn(&design::Designer) -> bool;
    let (alt, shift, alone) = (M::ALT, M::SHIFT, M::NONE);
    let press = |h: &mut Harness<'_, App>, m, k| {
        h.key_press_modifiers(m, k);
        h.run_steps(2);
    };
    let edges = |h: &Harness<'_, App>, right: bool| {
        [100, 101, 102].map(|id| {
            let o = designer(h).layout.objects.iter().find(|o| o.id == id);
            let b = &o.unwrap().bounds;
            if right { b.right } else { b.left }
        })
    };
    for (os, cmd) in [
        (Os::Windows, M::CTRL | M::COMMAND),
        (Os::Mac, M::MAC_CMD | M::COMMAND),
    ] {
        let mut h = layout_mode();
        h.ctx.set_os(os);
        let settings: [(M, K, On); 9] = [
            (alt | shift, K::R, |d| d.show_rulers),
            (alt, K::Y, |d| d.show_grid),
            (alt | shift, K::Y, |d| d.snap_grid),
            (alt, K::X, |d| d.show_guides),
            (alt | shift, K::X, |d| d.snap_guides),
            (alt, K::B, |d| d.dynamic_guides),
            (alone, K::I, |d| d.show_inspector),
            (alt, K::K, |d| d.show_objects && d.objects_tab == 0),
            (alt, K::N, |d| d.show_objects && d.objects_tab == 2),
        ];
        for (m, k, on) in settings {
            let was = on(designer(&h));
            press(&mut h, cmd | m, k);
            assert_eq!(on(designer(&h)), !was, "{os:?}: {m:?} {k:?}");
        }
        assert!(!h.state().launch.open, "{os:?}: Quick Open");
        let bar = h.state().win.toolbar;
        press(&mut h, cmd | alt, K::S);
        assert_eq!(h.state().win.toolbar, !bar, "{os:?}: the status toolbar");
        // A Mac's own list has other keys for the zoom.
        if os == Os::Windows {
            press(&mut h, alone, K::F3);
            assert!(h.state().win.zoom > 100, "{}", h.state().win.zoom);
            press(&mut h, shift, K::F3);
        }

        // Nothing selected: Lock is greyed.
        press(&mut h, cmd | alt, K::L);
        assert!(h.state().mode() == Mode::Layout, "{os:?}: left the layout");
        h.state_mut().designer.as_mut().unwrap().select([100]);
        press(&mut h, cmd | alt, K::L);
        assert_eq!(designer(&h).movable_count(), 0, "{os:?}: locked");
        press(&mut h, cmd | alt | shift, K::L);
        assert_eq!(designer(&h).movable_count(), 1, "{os:?}: unlocked");
        press(&mut h, cmd | shift, K::L);
        assert!(h.state().mode() == Mode::Layout, "{os:?}: Align Left");
        let place = |h: &Harness<'_, App>| {
            let all = &designer(h).layout.objects;
            all.iter().position(|o| o.id == 100).unwrap()
        };
        let last = designer(&h).layout.objects.len() - 1;
        for (m, k, at) in [
            (alt, K::J, last),
            (alt | shift, K::F, last - 1),
            (alt, K::F, 0),
            (alt | shift, K::J, 1),
        ] {
            press(&mut h, cmd | m, k);
            assert_eq!(place(&h), at, "{os:?}: {m:?} {k:?}");
        }
        let all = [100, 101, 102];
        h.state_mut().designer.as_mut().unwrap().select(all);
        press(&mut h, cmd, K::R);
        assert!(designer(&h).group_selected(), "{os:?}: grouped");
        press(&mut h, cmd | shift, K::R);
        assert!(!designer(&h).group_selected(), "{os:?}: ungrouped");
        press(&mut h, cmd | alt, K::ArrowLeft);
        assert_eq!(edges(&h, false), [10.0; 3], "{os:?}: aligned");
        press(&mut h, cmd, K::S);
        assert!(!designer(&h).changed(), "{os:?}: saved");
        assert!(h.state().mode() == Mode::Layout);
        let arrows = if os == Os::Mac { M::CTRL } else { cmd };
        press(&mut h, arrows, K::ArrowUp);
        assert_eq!(h.state().layout, 0, "{os:?}: the layout before");
        press(&mut h, arrows, K::ArrowDown);
        assert_eq!(h.state().layout, 1, "{os:?}: the next one");
        press(&mut h, cmd, K::N);
        assert!(
            h.query_all_by_label("Computer").next().is_some(),
            "{os:?}: a new layout"
        );
    }
    // The French menus write Ctrl+Alt+Droite.
    let mut h = layout_mode();
    crate::i18n::set_french(Some(true));
    h.state_mut().designer.as_mut().unwrap().select([100, 101]);
    press(&mut h, M::COMMAND | alt, K::ArrowRight);
    crate::i18n::set_french(None);
    assert_eq!(edges(&h, true), [260.0, 260.0, 390.0]);
}

/// A custom menu set shows in Browse, Find and Preview mode only (SCH-08
/// v1.4 §2.5): in Layout mode the menus are the standard ones, and the
/// shortcuts theirs. The set here has no Arrange menu, and Ctrl+Alt+L is one
/// of its own commands'.
#[test]
fn layout_shortcuts_under_a_custom_menu_set() {
    use fmstore::menus::{self as mn, NewItem, NewMenu, modifier};
    let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
    let mut app = shop_app();
    let d = app.doc.as_mut().unwrap();
    design::write_layouts(d).unwrap();
    let mut b = d.file.bytes().to_vec();
    let view = mn::create_menu_from_standard(&mut b, 4, who, st).unwrap();
    let own = NewMenu {
        name: "Own",
        comment: "",
        title: None,
        options: mn::OPTIONS_OBSERVED,
    };
    let own = mn::create_menu(&mut b, &own, who, st).unwrap();
    let copy = NewItem::Command {
        command: mn::cmd::COPY,
        name: None,
    };
    mn::add_menu_item(&mut b, own, &copy, None, who, st).unwrap();
    let keys = (b'L', modifier::CTRL | modifier::ALT);
    mn::set_item_overrides(&mut b, own, 0, Some(keys), false, who, st).unwrap();
    let set = mn::create_menu_set(&mut b, "Short", "", &[view, own], who, st).unwrap();
    mn::write_default_set(&mut b, set, st).unwrap();
    d.db.reload_schema(&mut d.file, b).unwrap();
    app.refresh_menus();

    let mut h = harness_for(app);
    h.run_steps(2);
    let shows = |h: &Harness<'_, App>, menu| h.query_all_by_label(menu).next().is_some();
    assert!(shows(&h, "Own") && !shows(&h, "Scripts"), "the set's menus");
    let mut h = layout_mode_in(h);
    assert!(
        !shows(&h, "Own") && shows(&h, "Arrange"),
        "the standard ones"
    );
    h.state_mut().designer.as_mut().unwrap().select([100]);
    h.key_press_modifiers(
        egui::Modifiers::COMMAND | egui::Modifiers::ALT,
        egui::Key::L,
    );
    h.run_steps(2);
    assert!(h.state().mode() == Mode::Layout);
    assert_eq!(designer(&h).movable_count(), 0, "locked");
}

/// Objects `ids` selected, the Inspector on `tab`.
fn inspect(h: &mut Harness<'_, App>, ids: &[u64], tab: &'static str) {
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.select(ids.iter().copied());
    ds.tab = match tab {
        "Position" => design::Tab::Position,
        "Styles" => design::Tab::Styles,
        "Appearance" => design::Tab::Appearance,
        _ => design::Tab::Data,
    };
    h.run_steps(3);
}

fn object(h: &Harness<'_, App>, id: u64) -> fmp12::layouts::LayoutObject {
    let l = &designer(h).layout;
    l.objects.iter().find(|o| o.id == id).unwrap().clone()
}

/// The local value of property `p` of object `id`, in `state`.
fn local_prop(h: &Harness<'_, App>, id: u64, state: u32, p: u32) -> Option<fmp12::theme::Value> {
    let s = fmp12::theme::ObjectStyle::parse(&object(h, id).style_raw);
    s.local.get(&(fmp12::theme::SELF, state))?.get(&p).cloned()
}

/// A local value given to object `id` behind the Inspector's back.
fn give_prop(h: &mut Harness<'_, App>, id: u64, state: u32, p: u32, v: &fmp12::theme::Value) {
    let ds = h.state_mut().designer.as_mut().unwrap();
    let o = ds.layout.objects.iter_mut().find(|o| o.id == id).unwrap();
    o.style_raw =
        fmp12::theme::with_local_prop(&o.style_raw, fmp12::theme::SELF, state, p, Some(v));
}

fn flat(r: f32, g: f32, b: f32) -> fmp12::theme::Value {
    fmp12::theme::Value::Color(fmp12::theme::Rgba { r, g, b, a: 1.0 })
}

/// The Inspector's `button`, clicked.
fn press(h: &mut Harness<'_, App>, button: &str) {
    h.get_by_label(button).click();
    h.run_steps(3);
}

/// `item` chosen in the Inspector's list `list`.
fn choose(h: &mut Harness<'_, App>, list: &str, item: &str) {
    use egui::accesskit::Role;
    h.get_by_role_and_label(Role::ComboBox, list).click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, item).click();
    h.run_steps(3);
}

/// Every box of the Inspector entered and left with Tab, for one object
/// and for two, leaves the layout byte for byte as it was.
#[test]
fn looking_in_the_inspector_changes_nothing() {
    use egui::accesskit::Role;
    use fmp12::theme::{Length, NORMAL, Unit, Value, prop};
    let mut h = layout_mode_fast();
    let ds = h.state_mut().designer.as_mut().unwrap();
    for o in &mut ds.layout.objects {
        o.bounds.left += 0.123_456;
        o.bounds.bottom += 0.345_678;
    }
    let odd = |v| Length {
        value: v,
        unit: Unit::Pt,
    };
    give_prop(
        &mut h,
        100,
        NORMAL,
        prop::FONT_SIZE,
        &Value::Length(odd(11.123_456)),
    );
    for i in 0..4 {
        let v = Value::Pair(odd(3.123_456), odd(3.123_456));
        give_prop(&mut h, 100, NORMAL, prop::BORDER_RADIUS + i, &v);
    }
    let was = designer(&h).layout.clone();
    let mut boxes = 0;
    for ids in [&[100][..], &[100, 101], &[]] {
        for tab in ["Position", "Appearance", "Data"] {
            inspect(&mut h, ids, tab);
            for role in [Role::TextInput, Role::SpinButton] {
                for i in 0..h.query_all_by_role(role).count() {
                    let Some(n) = h.query_all_by_role(role).nth(i) else {
                        continue;
                    };
                    if n.accesskit_node().is_disabled() {
                        continue;
                    }
                    n.focus();
                    h.run_steps(2);
                    h.key_press(egui::Key::Tab);
                    h.run_steps(2);
                    boxes += 1;
                    assert_eq!(designer(&h).layout, was, "{ids:?} {tab} {role:?} {i}");
                }
            }
        }
    }
    assert!(boxes > 20, "{boxes}");
}

/// The Inspector's Copy Style and Paste Style take the object's own
/// changes alone: the other keeps its named style and its rotation.
#[test]
fn inspector_pastes_a_style_over_the_changes_alone() {
    use fmp12::theme::{NORMAL, ObjectStyle, Value, prop};
    let t = design::panes::t;
    let mut h = layout_mode_fast();
    let red = flat(1.0, 0.0, 0.0);
    give_prop(&mut h, 100, NORMAL, prop::BACKGROUND_COLOR, &red);
    give_prop(&mut h, 101, NORMAL, prop::FONT_WEIGHT, &Value::Enum(7));
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.select([101]);
    ds.rotate();
    let o = ds.layout.objects.iter_mut().find(|o| o.id == 101).unwrap();
    o.style_raw = fmp12::theme::with_style_name(&o.style_raw, "X9", "X9");
    let turned = fmstore::themes::style_rotation(&o.style_raw);
    let was = object(&h, 101);
    inspect(&mut h, &[100], "Appearance");
    press(&mut h, t("Copy style"));
    inspect(&mut h, &[101], "Appearance");
    press(&mut h, t("Paste style"));
    let now = object(&h, 101);
    assert_eq!(ObjectStyle::parse(&now.style_raw).name, "X9");
    assert_eq!(fmstore::themes::style_rotation(&now.style_raw), turned);
    assert_ne!(turned, 0);
    assert_eq!(
        local_prop(&h, 101, NORMAL, prop::BACKGROUND_COLOR),
        Some(red)
    );
    assert_eq!(local_prop(&h, 101, NORMAL, prop::FONT_WEIGHT), None);
    h.state_mut().designer.as_mut().unwrap().undo();
    assert_eq!(object(&h, 101), was, "one step");
    assert_eq!(local_prop(&h, 100, NORMAL, 613), None, "no rotation given");
}

/// *Hover* chosen in the Inspector: edits go to it alone, the other
/// states keep theirs; its copy pasted replaces that state alone; another
/// object is shown in its normal state.
#[test]
fn inspector_edits_one_state() {
    use crate::look::HOVER;
    use fmp12::theme::{NORMAL, prop};
    let t = design::panes::t;
    let mut h = layout_mode_fast();
    let (red, blue) = (flat(1.0, 0.0, 0.0), flat(0.0, 0.0, 1.0));
    for id in [100, 101] {
        give_prop(&mut h, id, NORMAL, prop::BACKGROUND_COLOR, &red);
    }
    give_prop(&mut h, 101, HOVER, prop::COLOR, &blue);
    let fill = |h: &Harness<'_, App>, id, state| local_prop(h, id, state, prop::BACKGROUND_COLOR);
    inspect(&mut h, &[100], "Appearance");
    choose(&mut h, t("Object state"), t("Hover"));
    assert_eq!(designer(&h).look_state(), HOVER);
    choose(&mut h, t("Fill"), tr("None"));
    choose(&mut h, t("Line width"), "3");
    let none = fill(&h, 100, HOVER);
    shot(&mut h, "inspector_hover");
    assert!(none.is_some());
    assert_eq!(fill(&h, 100, NORMAL), Some(red.clone()));
    assert_eq!(local_prop(&h, 100, NORMAL, prop::BORDER_WIDTH), None);
    assert!(local_prop(&h, 100, HOVER, prop::BORDER_WIDTH).is_some());
    press(&mut h, t("Copy state"));
    inspect(&mut h, &[101], "Appearance");
    assert_eq!(designer(&h).look_state(), NORMAL);
    choose(&mut h, t("Object state"), t("Hover"));
    let was = object(&h, 101);
    press(&mut h, t("Paste state"));
    assert_eq!(fill(&h, 101, HOVER), none);
    assert_eq!(local_prop(&h, 101, HOVER, prop::COLOR), None);
    assert_eq!(fill(&h, 101, NORMAL), Some(red));
    h.state_mut().designer.as_mut().unwrap().undo();
    assert_eq!(object(&h, 101), was, "one step");
    // The Format menu's text colour goes to the state shown too.
    let app = h.state_mut();
    let ds = app.designer.as_mut().unwrap();
    let color = crate::textstyle::Fmt::Color([200, 0, 100]);
    assert!(ds.format_texts(app.doc.as_mut().unwrap(), &color));
    assert_eq!(local_prop(&h, 101, NORMAL, prop::COLOR), None);
    assert!(local_prop(&h, 101, HOVER, prop::COLOR).is_some());
}

/// A line width set on two objects leaves each its own line colour.
#[test]
fn inspector_sets_one_line_setting_of_several_objects() {
    use fmp12::theme::{NORMAL, Value, prop};
    let t = design::panes::t;
    let mut h = layout_mode_fast();
    let colors = [flat(1.0, 0.0, 0.0), flat(0.0, 0.0, 1.0)];
    for (id, c) in [100, 101].into_iter().zip(&colors) {
        for i in 0..4 {
            give_prop(&mut h, id, NORMAL, prop::BORDER_COLOR + i, c);
            give_prop(&mut h, id, NORMAL, prop::BORDER_STYLE + i, &Value::Enum(6));
        }
    }
    inspect(&mut h, &[100, 101], "Appearance");
    choose(&mut h, t("Line width"), "3");
    for (id, c) in [100, 101].into_iter().zip(colors) {
        for i in 0..4 {
            let of = |p| local_prop(&h, id, NORMAL, p + i);
            assert_eq!(of(prop::BORDER_COLOR), Some(c.clone()));
            assert_eq!(of(prop::BORDER_STYLE), Some(Value::Enum(6)));
            assert!(matches!(of(prop::BORDER_WIDTH), Some(Value::Length(l)) if l.value == 3.0));
        }
    }
    // The same on one of them alone is undone alone.
    let was = object(&h, 101);
    inspect(&mut h, &[101], "Appearance");
    choose(&mut h, t("Line width"), "5");
    assert_ne!(object(&h, 101), was);
    h.state_mut().designer.as_mut().unwrap().undo();
    assert_eq!(object(&h, 101), was);
}

/// The pencil of *Hide object when* opens the formula dialog on the text
/// typed, one that does not compile included; *Cancel* keeps it.
#[test]
fn inspector_pencil_keeps_a_formula_that_does_not_compile() {
    let t = design::panes::t;
    let mut h = layout_mode_fast();
    inspect(&mut h, &[101], "Data");
    retype(&mut h, tr("Hide object when"), "1 + (");
    let was = object(&h, 101);
    h.get_all_by_label(t("Pencil")).next().unwrap().click();
    h.run_steps(3);
    let shown = |h: &Harness<'_, App>| {
        let of = |n: egui_kittest::Node<'_>| n.accesskit_node().value();
        (h.get_all_by_role(egui::accesskit::Role::MultilineTextInput)
            .map(of))
        .any(|v| v.as_deref() == Some("1 + ("))
    };
    assert!(shown(&h));
    h.get_by_label("OK").click();
    h.run_steps(3);
    assert!(shown(&h), "refused, the text kept");
    h.get_by_label(tr("Cancel")).click();
    h.run_steps(3);
    assert_eq!(object(&h, 101), was);
    let boxed = h
        .get_all_by_role(egui::accesskit::Role::TextInput)
        .find(|n| n.accesskit_node().label().as_deref() == Some(tr("Hide object when")))
        .and_then(|n| n.accesskit_node().value());
    assert_eq!(boxed.as_deref(), Some("1 + ("));
    // A good one is stored, and undone in one step.
    retype(&mut h, tr("Hide object when"), "1 + 1");
    assert!(object(&h, 101).hide.is_some());
}

/// The tooltip's pencil stores the formula written in the dialog.
#[test]
fn inspector_tooltip_pencil_stores_the_formula() {
    use egui::accesskit::Role;
    let mut h = layout_mode_fast();
    inspect(&mut h, &[101], "Position");
    let was = object(&h, 101);
    press(&mut h, design::panes::t("Edit tooltip"));
    h.get_all_by_role(Role::MultilineTextInput)
        .next()
        .unwrap()
        .focus();
    h.run_steps(2);
    h.event(egui::Event::Text("1 + 2".into()));
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
    assert!(object(&h, 101).tooltip.is_some());
    h.state_mut().designer.as_mut().unwrap().undo();
    assert_eq!(object(&h, 101), was, "one step");
}

/// In French, positions are shown with three decimals and a comma, and
/// typed with one.
#[test]
fn inspector_numbers_take_a_comma_in_french() {
    let mut h = layout_mode_fast();
    // After the start, which sets the preferences' language.
    crate::i18n::set_french(Some(true));
    let ds = h.state_mut().designer.as_mut().unwrap();
    let o = ds.layout.objects.iter_mut().find(|o| o.id == 101).unwrap();
    o.bounds.left = 28.346_456;
    inspect(&mut h, &[101], "Position");
    let left = |h: &Harness<'_, App>| {
        h.get_all_by_role(egui::accesskit::Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some(tr("Left")))
            .and_then(|n| n.accesskit_node().value())
    };
    assert_eq!(left(&h).as_deref(), Some("28,346"));
    retype(&mut h, tr("Left"), "12,25");
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(object(&h, 101).bounds.left, 12.25);
    assert_eq!(left(&h).as_deref(), Some("12,25"));
    crate::i18n::set_french(None);
}

/// With nothing selected, Position shows the layout's width, which can be
/// typed; its sections fold and stay so for an object selected next.
#[test]
fn inspector_without_selection_and_folded_sections() {
    use egui::accesskit::Role;
    let t = design::panes::t;
    let mut h = layout_mode_fast();
    inspect(&mut h, &[], "Position");
    let width = designer(&h).layout.width + 50.0;
    retype(&mut h, tr("Width"), &width.to_string());
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    assert_eq!(designer(&h).layout.width, width);
    shot(&mut h, "inspector_nothing");
    let has = |h: &Harness<'_, App>, name: &str| {
        h.query_all_by_role(Role::TextInput)
            .any(|n| n.accesskit_node().label().as_deref() == Some(name))
    };
    assert!(has(&h, tr("Left")));
    let fold = |h: &mut Harness<'_, App>, title: &str| {
        // (Under the tab of the same name.)
        let all = h.get_all_by_role_and_label(Role::Button, title);
        let low = all.max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
        low.unwrap().click();
        h.run_steps(3);
    };
    fold(&mut h, tr("Position"));
    assert!(!has(&h, tr("Left")));
    inspect(&mut h, &[101], "Position");
    assert!(!has(&h, tr("Left")));
    fold(&mut h, tr("Position"));
    assert!(has(&h, tr("Left")));
    // *Field* opens above the other sections, which stay.
    inspect(&mut h, &[100], "Data");
    assert!(
        h.query_by_role_and_label(Role::ComboBox, t("In Browse mode"))
            .is_some()
    );
    fold(&mut h, t("Field"));
    shot(&mut h, "inspector_data");
    assert!(
        h.query_by_role_and_label(Role::ComboBox, t("In Browse mode"))
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::ComboBox, t("Field format"))
            .is_none()
    );
    // A text field's formats are greyed.
    inspect(&mut h, &[101], "Data");
    let n = h.get_by_role_and_label(Role::ComboBox, t("Field format"));
    assert!(n.accesskit_node().is_disabled());
}

/// The third and fourth group buttons run Add to Group and Remove from
/// Group; the red menus of Appearance run the style's commands.
#[test]
fn inspector_group_buttons_and_appearance_menus() {
    use fmp12::theme::{NORMAL, prop};
    let t = design::panes::t;
    let mut h = layout_mode_fast();
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.select([100, 101]);
    ds.group();
    let g = ds.layout.objects.iter().find(|o| o.id == 100).unwrap();
    let g = g.parent.unwrap();
    inspect(&mut h, &[g, 102], "Position");
    let button = |i: usize, name| match crate::i18n::french() {
        true => format!("{} {i}", t("Group")),
        false => t(name).to_owned(),
    };
    press(&mut h, &button(3, "Add to Group"));
    assert_eq!(object(&h, 102).parent, Some(g));
    inspect(&mut h, &[102], "Position");
    press(&mut h, &button(4, "Remove from Group"));
    assert_eq!(object(&h, 102).parent, None);
    give_prop(
        &mut h,
        102,
        NORMAL,
        prop::BACKGROUND_COLOR,
        &flat(1.0, 0.0, 0.0),
    );
    inspect(&mut h, &[102], "Appearance");
    let red = |h: &Harness<'_, App>| {
        (all_shapes(h).iter()).any(|s| {
            matches!(s, egui::Shape::Circle(c)
            if c.fill == egui::Color32::from_rgb(0xE8, 0x11, 0x23))
        })
    };
    assert!(red(&h));
    styles_menu(&mut h, "Style menu", "Revert Changes to Style");
    assert_eq!(local_prop(&h, 102, NORMAL, prop::BACKGROUND_COLOR), None);
    assert!(!red(&h));
}

/// The combo box that shows `now`, its item `item` picked.
fn pick_from(h: &mut Harness<'_, App>, now: &str, item: &str) {
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some(now))
        .unwrap()
        .click();
    h.run_steps(2);
    h.get_all_by_label(item).last().unwrap().click();
    h.run_steps(3);
}

/// APP-07 §2.1: the portal tool opens « Table externe » itself, on
/// FileMaker's defaults; with its fields, its settings make one step. Its
/// list leaves the tables no link leads to under their own heading, and its
/// last entry opens Manage Database, the dialog waiting under it.
#[test]
fn the_portal_tool_opens_portal_setup() {
    use fmp12::layouts::{kind, portal_flags as pf};
    let (mut app, lto, item, qty) = lines_app(false);
    let d = app.doc.as_mut().unwrap();
    d.db.add_table(&mut d.file, "Alone").unwrap();
    let mut h = layout_mode_in(harness_for(app));
    let n = designer(&h).layout.objects.len();
    h.state_mut()
        .designer
        .as_mut()
        .unwrap()
        .set_tool(design::Tool::Portal);
    h.run_steps(1);
    drag_canvas(&mut h, (20.0, 300.0), (320.0, 420.0));
    h.run_steps(2);
    assert!(
        h.get_all_by_label("OK")
            .last()
            .unwrap()
            .accesskit_node()
            .is_disabled()
    );
    pick_from(&mut h, tr("<Select>"), tr("Manage Database…"));
    assert!(h.state().manage_db.is_some());
    assert!(h.query_by_label(tr("Show vertical scroll bar")).is_none());
    h.state_mut().manage_db = None;
    h.run_steps(3);
    pick_from(&mut h, tr("<Select>"), "Alone");
    pick_from(&mut h, "Alone", "Lines");
    h.get_by_label(tr("Show vertical scroll bar")).click();
    h.run_steps(2);
    h.get_all_by_label("OK").last().unwrap().click();
    h.run_steps(3);
    h.get_by_label(tr("Move All")).click();
    h.run_steps(2);
    h.get_all_by_label("OK").last().unwrap().click();
    h.run_steps(3);
    let ds = designer(&h);
    let o = ds
        .layout
        .objects
        .iter()
        .find(|o| o.kind == kind::PORTAL)
        .unwrap();
    assert_eq!(
        o.portal.map(|p| (p.0 & 0xFFF, p.1, p.2)),
        Some((lto.into(), 3, 1))
    );
    assert_eq!(o.portal_flags, pf::NEW | pf::SCROLL_BAR);
    let row: Vec<u64> = (ds.layout.objects.iter())
        .filter(|x| x.parent == Some(o.id))
        .filter_map(|x| x.field.map(|f| f.1))
        .collect();
    assert!(row.contains(&item.into()) && row.contains(&qty.into()));
    h.state_mut().designer.as_mut().unwrap().undo();
    assert_eq!(designer(&h).layout.objects.len(), n, "one step");
}

/// Portal Setup's OK on a portal left as it was changes nothing, a stored
/// order with its box off included.
#[test]
fn portal_setup_without_change_keeps_the_portal() {
    use fmp12::layouts::portal_flags as pf;
    let (app, lto, item, qty) = lines_app(false);
    let mut h = harness_for(app);
    h.run_steps(3);
    let (portal, _) = with_portal(&mut h, lto, &[item, qty]);
    let app = h.state_mut();
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    let o = ds
        .layout
        .objects
        .iter_mut()
        .find(|o| o.id == portal)
        .unwrap();
    let key = fmp12::graph::SortKey::new(lto, item, fmp12::scripts::SortOrder::Descending);
    o.portal_sort = vec![key];
    o.portal_flags &= !pf::SORT;
    let before = ds.layout.clone();
    ds.open_portal_setup(portal, doc);
    h.run_steps(3);
    h.get_all_by_label(tr("OK")).last().unwrap().click();
    h.run_steps(3);
    assert_eq!(designer(&h).layout, before);
}

/// A portal without a scroll bar shows its fields to its edge.
#[test]
fn portal_fields_reach_the_edge() {
    let (app, lto, item, qty) = lines_app(false);
    let mut h = harness_for(app);
    h.run_steps(3);
    let (portal, rect) = with_portal(&mut h, lto, &[item, qty]);
    h.run_steps(2);
    let right = designer(&h).canvas_origin.x + rect.right as f32;
    for (bar, want) in [
        (0, right),
        (fmp12::layouts::portal_flags::SCROLL_BAR, right - 30.0),
    ] {
        let ds = h.state_mut().designer.as_mut().unwrap();
        let o = ds
            .layout
            .objects
            .iter_mut()
            .find(|o| o.id == portal)
            .unwrap();
        o.portal_flags = bar;
        h.run_steps(2);
        let shapes = &h.output().shapes;
        let clip = shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Text(t) if t.galley.text() == "::Qty" => Some(s.clip_rect.right()),
            _ => None,
        });
        // (The field's own box may end before.)
        let clip = clip.unwrap();
        assert!(
            clip <= want && (bar == 0 || clip <= right - 30.0),
            "{clip} {want}"
        );
    }
    let o = fmp12::layouts::LayoutObject::default();
    let r = egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(100.0, 50.0));
    assert_eq!(crate::chrome::portal_right(&o, r, 1.0), 99.0);
}

/// LAY-14 §2.7 (G16): the click elsewhere that ends the typing of Insert ›
/// Text keeps the new text selected.
#[test]
fn a_click_ends_typing_and_keeps_the_text() {
    let mut h = layout_mode();
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.insert_text_point();
    h.run_steps(2);
    h.event(egui::Event::Text("Bonjjour".into()));
    h.run_steps(3);
    let id = designer(&h).selection()[0];
    let at = designer(&h).canvas_origin + egui::vec2(200.0, 200.0);
    click_at(&mut h, at);
    h.run_steps(2);
    let ds = designer(&h);
    let o = ds.layout.objects.iter().find(|o| o.id == id).unwrap();
    assert_eq!(o.text.as_deref(), Some("Bonjjour"));
    assert_eq!(ds.selection(), [id]);
    // The next one is an ordinary click.
    click_at(&mut h, at + egui::vec2(60.0, 60.0));
    assert!(designer(&h).selection().is_empty());
}

/// Ctrl+Alt with Y, Z, A, D or V is not the shortcut without Alt (V pastes
/// the style only).
#[test]
fn layout_keys_ask_for_their_own_modifiers() {
    use egui::{Key, Modifiers};
    let mut h = layout_mode();
    let ds = h.state_mut().designer.as_mut().unwrap();
    let id = ds.insert_new_text("A".into(), 0);
    ds.copy();
    ds.undo();
    let n = ds.layout.objects.len();
    let alt = Modifiers::COMMAND | Modifiers::ALT;
    for k in [Key::Y, Key::Z, Key::A, Key::D, Key::V] {
        let ds = h.state_mut().designer.as_mut().unwrap();
        ds.select([]);
        h.event(egui::Event::ModifiersChanged(alt));
        if k == Key::V {
            h.event(egui::Event::Paste("x".into()));
        }
        h.key_press_modifiers(alt, k);
        h.run_steps(2);
        h.event(egui::Event::ModifiersChanged(Modifiers::NONE));
        h.run_steps(1);
        let ds = designer(&h);
        assert_eq!(
            (ds.layout.objects.len(), ds.selection().len()),
            (n, 0),
            "{k:?}"
        );
    }
    h.key_press_modifiers(Modifiers::COMMAND, Key::Y);
    h.run_steps(2);
    assert!(designer(&h).layout.objects.iter().any(|o| o.id == id));
}

/// VIS-02 §2: the panes and their tabs are as they were left.
#[test]
fn the_panes_are_kept() {
    let mut h = layout_mode();
    assert!(designer(&h).show_objects && designer(&h).show_inspector);
    let ds = h.state_mut().designer.as_mut().unwrap();
    (ds.show_objects, ds.objects_tab, ds.tab) = (false, 2, design::Tab::Data);
    h.run_steps(2);
    let d = h.state().doc.as_ref().unwrap();
    let ds = design::Designer::new(d, 0);
    assert_eq!(
        (ds.show_objects, ds.show_inspector, ds.objects_tab, ds.tab),
        (false, true, 2, design::Tab::Data)
    );
}

/// VIS-02 §4: the toolbar's Field tool, Element tool, Format Painter and Aa
/// work.
#[test]
fn the_last_tools_of_the_toolbar_work() {
    let t = crate::layout_toolbar::t;
    let mut h = layout_mode();
    let press = |h: &mut Harness<'_, App>, l: &'static str| {
        h.get_all_by_role(egui::accesskit::Role::Button)
            .find(|n| n.accesskit_node().label().as_deref() == Some(l))
            .unwrap()
            .click();
        h.run_steps(3);
    };
    press(&mut h, t("Format painter"));
    assert!(designer(&h).painter_armed());
    press(&mut h, t("Format painter"));
    assert!(!designer(&h).painter_armed());
    press(&mut h, t("Field tool"));
    assert!(designer(&h).current_tool() == design::Tool::Field);
    for mode in ["layout", "browse"] {
        let was = h.state().menu_state.formatting_bar;
        press(&mut h, "Aa");
        assert_ne!(h.state().menu_state.formatting_bar, was, "{mode}");
        h.state_mut().browse_mode();
        h.run_steps(3);
    }
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    press(&mut h, t("Element tool"));
    assert!(designer(&h).parts_ui.is_some(), "a new part");
}

/// LAY-13 §2.1 (I04, I05): a check box or radio button set without a value
/// list says so.
#[test]
fn a_set_without_its_list_says_so() {
    let mut h = layout_mode();
    let missing = tr("<Value List Missing>");
    let n = |h: &Harness<'_, App>| painted(h).iter().filter(|p| p.0 == missing).count();
    assert_eq!(n(&h), 0);
    let ds = h.state_mut().designer.as_mut().unwrap();
    let mut fields = ds.layout.objects.iter_mut().filter(|o| o.kind == 1);
    for d in [3, 4] {
        let o = fields.next().unwrap();
        (o.display, o.value_list) = (d, None);
    }
    h.run_steps(2);
    assert_eq!(n(&h), 2);
}

/// Specify Field's database button opens Manage Database, for an account
/// that has it.
#[test]
fn specify_field_opens_manage_database() {
    let mut h = layout_mode();
    let at = designer(&h).canvas_origin;
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.open_specify_field(at);
    h.run_steps(3);
    let b = |h: &Harness<'_, App>| {
        let all = h.get_all_by_role(egui::accesskit::Role::Button);
        let name = tr("Manage Database");
        let mut b = all.filter(|n| n.accesskit_node().label().as_deref() == Some(name));
        b.next().unwrap().rect().center()
    };
    let at = b(&h);
    click_at(&mut h, at);
    h.run_steps(2);
    assert!(h.state().manage_db.is_some());
    h.state_mut().manage_db = None;
    h.run_steps(3);
    assert_eq!(b(&h), at, "the dialog is back");
}
