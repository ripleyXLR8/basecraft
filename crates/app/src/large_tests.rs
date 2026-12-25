//! Windows on tables of tens of thousands of records: a frame's work must
//! not depend on how many there are. Counted in field values read
//! ([`engine::work`]) and data hashes, not in seconds.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use engine::work::reads;
use fmp12::layouts::{Bounds, LayoutObject, Part, part};
use fmp12::schema::{DataType, SummaryOp};
use fmp12::schema_edit::{FieldSpec, RelationshipSpec};
use fmp12::valuelists::Source;

use super::*;
use crate::ui_tests::harness_for;

thread_local!(pub static HASHED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) });

/// The fields (all of table `Big` but `owner`, of `Small`).
#[derive(Clone, Copy)]
struct Ids {
    big: (u32, u32),
    small: (u32, u32),
    name: u32,
    amount: u32,
    total: u32,
    owner: u32,
    list: u32,
}

/// `n` records in `Big` (`Name` r0…, `Amount` 1), `m` in `Small`, all
/// owned by r0; a blank layout of `Big` with one 24 pt body in front.
fn big(n: usize, m: usize) -> (App, Ids) {
    let bytes = fmp12::schema_edit::new_file("Big").unwrap();
    let mut ed =
        fmp12::schema_edit::Editor::open(&fmp12::File::from_bytes(bytes).unwrap()).unwrap();
    let (t, to) = (
        ed.table_id("Big").unwrap(),
        ed.occurrence_id("Big").unwrap(),
    );
    let field = |n: &str, ty| FieldSpec::new(n, ty);
    let name = ed.add_field(t, &field("Name", DataType::Text)).unwrap();
    let amount = ed.add_field(t, &field("Amount", DataType::Number)).unwrap();
    let sum = FieldSpec::summary("Sum", SummaryOp::Total, amount);
    let total = ed.add_field(t, &sum).unwrap();
    let (st, sto, _) = ed.add_table("Small").unwrap();
    let owner = ed.add_field(st, &field("Owner", DataType::Text)).unwrap();
    ed.add_relationship(&RelationshipSpec::equal(to, name, sto, owner))
        .unwrap();
    let source = Source::Field {
        to,
        field: name,
        second: None,
        second_only: false,
        sort_by_second: false,
        related_from: None,
        resort: None,
    };
    let list = ed.add_value_list("Names", &source).unwrap();
    ed.new_layout(to, "Test").unwrap();
    let mut app = App::default();
    app.open("Big".into(), ed.finish().unwrap());
    let d = app.doc.as_mut().unwrap();
    for i in 0..n {
        let tb = d.db.tables.iter_mut().find(|x| x.id == t).unwrap();
        let r = tb.new_record();
        tb.records[r].values = [(name, format!("r{i}")), (amount, "1".into())].into();
    }
    for i in 0..m {
        let tb = d.db.tables.iter_mut().find(|x| x.id == st).unwrap();
        let r = tb.new_record();
        tb.records[r].values = [(owner, if i % 2 == 0 { "r0" } else { "R0" }.into())].into();
    }
    app.layout = d.layouts.iter().position(|l| l.name == "Test").unwrap();
    let l = &mut d.layouts[app.layout];
    l.objects.clear();
    l.parts = vec![Part {
        kind: part::BODY,
        height: 24.0,
        ..Default::default()
    }];
    app.mode = Some(Mode::Browse);
    app.found.insert(t, (0..n).collect());
    app.current.insert(t, 0);
    let ids = Ids {
        big: (t, to),
        small: (st, sto),
        name,
        amount,
        total,
        owner,
        list,
    };
    (app, ids)
}

/// Adds field `f` of occurrence `to` at `x`; returns its object.
fn place(app: &mut App, (to, f): (u32, u32), x: f64) -> &mut LayoutObject {
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    l.objects.push(LayoutObject {
        id: 100 + l.objects.len() as u64,
        kind: 1,
        field: Some((0x104000 | u64::from(to), f.into(), 1)),
        bounds: Bounds {
            top: 2.0,
            left: x,
            bottom: 22.0,
            right: x + 100.0,
        },
        ..Default::default()
    });
    l.objects.last_mut().unwrap()
}

/// The texts drawn, each with its place.
fn drawn(h: &Harness<'_, App>) -> Vec<(String, egui::Pos2)> {
    let shapes = h.output().shapes.iter();
    let texts = shapes.filter_map(|c| match &c.shape {
        egui::Shape::Text(t) => Some((t.galley.text().to_string(), t.pos)),
        _ => None,
    });
    texts.collect()
}

/// The `Name`s drawn.
fn names(h: &Harness<'_, App>) -> Vec<String> {
    let texts = drawn(h).into_iter().map(|t| t.0);
    texts
        .filter(|v| {
            v.strip_prefix('r')
                .is_some_and(|n| n.parse::<u32>().is_ok())
        })
        .collect()
}

/// The window on the layout, switched to `view` once it is entered.
fn shown_as(app: App, view: View) -> Harness<'static, App> {
    let mut h = harness_for(app);
    h.run_steps(1);
    h.state_mut().view = view;
    h
}

/// Values read by a frame where nothing happens.
fn idle(h: &mut Harness<'_, App>) -> u64 {
    h.run_steps(4);
    reads(|| h.run_steps(1)).0
}

/// List view and Table view draw the rows in sight only; the row being
/// typed in stays in use when scrolled away.
#[test]
fn list_and_table_views_draw_the_rows_in_sight() {
    for view in [View::List, View::Table] {
        let run = |n: usize| {
            let (mut app, i) = big(n, 0);
            place(&mut app, (i.big.1, i.name), 10.0);
            place(&mut app, (i.big.1, i.total), 130.0);
            let mut h = shown_as(app, view);
            let work = idle(&mut h);
            (work, names(&h), h, i)
        };
        let (few, seen, ..) = run(60);
        let (many, seen_many, mut h, i) = run(40_000);
        // In List view the margin's rows are drawn too: the first ones.
        assert!(seen.len() >= 30, "{view:?}: {seen:?}");
        assert_eq!(seen[..30], seen_many[..30], "{view:?}");
        assert!(seen_many.len() < 100, "{view:?}: {} rows", seen_many.len());
        assert!(many < 2 * few + 50, "{view:?}: {few} then {many}");
        // Typing goes on in a row scrolled out of view.
        let at = drawn(&h).into_iter().find(|t| t.0 == "r0").unwrap().1;
        let first = at + egui::vec2(3.0, 5.0);
        crate::journey_tests::press(&mut h, first);
        h.event(egui::Event::Text("x".into()));
        h.run_steps(2);
        h.event(egui::Event::PointerMoved(first));
        for _ in 0..20 {
            h.event(egui::Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: egui::vec2(0.0, -400.0),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Wheel,
                modifiers: Default::default(),
            });
            h.run_steps(1);
        }
        let far = names(&h);
        assert!(!far.contains(&"r3".to_string()), "{view:?}: {far:?}");
        h.event(egui::Event::Text("y".into()));
        h.run_steps(2);
        let v = h.state().doc.as_ref().unwrap().db.value(i.big.0, 0, i.name);
        let v = v.to_text();
        assert!(v.contains('x') && v.contains('y') && v.len() == 4, "{v}");
    }
}

/// FND-06 §2.3: a summary field shows its value over the found set and
/// takes no typing, in a form and in a table; it is not summed again on
/// each frame.
#[test]
fn a_summary_field_shows_the_found_sets_total() {
    for view in [View::Form, View::Table] {
        let (mut app, i) = big(5000, 0);
        place(&mut app, (i.big.1, i.total), 10.0);
        app.found.insert(i.big.0, (0..1234).collect());
        let mut h = shown_as(app, view);
        assert!(idle(&mut h) < 500, "{view:?}");
        assert!(drawn(&h).iter().any(|t| t.0 == "1234"), "{view:?}");
        // No editor below the toolbars.
        let editors = |h: &Harness<'_, App>| {
            let all = h.query_all_by_role(Role::TextInput);
            all.filter(|n| n.rect().top() > 125.0).count()
        };
        assert_eq!(editors(&h), 0, "{view:?}");
        let d = h.state().doc.as_ref().unwrap();
        let found: Vec<usize> = (0..1234).collect();
        let sums = &d.shown(i.big.0, &found, &[]).sums;
        let (work, v) = reads(|| sums.at(&d.db, (i.big.0, i.total), 0, &found, &[]));
        // Already worked out by drawing it.
        assert_eq!((work, v.to_text().as_str()), (0, "1234"), "{view:?}");
        // The data changes: so does the total.
        let d = h.state_mut().doc.as_mut().unwrap();
        d.db.set_values(i.big.0, 0, &[(i.amount, "11".into())]);
        h.run_steps(2);
        assert!(drawn(&h).iter().any(|t| t.0 == "1244"), "{view:?}");
        let d = h.state().doc.as_ref().unwrap();
        let sums = &d.shown(i.big.0, &found, &[]).sums;
        let (work, v) = reads(|| sums.at(&d.db, (i.big.0, i.total), 0, &found, &[]));
        assert_eq!((work, v.to_text().as_str()), (0, "1244"), "{view:?}");
    }
}

/// A drop-down list, a filtered portal and a related field: nothing is
/// read or hashed again while nothing changes, and a change shows.
#[test]
fn idle_frames_read_nothing_again() {
    let (mut app, i) = big(3000, 2000);
    let o = place(&mut app, (i.big.1, i.name), 10.0);
    (o.display, o.value_list) = (1, Some(i.list));
    place(&mut app, (i.small.1, i.owner), 130.0);
    let names = fmp12::calc::FileNames::load(&app.doc.as_ref().unwrap().file).unwrap();
    let filter = fmp12::calc::compile("Exact ( Small::Owner ; \"R0\" )", i.small.1, &names);
    let o = place(&mut app, (i.small.1, i.owner), 250.0);
    (o.kind, o.field) = (9, None);
    o.portal = Some((0x104000 | u64::from(i.small.1), 5, 1));
    o.portal_flags = fmp12::layouts::portal_flags::FILTER;
    o.portal_filter = Some(filter.unwrap().tokens);
    let portal = o.clone();
    let mut h = harness_for(app);
    assert!(idle(&mut h) < 100);
    let hashed = HASHED.with(|n| n.get());
    h.run_steps(5);
    assert_eq!(HASHED.with(|n| n.get()), hashed);
    let rows = |h: &Harness<'_, App>| {
        let d = h.state().doc.as_ref().unwrap();
        portal_rows(d, &portal, i.big.1, 0, i.small.1, &[]).len()
    };
    assert_eq!(rows(&h), 1000);

    // One write of each kind: seen at once.
    let d = h.state_mut().doc.as_mut().unwrap();
    d.db.set_values(i.small.0, 0, &[(i.owner, "R0".into())]);
    d.db.set_values(i.big.0, 7, &[(i.name, "new one".into())]);
    assert!(d.list_items(i.list).0.contains(&"new one".to_string()));
    assert_eq!(rows(&h), 1001);
    let d = h.state_mut().doc.as_mut().unwrap();
    d.db.delete_record(i.small.0, 0);
    assert_eq!(rows(&h), 1000);
    let d = h.state_mut().doc.as_mut().unwrap();
    let before = d.related_cache.fingerprint(&d.db);
    let db = &mut d.db;
    let r = db.new_record(i.small.0).unwrap();
    db.set_values(i.small.0, r, &[(i.owner, "R0".into())]);
    assert_ne!(d.related_cache.fingerprint(&d.db), before);
    assert_eq!(rows(&h), 1001);
}

/// A portal kept for drawing is filtered again when a script asks for its
/// rows with a `$$` variable it just set, before any new frame.
#[test]
fn a_kept_portal_follows_the_variables() {
    let (mut app, i) = big(10, 30); // Half of them "r0", half "R0".
    let names = fmp12::calc::FileNames::load(&app.doc.as_ref().unwrap().file).unwrap();
    let filter = fmp12::calc::compile("Exact ( Small::Owner ; $$who )", i.small.1, &names);
    let o = place(&mut app, (i.small.1, i.owner), 250.0);
    (o.kind, o.field) = (9, None);
    o.portal = Some((0x104000 | u64::from(i.small.1), 5, 1));
    o.portal_flags = fmp12::layouts::portal_flags::FILTER;
    o.portal_filter = Some(filter.unwrap().tokens);
    let portal = o.clone();
    let d = app.doc.as_mut().unwrap();
    let owner = d.db.value(i.small.0, 0, i.owner);
    let rows = |d: &Doc| portal_rows(d, &portal, i.big.1, 0, i.small.1, &[]).len();
    for (who, n) in [(owner, 15), (calc::Value::text("no one"), 0)] {
        d.db.windows.globals.insert(("$$who".into(), 1), who);
        assert_eq!((rows(d), rows(d)), (n, n));
    }
}

/// Preview lays its pages out once.
#[test]
fn preview_lays_the_pages_out_once() {
    let (mut app, i) = big(4000, 0);
    place(&mut app, (i.big.1, i.name), 10.0);
    // A sub-summary by name: as many groups as records.
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    l.parts.push(Part {
        id: 2,
        kind: part::TRAILING_SUB_SUMMARY,
        top: 24.0,
        height: 10.0,
        break_field: Some((i.big.1, i.name)),
        ..Default::default()
    });
    app.last_sort
        .insert(i.big.0, vec![(i.name, Order::Ascending)]);
    app.sorted.insert(i.big.0, true);
    app.mode = Some(Mode::Preview);
    let (first, mut h) = reads(|| shown_as(app, View::Form));
    assert!(first >= 4000);
    let work = idle(&mut h);
    assert!(work < 200, "{first} then {work}");
    let pages = h.state().pages;
    // Another found set: laid out again.
    h.state_mut().found.insert(i.big.0, (0..100).collect());
    h.run_steps(2);
    assert!(h.state().pages < pages);
}

/// Times to compare two versions of the program with:
/// `cargo test -p basecraft --release large_timings -- --ignored --nocapture`
#[test]
#[ignore = "timing; run with --release --ignored --nocapture"]
#[allow(clippy::print_stdout)]
fn large_timings() {
    use std::time::Instant;
    fn time<T>(what: &str, times: u32, run: impl FnOnce() -> T) -> T {
        let t = Instant::now();
        let out = run();
        let ms = t.elapsed().as_secs_f64() * 1000.0 / f64::from(times);
        println!("{what}: {ms:.1} ms");
        out
    }
    for (view, mode) in [
        (View::Form, Mode::Browse),
        (View::List, Mode::Browse),
        (View::Table, Mode::Browse),
        (View::List, Mode::Preview),
    ] {
        let (mut app, i) = big(40_000, 100);
        place(&mut app, (i.big.1, i.name), 10.0);
        place(&mut app, (i.small.1, i.owner), 130.0);
        // (A list of 40 000 values built for each row would take hours.)
        if view == View::Form {
            let o = place(&mut app, (i.big.1, i.name), 250.0);
            (o.display, o.value_list) = (1, Some(i.list));
        }
        app.mode = Some(mode);
        let mut h = shown_as(app, view);
        time(&format!("{view:?} {mode:?}, first frames"), 1, || {
            h.run_steps(3)
        });
        time(&format!("{view:?} {mode:?}, a frame"), 5, || h.run_steps(5));
    }
    let n = 10_000;
    let (mut app, i) = big(n, 0);
    let d = app.doc.as_mut().unwrap();
    for r in 0..n {
        let tb = d.db.tables.iter_mut().find(|x| x.id == i.small.0).unwrap();
        let x = tb.new_record();
        tb.records[x].values = [(i.owner, format!("r{r}"))].into();
    }
    let db = &mut d.db;
    let owner = engine::related_key(i.small.1, i.owner);
    let req = engine::Request {
        criteria: vec![(owner, "r77".into())],
        omit: false,
    };
    let found = time("find on a related field, 10 000 x 10 000", 1, || {
        engine::find(db, i.big.0, &[req]).unwrap()
    });
    assert_eq!(found.len(), 111);
    let mut all: Vec<usize> = (0..n).collect();
    time("sort on a related field, 10 000 x 10 000", 1, || {
        engine::sort_from(
            db,
            i.big.1,
            &mut all,
            &[(owner, engine::fmfind::sort::Order::Ascending)],
            false,
        )
    });
    let all: Vec<usize> = (0..n).collect();
    let opts = engine::export::Options {
        format: engine::export::Format::Csv,
        fields: vec!["Name".into(), "Sum".into()],
        ..Default::default()
    };
    time("export 10 000 records with a summary", 1, || {
        engine::export::export(db, i.big.1, &all, None, "", &opts).unwrap()
    });
    let rows = (0..n).map(|r| vec![format!("r{r}"), "2".into()]).collect();
    let opts = engine::import::Options {
        mapping: engine::import::Mapping::ByOrder(vec!["Name".into(), "Amount".into()]),
        mode: engine::import::Mode::Update {
            match_fields: vec!["Name".into()],
            add_remaining: true,
        },
        ..Default::default()
    };
    let rep = time("import 10 000 rows, updating 10 000 records", 1, || {
        engine::import::import(db, i.big.0, &all, rows, &opts).unwrap()
    });
    assert_eq!(rep.updated.len(), n);
    let ids: Vec<u32> = db
        .table(i.big.0)
        .unwrap()
        .records
        .iter()
        .map(|r| r.id)
        .collect();
    app.current.insert(i.big.0, 0);
    assert_eq!(app.table(), Some(i.big.0));
    time("delete 5000 of 10 000 records", 1, || {
        app.delete_records(&(0..5000).collect::<Vec<_>>())
    });
    let d = app.doc.as_ref().unwrap();
    assert_eq!(d.db.table(i.big.0).unwrap().records.len(), ids.len() - 5000);
}
