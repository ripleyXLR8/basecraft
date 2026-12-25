//! LAY-12 vectors N01–N06 through `egui_kittest`: the New Layout/Report
//! dialog, the Report assistant, the layout and script it writes (read
//! back from the saved bytes), and the sub-summary bands in List view
//! and Preview after the script ran.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use fmp12::layouts::part;

use super::*;
use crate::design::report::t;
use crate::ui_tests::{harness_for, shot};

/// Table `fnd` with `t` (text) and `n` (number), fields 6 and 7 as in
/// the spec's file; 3 layouts; records
/// in creation order not sorted by `t`. Returns the app, `t` and `n`.
fn fnd_app() -> (App, u32, u32) {
    use fmp12::schema::DataType;
    use fmp12::schema_edit::FieldSpec;
    let mut file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("fnd").unwrap()).unwrap();
    let mut db = engine::Database::load(&file).unwrap();
    let tb = db.tables[0].id;
    let t = db
        .add_field(&mut file, tb, &FieldSpec::new("t", DataType::Text))
        .unwrap();
    let n = db
        .add_field(&mut file, tb, &FieldSpec::new("n", DataType::Number))
        .unwrap();
    let to = db.occurrences[0].id;
    while db.layouts.iter().filter(|l| l.is_layout()).count() < 3 {
        let k = db.layouts.len();
        db.edit_schema(&mut file, |ed| ed.new_layout(to, &format!("L{k}")))
            .unwrap();
    }
    for (a, b) in [
        ("c", "5"),
        ("a", "2"),
        ("c", "15"),
        ("", "7"),
        ("b", "1"),
        ("a", "9"),
    ] {
        let r = db.new_record(tb).unwrap();
        db.set_values(tb, r, &[(t, a.into()), (n, b.into())]);
    }
    let mut app = App::default();
    app.open("fnd".into(), db.save(&file).unwrap());
    (app, t, n)
}

/// Layout mode, then Layouts › New Layout/Report….
fn dialog() -> (Harness<'static, App>, u32, u32) {
    let (app, t, n) = fnd_app();
    let mut h = harness_for(app);
    h.run_steps(3);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::L);
    h.run_steps(3);
    h.get_by_label(tr("Layouts")).click();
    h.run_steps(2);
    h.get_by_label_contains(tr("New Layout/Report…")).click();
    h.run_steps(4);
    (h, t, n)
}

fn click(h: &mut Harness<'_, App>, label: &str) {
    h.get_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label}"))
        .click();
    h.run_steps(2);
}

fn enabled(h: &Harness<'_, App>, label: &str) -> bool {
    !h.get_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("no {label}"))
        .accesskit_node()
        .is_disabled()
}

/// The list row `name` (the first of that name, the left list's).
fn row(h: &mut Harness<'_, App>, name: &str) {
    h.get_all_by_role(egui::accesskit::Role::ListItem)
        .find(|n| n.accesskit_node().label().as_deref() == Some(name))
        .unwrap_or_else(|| panic!("no row {name}"))
        .click();
    h.run_steps(2);
}

/// Replaces the text of the text box labelled `label` with `text`.
fn type_in(h: &mut Harness<'_, App>, label: &str, text: &str) {
    h.get_all_by_role(egui::accesskit::Role::TextInput)
        .find(|n| n.accesskit_node().label().as_deref() == Some(label))
        .unwrap_or_else(|| panic!("no box {label}"))
        .click();
    h.run_steps(2);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text(text.into()));
    h.run_steps(2);
}

fn name_box(h: &Harness<'_, App>) -> String {
    h.get_all_by_role(egui::accesskit::Role::TextInput)
        .find(|n| n.accesskit_node().label().as_deref() == Some(tr("Layout Name")))
        .and_then(|n| n.accesskit_node().value())
        .unwrap_or_default()
}

const TYPES: [&str; 8] = [
    "Form",
    "List",
    "Table",
    "Report",
    "Labels",
    "Vertical Labels",
    "Envelopes",
    "Report",
];

/// N01–N03: the name « Modèle n°4 » (3 layouts), no device and no type
/// at first; the printer's four types with Continue greyed until one is
/// picked; the computer's four with Finish enabled.
#[test]
fn n01_n03_dialog() {
    let (mut h, ..) = dialog();
    let fr = crate::i18n::french();
    assert_eq!(name_box(&h), if fr { "Modèle n°4" } else { "Layout #4" });
    for s in TYPES {
        assert!(
            h.query_by_label(t(s)).is_none(),
            "{s} shown before a device"
        );
    }
    shot(&mut h, "lay12_n01");
    // N02.
    click(&mut h, tr("Printer"));
    for s in &TYPES[4..] {
        assert!(h.query_by_label(t(s)).is_some(), "{s}");
    }
    assert!(h.query_by_label(t("Form")).is_none());
    assert!(!enabled(&h, t("Continue")));
    click(&mut h, t("Labels"));
    assert!(enabled(&h, t("Continue")));
    shot(&mut h, "lay12_n02");
    // N03.
    click(&mut h, tr("Computer"));
    for s in &TYPES[..4] {
        assert!(h.query_by_label(t(s)).is_some(), "{s}");
    }
    assert!(h.query_by_label(t("Continue")).is_none());
    assert!(enabled(&h, tr("Finish")));
    shot(&mut h, "lay12_n03");
}

/// N04: Computer › Report › Finish, then Next on each of the eight
/// screens: the last Next creates « Modèle n°4 », empty, in Layout mode.
#[test]
fn n04_next_through_eight_screens() {
    let (mut h, ..) = dialog();
    let before = h.state().doc.as_ref().unwrap().layouts.len();
    click(&mut h, tr("Computer"));
    click(&mut h, t("Report"));
    click(&mut h, tr("Finish"));
    let titles = [
        "Include subtotals and grand totals",
        "Specify Fields",
        "Organize Records by Category",
        "Sort Records",
        "Subtotals",
        "Grand Totals",
        "Header and Footer Information",
        "Create a Script for this Report",
    ];
    for (i, s) in titles.iter().enumerate() {
        assert!(h.query_by_label(t(s)).is_some(), "screen {}: {s}", i + 1);
        assert_eq!(enabled(&h, t("< Back")), i > 0);
        shot(&mut h, &format!("lay12_n04_{}", i + 1));
        click(&mut h, t("Next >"));
    }
    h.run_steps(3);
    let d = h.state().doc.as_ref().unwrap();
    assert_eq!(d.layouts.len(), before + 1);
    let fr = crate::i18n::french();
    let l = &h.state().designer.as_ref().unwrap().layout;
    assert_eq!(l.name, if fr { "Modèle n°4" } else { "Layout #4" });
    assert!(l.objects.is_empty());
    let kinds: Vec<u64> = l.parts.iter().map(|p| p.kind).collect();
    assert_eq!(kinds, [part::HEADER, part::BODY]);
    assert_eq!(h.state().mode(), Mode::Layout);
}

/// N05 and N06: the run of §2.3 (R1 on t and n, category t, then n
/// descending, the date top left, script RS1): the layout's parts and
/// objects and the script's steps read back from the saved bytes; RS1
/// from the Scripts menu sorts, and List view and Preview show a band
/// before each group of t.
#[test]
fn n05_n06_report_and_script() {
    let (mut h, t_id, n_id) = dialog();
    type_in(&mut h, tr("Layout Name"), "R1");
    click(&mut h, tr("Computer"));
    click(&mut h, t("Report"));
    click(&mut h, tr("Finish"));
    click(&mut h, t("Next >"));
    // Screen 2: t and n.
    row(&mut h, "t");
    click(&mut h, t("Move"));
    row(&mut h, "n");
    click(&mut h, t("Move"));
    shot(&mut h, "lay12_n05_fields");
    click(&mut h, t("Next >"));
    // Screen 3: category t.
    row(&mut h, "t");
    click(&mut h, t("Move"));
    click(&mut h, t("Next >"));
    // Screen 4: t locked, then n descending.
    click(&mut h, t("Descending order"));
    row(&mut h, "n");
    click(&mut h, t("Move"));
    shot(&mut h, "lay12_n05_sort");
    for _ in 0..3 {
        click(&mut h, t("Next >"));
    }
    // Screen 7: the date top left.
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some(t("None")))
        .unwrap()
        .click();
    h.run_steps(2);
    click(&mut h, t("Current Date"));
    click(&mut h, t("Next >"));
    // Screen 8: the script RS1, its name first the layout's.
    click(&mut h, t("Create a script"));
    type_in(&mut h, t("Script name"), "RS1");
    shot(&mut h, "lay12_n05_script");
    click(&mut h, t("Next >"));
    h.run_steps(3);
    // Finishing did not run the script: still Layout mode, on R1.
    assert_eq!(h.state().mode(), Mode::Layout);
    assert_eq!(h.state().designer.as_ref().unwrap().layout.name, "R1");
    shot(&mut h, "lay12_n05_layout");

    // The layout and script as File › Save writes them.
    let d = h.state().doc.as_ref().unwrap();
    let to = (d.layouts[0].table_occurrence & 0xFFF) as u32;
    let bytes = crate::saved_bytes(d, None).unwrap();
    let file = fmp12::File::from_bytes(bytes.clone()).unwrap();
    let back = fmp12::layouts::layouts(&file).unwrap();
    let l = back.iter().find(|l| l.name == "R1").unwrap();
    let parts: Vec<(u64, f64, f64)> = l.parts.iter().map(|p| (p.kind, p.top, p.height)).collect();
    assert_eq!(
        parts,
        [
            (part::HEADER, 0.0, 110.0),
            (part::LEADING_SUB_SUMMARY, 110.0, 48.0),
            (part::BODY, 158.0, 44.0)
        ]
    );
    assert_eq!(l.parts[1].break_field, Some((to, t_id)));
    assert_eq!(l.default_view(), 1);
    assert_eq!(l.objects.len(), 6);
    let at = |top: f64, left: f64| {
        l.objects
            .iter()
            .find(|o| o.bounds.top == top && o.bounds.left == left)
            .unwrap_or_else(|| panic!("nothing at ({top}, {left})"))
    };
    let class = |o: &fmp12::layouts::LayoutObject| {
        fmp12::theme::ObjectStyle::parse(&o.style_raw).object_type
    };
    let date = at(20.0, 20.0);
    assert_eq!(date.text.as_deref(), Some("{{1002}}"));
    assert_eq!((date.bounds.bottom, date.bounds.right), (42.0, 170.0));
    assert_eq!(at(42.0, 141.0).text.as_deref(), Some("t"));
    assert_eq!(at(42.0, 262.0).text.as_deref(), Some("n"));
    let sub = at(121.0, 20.0);
    assert_eq!(sub.field.map(|f| f.1 as u32), Some(t_id));
    assert_eq!((sub.bounds.bottom, sub.bounds.right), (153.0, 140.0));
    assert_eq!(class(sub), 70);
    for (left, f) in [(141.0, t_id), (262.0, n_id)] {
        let o = at(169.0, left);
        assert_eq!(o.field.map(|f| f.1 as u32), Some(f));
        assert_eq!(class(o), 61);
    }
    let fields: Vec<u64> = l
        .objects
        .iter()
        .filter(|o| o.field.is_some())
        .map(|o| o.id)
        .collect();
    let mut tab = l.tab_order.clone();
    tab.sort_unstable();
    let mut want = fields.clone();
    want.sort_unstable();
    assert_eq!(tab, want);
    let scripts = fmstore::scripts::read_scripts(&bytes).unwrap();
    let rs1 = scripts.values().find(|s| s.name == "RS1").unwrap();
    let codes: Vec<u16> = rs1.steps.iter().map(|s| s.code).collect();
    assert_eq!(codes, [55, 6, 39]);
    let go = &rs1.steps[1];
    assert_eq!(go.reference, Some(fmstore::scripts::ObjRef::Object(l.id)));
    assert_eq!(go.flags, 0x0008);
    let sort = &rs1.steps[2];
    assert_eq!((sort.param, sort.param2, sort.flags), (0, 0x0200, 0x8080));
    // `05/03` key `0A`: the count, then the entries (FND-04 §2.9).
    let mut b = 2u32.to_be_bytes().to_vec();
    for e in sort.sort.as_ref().unwrap() {
        e.encode(&mut b).unwrap();
    }
    let hex: String = b.iter().map(|x| format!("{x:02X}")).collect();
    assert_eq!((t_id, n_id), (6, 7), "the spec's field ids");
    assert_eq!(
        hex,
        "00000002\
         0403D00001020106000102010002010000010000\
         00000000\
         0403D00001020107000102010002010000010001\
         00000000"
    );

    // N06: RS1 from the Scripts menu.
    h.get_by_label(tr("Scripts")).click();
    h.run_steps(2);
    h.get_by_label("RS1").click();
    h.run_steps(6);
    assert_eq!(h.state().mode(), Mode::Browse);
    let app = h.state();
    assert_eq!(app.view, View::List);
    let sort: Vec<u32> = app.current_sort().iter().map(|k| k.0).collect();
    assert_eq!(sort, [t_id, n_id]);
    let d = app.doc.as_ref().unwrap();
    let l = &d.layouts[app.layout];
    assert_eq!(l.name, "R1");
    let tb = app.table().unwrap();
    let found = app.found.get(&tb).unwrap().clone();
    let value = |r: usize, f: u32| d.db.value(tb, r, f).to_text();
    // The groups of t, in order: "", a, b, c.
    let ts: Vec<String> = found.iter().map(|r| value(*r, t_id)).collect();
    assert_eq!(ts, ["", "a", "a", "b", "c", "c"]);
    let ns: Vec<String> = found.iter().map(|r| value(*r, n_id)).collect();
    assert_eq!(ns, ["7", "9", "2", "1", "15", "5"]);
    // List view: a band (part 1) before each group's first record.
    let (_, flowed, flow) = list_flow(&d.db, l, &found, &sort);
    assert_eq!(flowed, [1]);
    let parts: Vec<(usize, usize)> = flow.iter().map(|e| (e.0, e.1)).collect();
    assert_eq!(
        parts,
        [
            (1, 0),
            (2, 0),
            (1, 1),
            (2, 1),
            (2, 2),
            (1, 3),
            (2, 3),
            (1, 4),
            (2, 4),
            (2, 5)
        ]
    );
    // Its tops follow one another.
    let tops: Vec<f64> = flow.iter().map(|e| e.2).collect();
    assert_eq!(tops[..3], [110.0, 158.0, 202.0]);
    // Before the sort (unsorted): no band.
    let (_, _, flow) = list_flow(&d.db, l, &found, &[]);
    assert!(flow.iter().all(|e| e.0 == 2));
    // Preview: the same bands, page by page (PRN-01's pagination).
    let paper = crate::preview::paper(d.page_setup, l);
    let pages = print::paginate(&d.db, l, &found, app.current_sort(), &paper);
    let bands: Vec<(usize, Option<usize>)> = pages
        .iter()
        .flat_map(|p| p.bands.iter())
        .filter(|b| b.part != 0)
        .map(|b| (b.part, b.record))
        .collect();
    let want: Vec<(usize, Option<usize>)> =
        parts.iter().map(|(p, i)| (*p, Some(found[*i]))).collect();
    assert_eq!(bands, want);
    h.run_steps(3);
    shot(&mut h, "lay12_n06_list");
    h.state_mut().mode = Some(Mode::Preview);
    h.run_steps(3);
    shot(&mut h, "lay12_n06_preview");
}
