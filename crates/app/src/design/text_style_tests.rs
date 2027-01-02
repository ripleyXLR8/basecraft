//! LAY-04 v1.7 §2.12 (T43–T46): Format › Style, Size › Other… and Line
//! Spacing › Other… on a text object and on part of its text: what is
//! stored, copied, pasted, read back and drawn.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use super::sweep_tests::{layout_app, look_of, menu_node, reopened};
use super::*;
use crate::App;
use egui_kittest::kittest::{NodeT, Queryable};
use fmstore::styled::{attr, face, mask};

/// `Alpha Beta Gamma`, 200 pt wide, in Arial, selected.
fn text(app: &mut App) -> u64 {
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_mut().unwrap());
    let font = ds.ensure_font(doc, "Arial", None).unwrap();
    let font = theme::Value::Enum(i64::from(font));
    let style = new_style(70);
    let id = ds.add(LayoutObject {
        kind: kind::TEXT,
        bounds: Bounds {
            top: 100.0,
            left: 200.0,
            bottom: 123.0,
            right: 400.0,
        },
        style_raw: theme::with_local_prop(&style, SELF, NORMAL, prop::FONT_FAMILY, Some(&font)),
        text: Some("Alpha Beta Gamma".into()),
        text_flags: Some(0),
        ..Default::default()
    });
    ds.select([id]);
    id
}

/// FileMaker's default theme in what matters here (PRN-02 §2.1a: Arial
/// 16 pt, insets 9 / 7 / 9 / 6), silent on the vertical alignment.
fn big_theme(app: &mut App) {
    let n = app.designer.as_ref().unwrap().layout.theme;
    let d = app.doc.as_mut().unwrap();
    let th = d.db.themes.iter_mut().find(|t| t.number == n).unwrap();
    let rules = th.styles.get_mut(&(61, String::new())).unwrap();
    let pt = |value| {
        theme::Value::Length(Length {
            value,
            unit: Unit::Pt,
        })
    };
    let own = rules.entry((SELF, NORMAL)).or_default();
    own.insert(prop::FONT_SIZE, pt(16.0));
    own.remove(&prop::VERTICAL_ALIGN);
    let inner = rules.entry((theme::INNER_BORDER, NORMAL)).or_default();
    for (i, v) in [6.0, 8.0, 5.0, 8.0].into_iter().enumerate() {
        inner.insert(prop::PADDING + i as u32, pt(v));
    }
}

/// Fields dropped from the Fields tab are tall enough for one line of the
/// theme's text (LAY-13 §2.1: 32 points in FileMaker's default theme), at
/// the top of a taller field (PRN-02 F31, F35) unless its style says so.
#[test]
fn new_fields_hold_a_line_at_the_top() {
    let mut app = layout_app();
    big_theme(&mut app);
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_mut().unwrap());
    let to = (ds.layout.table_occurrence & 0xFFF) as u32;
    let fields: Vec<u32> = doc.db.table_of(to).unwrap().fields[..2]
        .iter()
        .map(|f| f.id)
        .collect();
    ds.drop_fields(doc, Pos2::new(300.0, 200.0), &FieldDrag { to, fields });
    let mut made: Vec<LayoutObject> = (ds.sel.iter())
        .map(|i| ds.object(*i).unwrap().clone())
        .filter(|o| o.kind == kind::FIELD)
        .collect();
    made.sort_by(|a, b| a.bounds.top.total_cmp(&b.bounds.top));
    let h = |o: &LayoutObject| o.bounds.bottom - o.bounds.top;
    // Within a point: another font where Arial is missing.
    assert!((h(&made[0]) - 32.0).abs() <= 1.0, "{}", h(&made[0]));
    assert!(made[1].bounds.top >= made[0].bounds.bottom);

    let id = made[0].id;
    // The first line's middle, from the field's top, in a box `h` high.
    let line = |lk: &look::Look, h: f32| {
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, h));
        crate::display::edit_rect(&made[0], lk, r, "PHX").center().y
    };
    let lk = look_of(&app, id);
    let one = line(&lk, 32.0);
    assert!((line(&lk, 60.0) - one).abs() <= 1.0, "at the top");
    let center = look::Look { valign: 1, ..lk };
    assert!((line(&center, 32.0) - one).abs() <= 1.0, "ordinary height");
    // A centre given by the style is kept (F33), a button's default too.
    let ds = app.designer.as_mut().unwrap();
    let style = &ds.object(id).unwrap().style_raw;
    let center = theme::Value::Enum(1);
    let own = theme::with_local_prop(style, SELF, NORMAL, prop::VERTICAL_ALIGN, Some(&center));
    ds.object_mut(id).unwrap().style_raw = own;
    assert_eq!(look_of(&app, id).valign, 1);
    assert_eq!(look::resolve(None, &ObjectStyle::default()).valign, 1);
}

fn object(app: &App, id: u64) -> &LayoutObject {
    app.designer.as_ref().unwrap().object(id).unwrap()
}

/// The clipboard XML of the selection.
fn copied(app: &App) -> String {
    let (ds, d) = (app.designer.as_ref().unwrap(), app.doc.as_ref().unwrap());
    crate::fmclip::copy_layout(ds, d, None).unwrap();
    crate::fmclip::snippet(None).unwrap()
}

/// `(mask, Face)` of each `CharacterStyle` of `xml`, the object's first.
fn faces(xml: &str) -> Vec<(u16, u16)> {
    let cut = |s: &str, a: &str, b: &str| -> u16 {
        let s = &s[s.find(a).unwrap() + a.len()..];
        s[..s.find(b).unwrap()].parse().unwrap()
    };
    let styles = xml.split("<CharacterStyle ").skip(1);
    styles
        .map(|s| (cut(s, "mask=\"", "\""), cut(s, "<Face>", "<")))
        .collect()
}

/// The pieces of text object `o` as the canvas and Browse mode draw them:
/// text, size, raised, highlighted.
fn drawn(app: &App, id: u64) -> Vec<(String, f32, bool, bool)> {
    let (lk, o) = (look_of(app, id), object(app, id).clone());
    let ctx = egui::Context::default();
    let mut out = ctx.run_ui(Default::default(), |ui| {
        let r = Rect::from_min_size(Pos2::ZERO, egui::vec2(300.0, 40.0));
        lk.paint_styled(ui.painter(), r, &o, str::to_string);
    });
    out.textures_delta.clear();
    let mut texts = out.shapes.iter().filter_map(|s| match &s.shape {
        egui::Shape::Text(t) => Some(&t.galley),
        _ => None,
    });
    // The first one: the last is the synthesized bold's.
    let galley = texts.next().unwrap();
    let job = &galley.job;
    let marks = crate::display::marks_of(&galley.rows[0]);
    let piece = |s: &egui::text::LayoutSection| {
        let before = job.text[..s.byte_range.start.0].chars().count();
        let first = galley.rows[0].glyphs[before].logical_rect().center();
        (
            job.text[s.byte_range.start.0..s.byte_range.end.0].to_string(),
            s.format.font_id.size,
            s.format.valign == egui::Align::Min,
            (marks.iter()).any(|(r, c)| *c == Color32::YELLOW && r.contains(first)),
        )
    };
    job.sections.iter().map(piece).collect()
}

/// A text made bold, then plain again, is in its font's regular face again,
/// and the menu names the font's family all along.
#[test]
fn a_text_made_plain_again_loses_the_bold_face() {
    crate::prefs::get();
    crate::i18n::set_french(Some(true));
    let ctx = egui::Context::default();
    let mut app = layout_app();
    let id = text(&mut app);
    for (bold, face) in [(true, "Arial-BoldMT"), (false, "ArialMT")] {
        app.run_item(&ctx, &["Format", "Style", "Gras"]);
        let lk = look_of(&app, id);
        assert_eq!(lk.bold, bold);
        let (ds, d) = (app.designer.as_ref().unwrap(), app.doc.as_ref().unwrap());
        assert_eq!(ds.text_style(d).unwrap().0.family, "Arial");
        if installed("Arial").is_some() {
            let f = print::fonts::find(lk.family.as_deref().unwrap(), bold, false).unwrap();
            assert_eq!(print::fonts::postscript_name(&f).as_deref(), Some(face));
        }
    }
}

/// T43 and the table: each style on the whole object: `Face` and
/// `LocalCSS` of the copy, pasted back alike; the object fitted to its
/// text; read again from the file; drawn; then *Texte brut* leaves nothing.
#[test]
fn styles_on_a_whole_text_object() {
    let _one = crate::fmclip::tests::ONE.lock();
    crate::prefs::get();
    crate::i18n::set_french(Some(true));
    let ctx = egui::Context::default();
    let mut app = layout_app();
    let id = text(&mut app);
    let plain = object(&app, id).style_raw.clone();
    let cases = [
        ("Petites Majuscules", 2, "font-variant: small-caps;"),
        ("Exposant", 4, "-fm-glyph-variant: superscript;"),
        ("Indice", 8, "-fm-glyph-variant: subscript;"),
        ("MAJUSCULES", 16, "text-transform: uppercase;"),
        ("minuscules", 32, "text-transform: lowercase;"),
        ("Nom propre", 48, "text-transform: capitalize;"),
        ("Gras", 256, "font-weight: bold;"),
        ("Italique", 512, "font-style: italic;"),
        ("Souligné", 1024, "-fm-underline: underline;"),
        (
            "Mettre en surbrillance",
            4096,
            "-fm-highlight-color: rgba(100%,100%,0%,1);",
        ),
    ];
    for (item, bits, css) in cases {
        app.run_item(&ctx, &["Format", "Style", item]);
        assert!(menu_node(&mut app, &["Format", "Style", item]).1, "{item}");
        let o = object(&app, id).clone();
        assert_eq!(o.bounds.left, 200.0, "{item}");
        assert!(o.text_runs.is_empty(), "{item}: the object's style only");
        let w = o.bounds.right - o.bounds.left;
        assert!(w > 50.0 && w < 150.0, "{item} fitted: {w}");
        let xml = copied(&app);
        let all = faces(&xml);
        assert!(all.iter().all(|f| f.1 == bits), "{item}: {all:?}");
        assert_eq!(all.len(), 2, "{item}: one run");
        let rule = "self:normal .self\n{\n";
        assert_eq!(xml.matches(rule).count(), 1, "{item}: {xml}");
        assert!(xml.contains(css), "{item}: {xml}");
        // The font and the style.
        assert_eq!(xml.matches(": ").count(), 2, "{item}: {xml}");
        if bits == 256 && installed("Arial").is_some() {
            let font = "font-family: -fm-font-family(Arial,Arial-BoldMT);";
            assert!(xml.contains(font), "{xml}");
        }
        // Pasted: the same style, or the same runs.
        let (ds, d) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
        let had: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
        assert_eq!(crate::fmclip::paste_layout(ds, d, &xml), 1);
        let new = ds.layout.objects.iter().find(|o| !had.contains(&o.id));
        let new = new.unwrap().clone();
        let (a, b) = (look_of(&app, id), look_of(&app, new.id));
        assert_eq!(own_faces(&a), own_faces(&b), "{item} pasted");
        let f = |o: &LayoutObject| -> Vec<u16> {
            let r = o.char_runs();
            r.iter().map(|r| r.1.faces(0)).collect()
        };
        assert_eq!(f(&o), f(&new), "{item} pasted");
        app.designer.as_mut().unwrap().undo();
        // From the file.
        let back = reopened(&mut app);
        let r = object(&back, id);
        assert_eq!((&r.style_raw, f(r)), (&o.style_raw, f(&o)), "{item}");
        let own = own_faces(&look_of(&back, id));
        let shown = r.char_runs().first().map_or(own, |r| r.1.faces(own));
        assert_eq!(shown, bits, "{item} read back");
        let [(t, size, up, yellow)] = &drawn(&back, id)[..] else {
            panic!("{item}: one piece");
        };
        let want = match bits {
            2 | 16 => "ALPHA BETA GAMMA",
            32 => "alpha beta gamma",
            _ => "Alpha Beta Gamma",
        };
        assert_eq!(t, want, "{item}");
        assert_eq!(*size < 12.0, bits & 12 != 0, "{item}: {size}");
        assert_eq!((*up, *yellow), (bits == 4, bits == 4096), "{item}");
        app.designer.as_mut().unwrap().select([id]);
        app.run_item(&ctx, &["Format", "Style", "Texte brut"]);
        let o = object(&app, id);
        assert!(o.text_runs.is_empty(), "{item}");
        let local = |raw: &[u8]| ObjectStyle::parse(raw).local;
        assert_eq!(
            local(&o.style_raw).get(&(SELF, NORMAL)).map(|p| p.len()),
            local(&plain).get(&(SELF, NORMAL)).map(|p| p.len()),
            "{item}: nothing left"
        );
        let xml = copied(&app);
        assert!(faces(&xml).iter().all(|f| *f == (0, 0)), "{item}: {xml}");
        assert_eq!(xml.matches(": ").count(), 1, "{item}: {xml}");
    }
    // A member of a group takes the place of another.
    for (item, bits) in [("MAJUSCULES", 16), ("minuscules", 32), ("MAJUSCULES", 16)] {
        app.run_item(&ctx, &["Format", "Style", item]);
        assert!(faces(&copied(&app)).iter().all(|f| f.1 == bits), "{item}");
    }
    app.run_item(&ctx, &["Format", "Style", "MAJUSCULES"]);
    assert_eq!(faces(&copied(&app)), [(0, 0); 2]);
    crate::i18n::set_french(None);
}

/// T44: the first word *Gras*, the second *Exposant*: three runs, the
/// object's own style untouched; copied, pasted and read back.
#[test]
fn styles_on_part_of_a_text() {
    let _one = crate::fmclip::tests::ONE.lock();
    crate::prefs::get();
    crate::i18n::set_french(Some(true));
    let ctx = egui::Context::default();
    let mut app = layout_app();
    let id = text(&mut app);
    let style = object(&app, id).style_raw.clone();
    for (sel, item) in [((0, 5), "Gras"), ((5, 5), "Exposant")] {
        app.designer.as_mut().unwrap().caret = Some((id, sel.0, sel.1));
        app.run_item(&ctx, &["Format", "Style", item]);
        assert!(menu_node(&mut app, &["Format", "Style", item]).1, "{item}");
    }
    let o = object(&app, id).clone();
    assert_eq!(o.style_raw, style);
    assert!(o.bounds.right < 400.0, "fitted");
    let runs = |o: &LayoutObject| -> Vec<(u32, u16, u16)> {
        let st = styled_text(o).unwrap().chars;
        st.iter().map(|(p, c)| (*p, c.mask(), c.face())).collect()
    };
    // The bold face of the font, where it is installed.
    let font = installed("Arial").is_some();
    let bold = mask::BOLD | if font { mask::FONT } else { 0 };
    let want = [(0, bold, face::BOLD), (5, 8192, face::SUPER), (10, 0, 0)];
    assert_eq!(runs(&o), want);
    let xml = copied(&app);
    assert_eq!(faces(&xml), [(0, 0), (bold, 256), (8192, 4), (0, 0)]);
    assert_eq!(xml.matches(": ").count(), 1, "the font only: {xml}");
    for t in ["Alpha", " Beta", " Gamma"] {
        assert!(
            xml.contains(&format!("<Data><![CDATA[{t}]]></Data>")),
            "{t}"
        );
    }
    let (ds, d) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    let had: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
    // As FileMaker's own copy may have it: the text in its runs only.
    let a = xml.find("<Text>").unwrap();
    let b = xml.find("</Text>").unwrap() + "</Text>".len();
    let xml = format!("{}{}", &xml[..a], &xml[b..]);
    assert_eq!(crate::fmclip::paste_layout(ds, d, &xml), 1);
    let new = ds.layout.objects.iter().find(|o| !had.contains(&o.id));
    let new = new.unwrap();
    assert_eq!(new.text, o.text);
    assert_eq!(runs(new), want, "pasted");
    ds.undo();
    let back = reopened(&mut app);
    assert_eq!(object(&back, id).text_runs, o.text_runs);
    let d = drawn(&back, id);
    let pieces: Vec<_> = d.iter().map(|p| (p.0.as_str(), p.2)).collect();
    assert_eq!(
        pieces,
        [("Alpha", false), (" Beta", true), (" Gamma", false)]
    );
    // The same command again on the word: off, and the run goes.
    app.designer.as_mut().unwrap().select([id]);
    app.designer.as_mut().unwrap().caret = Some((id, 0, 5));
    app.run_item(&ctx, &["Format", "Style", "Gras"]);
    assert_eq!(
        runs(object(&app, id)),
        [(0, 0, 0), (5, 8192, face::SUPER), (10, 0, 0)]
    );
    // A bold object: its word made plain, the others bold.
    app.designer.as_mut().unwrap().select([id]);
    app.designer.as_mut().unwrap().caret = None;
    app.run_item(&ctx, &["Format", "Style", "Gras"]);
    app.designer.as_mut().unwrap().caret = Some((id, 0, 5));
    app.run_item(&ctx, &["Format", "Style", "Gras"]);
    let own = own_faces(&look_of(&app, id));
    assert_eq!(own, face::BOLD);
    let shown: Vec<u16> = (object(&app, id).char_runs().iter())
        .map(|r| r.1.faces(own))
        .collect();
    assert_eq!(shown, [0, face::BOLD | face::SUPER, face::BOLD]);
    app.designer.as_mut().unwrap().caret = Some((id, 5, 5));
    app.run_item(&ctx, &["Format", "Style", "Texte brut"]);
    let shown: Vec<(usize, u16)> = (object(&app, id).char_runs().iter())
        .map(|r| (r.0, r.1.faces(own)))
        .collect();
    // One run now: Alpha and Beta are alike.
    let want = [(0, 0), (10, face::BOLD)];
    assert_eq!(shown, want, "plain over the bold object");
    crate::i18n::set_french(None);
}

fn type_over(h: &mut egui_kittest::Harness<'_, App>, s: &str) {
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    h.event(egui::Event::Text(s.into()));
    h.run_steps(2);
    h.get_by_label("OK").click();
    h.run_steps(3);
}

/// T45: *Taille › Autre…*: 0 and 600 are told, the dialog stays; 17,5,
/// 17.5 and abc do nothing; 20 is set.
#[test]
fn other_size_dialog() {
    let _one = crate::fmclip::tests::ONE.lock();
    crate::prefs::get();
    crate::i18n::set_french(Some(true));
    let mut app = layout_app();
    let id = text(&mut app);
    let size = look_of(&app, id).font_size;
    let mut h = crate::ui_tests::harness_for(app);
    h.run_steps(3);
    let ctx = h.ctx.clone();
    h.state_mut()
        .run_item(&ctx, &["Format", "Taille", "Autre…"]);
    h.run_steps(3);
    h.get_by_label("Autre");
    h.get_by_label("pt");
    let shown = |h: &egui_kittest::Harness<'_, App>| {
        h.state().app15.number.as_ref().map(|n| n.text.clone())
    };
    assert_eq!(shown(&h), Some(size.to_string()));
    let msg = "La valeur doit être comprise entre 1 et 500 inclus.";
    for bad in ["0", "600", "-3"] {
        type_over(&mut h, bad);
        assert!(h.state().app15.number.as_ref().unwrap().alert, "{bad}");
        h.get_by_label(msg);
        let ok = h.get_all_by_label("OK").last().unwrap();
        ok.click();
        h.run_steps(4);
        assert!(h.query_by_label(msg).is_none(), "{bad}: closed");
        assert_eq!(shown(&h).as_deref(), Some(bad));
    }
    for bad in ["17,5", "17.5", "abc"] {
        type_over(&mut h, bad);
        assert!(!h.state().app15.number.as_ref().unwrap().alert, "{bad}");
        assert_eq!(shown(&h).as_deref(), Some(bad));
    }
    assert_eq!(look_of(h.state(), id).font_size, size);
    type_over(&mut h, "20");
    assert_eq!(shown(&h), None);
    let xml = copied(h.state());
    assert!(xml.contains("\tfont-size: 20pt;\n"), "{xml}");
    assert!(xml.contains("<Font-size>20</Font-size>"), "{xml}");
    let back = reopened(h.state_mut());
    assert_eq!(look_of(&back, id).font_size, 20.0);
    crate::i18n::set_french(None);
}

/// T46: *Interligne › Autre…*: 1,5 lines; in points 24,00 for a line of 16
/// although the text is at 20; 30 points; *Tester* keeps the dialog.
#[test]
fn paragraph_dialog() {
    let _one = crate::fmclip::tests::ONE.lock();
    crate::prefs::get();
    crate::i18n::set_french(Some(true));
    let mut app = layout_app();
    let id = text(&mut app);
    let line = look_of(&app, id).font_size;
    let ctx = egui::Context::default();
    app.format_any(&ctx, &crate::textstyle::Fmt::Size(20));
    let mut h = crate::ui_tests::harness_for(app);
    h.run_steps(3);
    let ctx = h.ctx.clone();
    let open = ["Format", "Interligne", "Autre…"];
    h.state_mut().run_item(&ctx, &open);
    h.run_steps(3);
    h.get_by_label("Paragraphe");
    for l in ["Centré", "Justifié", "Retrait", "Tabulations…", "Tester"] {
        h.get_by_label(l);
    }
    let d = h.state().app15.paragraph.as_ref().unwrap();
    assert_eq!((d.height.as_str(), d.unit), ("1,00", 0));
    type_over(&mut h, "1,5");
    assert!(h.state().app15.paragraph.is_none());
    let xml = copied(h.state());
    assert!(xml.contains("\tline-height: 1.5line;\n"), "{xml}");
    assert!(!xml.contains("text-align"), "{xml}");
    assert_eq!(look_of(h.state(), id).spacing, 1.5);
    h.state_mut().run_item(&ctx, &open);
    h.run_steps(3);
    h.get_all_by_role(egui::accesskit::Role::ComboBox)
        .find(|n| n.accesskit_node().value().as_deref() == Some("lignes"))
        .unwrap()
        .click();
    h.run_steps(3);
    h.get_by_label("points").click();
    h.run_steps(3);
    let d = h.state().app15.paragraph.as_ref().unwrap();
    let want = format!("{:.2}", line * 1.5).replace('.', ",");
    assert_eq!((d.height.as_str(), d.unit), (want.as_str(), 1));
    h.state_mut().app15.paragraph.as_mut().unwrap().height = "30".into();
    h.get_by_label("Tester").click();
    h.run_steps(3);
    assert!(h.state().app15.paragraph.is_some(), "Tester");
    let xml = copied(h.state());
    assert!(xml.contains("\tline-height: 30pt;\n"), "{xml}");
    h.get_by_label("OK").click();
    h.run_steps(3);
    // Drawn 30 points apart, whatever the size; read back and pasted.
    let back = reopened(h.state_mut());
    assert!((look_of(&back, id).spacing * 20.0 * 1.2 - 30.0).abs() < 1e-3);
    let ds = h.state_mut().designer.as_mut().unwrap();
    ds.undo();
    assert_eq!(look_of(h.state(), id).spacing, 1.5, "one undo step");
    crate::i18n::set_french(None);
}

/// A field beside the text keeps its size when both are made bold (or
/// resized): only a text object is fitted.
#[test]
fn only_texts_are_fitted() {
    let ctx = egui::Context::default();
    let mut app = layout_app();
    let id = text(&mut app);
    let was = object(&app, 100).bounds.clone();
    for sel in [vec![100], vec![100, id]] {
        app.designer.as_mut().unwrap().select(sel);
        app.format_any(&ctx, &crate::textstyle::Fmt::Face(attr::BOLD));
        assert_eq!(object(&app, 100).bounds, was);
        app.format_any(&ctx, &crate::textstyle::Fmt::Size(20));
        assert_eq!(object(&app, 100).bounds, was);
    }
    assert_ne!(object(&app, id).bounds.right, 400.0);
}

/// FileMaker 26: a text's box grows downwards with its type, from Format ›
/// Size and from the Inspector alike, and never gets lower again.
#[test]
fn a_larger_text_has_a_higher_box() {
    use egui::accesskit::Role::SpinButton;
    let ctx = egui::Context::default();
    let size = crate::textstyle::Fmt::Size;
    let mut app = layout_app();
    let id = text(&mut app);
    // 23 points high again, `right` its right edge.
    let low = |app: &mut App, right: f64, flags: u64| {
        let o = app.designer.as_mut().unwrap().object_mut(id).unwrap();
        (o.bounds.right, o.bounds.bottom) = (right, 123.0);
        o.text_flags = Some(flags);
    };
    let high = |app: &App| {
        let b = &object(app, id).bounds;
        assert_eq!((b.left, b.top), (200.0, 100.0));
        b.bottom - b.top
    };
    app.format_any(&ctx, &size(24));
    let line = high(&app);
    // 31 in Helvetica Neue.
    assert!((30.0..40.0).contains(&line), "{line}");
    app.format_any(&ctx, &size(12));
    assert_eq!(high(&app), line);
    // Wrapped in 90 points: three lines.
    low(&mut app, 290.0, fmstore::layouts::TEXT_WRAP);
    app.format_any(&ctx, &size(24));
    assert_eq!(object(&app, id).bounds.right, 290.0);
    assert!(high(&app) > 2.5 * line, "{}", high(&app));
    // With room for one line it wraps in the same width too.
    low(&mut app, 600.0, fmstore::layouts::TEXT_WRAP);
    app.format_any(&ctx, &size(24));
    assert_eq!(object(&app, id).bounds.right, 600.0);
    assert_eq!(high(&app), line);

    app.format_any(&ctx, &size(12));
    low(&mut app, 400.0, 0);
    let mut h = crate::ui_tests::harness_for(app);
    h.run_steps(3);
    h.get_by_label(tr("Appearance")).click();
    h.run_steps(3);
    h.get_by_role_and_label(SpinButton, tr("Size"))
        .set_value_accesskit(24.0);
    h.run_steps(3);
    assert_eq!(high(h.state()), line);
    // Dragged past 100 points and back: as high as the last size needs.
    low(h.state_mut(), 400.0, 0);
    let at = h.get_by_role_and_label(SpinButton, tr("Size")).rect();
    let at = |x: f32| at.center() + Vec2::new(x, 0.0);
    h.drag_at(at(0.0));
    for x in [50.0, 100.0, 5.0] {
        h.hover_at(at(x));
        h.run_steps(1);
    }
    h.drop_at(at(5.0));
    h.run_steps(3);
    let now = look_of(h.state(), id).font_size;
    assert!((25.0..40.0).contains(&now), "{now}");
    assert!((30.0..60.0).contains(&high(h.state())));
}

/// A text in a group made bold: the group is refitted round its members.
#[test]
fn a_group_follows_a_text_fitted() {
    let ctx = egui::Context::default();
    let mut app = layout_app();
    let a = text(&mut app);
    let b = text(&mut app);
    let ds = app.designer.as_mut().unwrap();
    shift(&mut ds.object_mut(b).unwrap().bounds, 20.0, 40.0);
    ds.select([a, b]);
    ds.group();
    let g = *ds.sel.first().unwrap();
    ds.select([b]);
    app.format_any(&ctx, &crate::textstyle::Fmt::Size(40));
    ds_check(&app, g, &[a, b]);
    app.designer.as_mut().unwrap().select([a]);
    app.format_any(&ctx, &crate::textstyle::Fmt::Size(8));
    ds_check(&app, g, &[a, b]);
}

fn ds_check(app: &App, g: u64, members: &[u64]) {
    let l = &app.designer.as_ref().unwrap().layout;
    let at = |id: u64| l.absolute(l.objects.iter().find(|o| o.id == id).unwrap());
    assert_eq!(Some(at(g)), union(members.iter().map(|m| at(*m))));
}

/// The font set on all the characters of a text (its runs, not the
/// object's style) is in its copy, and comes back with it.
#[test]
fn the_font_of_one_run_is_copied() {
    let _one = crate::fmclip::tests::ONE.lock();
    let mut app = layout_app();
    let id = text(&mut app);
    let (ds, doc) = (app.designer.as_mut().unwrap(), app.doc.as_mut().unwrap());
    ds.ensure_font(doc, "Courier New", None).unwrap();
    ds.caret = Some((id, 0, 16));
    let ctx = egui::Context::default();
    app.format_any(&ctx, &crate::textstyle::Fmt::Font("Courier New".into()));
    let want = run_fonts(object(&app, id));
    assert_eq!(want.len(), 1);
    let xml = copied(&app);
    let (ds, d) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    let had: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
    assert_eq!(crate::fmclip::paste_layout(ds, d, &xml), 1);
    let new = ds.layout.objects.iter().find(|o| !had.contains(&o.id));
    assert_eq!(run_fonts(new.unwrap()), want, "{xml}");
}

/// A snippet of FileMaker's naming a font this file has not: the font is
/// added to the file, under the number the pasted object has.
#[test]
fn a_font_pasted_is_added_to_the_file() {
    let _one = crate::fmclip::tests::ONE.lock();
    let mut app = layout_app();
    let id = text(&mut app);
    let xml = copied(&app).replace("(Arial)", "(Papyrus,Papyrus-Regular)");
    let xml = xml.replace(
        "<Style>",
        "<Style><CharacterStyle mask=\"1\"><font-family>Impact</font-family><Font-size>12</Font-size><Face>0</Face><Color>#000000</Color></CharacterStyle>",
    );
    app.designer.as_mut().unwrap().select([id]);
    let (ds, d) = (app.designer.as_mut().unwrap(), app.doc.as_mut().unwrap());
    let mut error = None;
    let from = format!("{xml}\n");
    assert!(crate::fmclip::paste_foreign(ds, d, Some(&from), &mut error));
    let new = *ds.sel.first().unwrap();
    assert_ne!(new, id);
    let app = reopened(&mut app);
    let o = object(&app, new);
    let fonts = fmstore::themes::read_fonts(app.doc.as_ref().unwrap().file.bytes()).unwrap();
    let name = |id: u16| fonts.get(&id).map(|f| f.name.clone());
    let runs: Vec<_> = run_fonts(o).into_iter().map(name).collect();
    assert_eq!(runs, [Some("Impact".to_string())]);
    let style = ObjectStyle::parse(&o.style_raw).local;
    let Some(theme::Value::Enum(f)) = style[&(SELF, NORMAL)].get(&prop::FONT_FAMILY) else {
        panic!("no font");
    };
    assert_eq!(name(*f as u16).as_deref(), Some("Papyrus"));
}

/// A deleted text put back after a save is another object in the file
/// (its id is not given again): it is still copied, pasting adds what was
/// copied only, and undo and redo go on with it.
#[test]
fn undone_after_a_save() {
    let _one = crate::fmclip::tests::ONE.lock();
    let mut app = layout_app();
    let id = text(&mut app);
    let save = |app: &mut App| {
        let (ds, d) = (app.designer.as_mut().unwrap(), app.doc.as_mut().unwrap());
        ds.apply(d);
        let b = crate::saved_bytes(d, None).unwrap();
        d.file = d.file.replaced(b).unwrap();
        d.db.layouts = fmp12::layouts::layouts(&d.file).unwrap();
        crate::design::reload_layouts(d);
        ds.note_file_ids(d);
        ds.reloaded(d);
    };
    save(&mut app);
    fn ds(app: &mut App) -> &mut Designer {
        app.designer.as_mut().unwrap()
    }
    let texts = |app: &mut App| -> Vec<(u64, f64)> {
        let all = ds(app).layout.objects.iter();
        all.filter(|o| o.text.as_deref() == Some("Alpha Beta Gamma"))
            .map(|o| (o.id, o.bounds.top))
            .collect()
    };
    ds(&mut app).select([id]);
    ds(&mut app).delete_selection();
    save(&mut app);
    ds(&mut app).undo();
    let back = texts(&mut app)[0].0;
    ds(&mut app).select([back]);
    let xml = copied(&app);
    assert!(xml.contains("Alpha Beta Gamma"), "{xml}");
    let (to, d) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    assert_eq!(crate::fmclip::paste_layout(to, d, &xml), 1);
    ds(&mut app).undo();
    // Another text, then a save: undone, it goes, not the first.
    let other = text(&mut app);
    ds(&mut app).object_mut(other).unwrap().bounds.top = 300.0;
    save(&mut app);
    let ids: Vec<u64> = texts(&mut app).iter().map(|t| t.0).collect();
    assert_eq!(ids, [other, back], "the file keeps the ids");
    ds(&mut app).select([other]);
    ds(&mut app).delete_selection();
    assert_eq!(texts(&mut app), [(back, 100.0)]);
    save(&mut app);
    ds(&mut app).undo();
    assert_eq!(texts(&mut app).len(), 2);
    ds(&mut app).redo();
    assert_eq!(texts(&mut app), [(back, 100.0)], "deleted again");
}

/// An object's shadow, its styles, its title and its label's link, all at
/// once, come back from the clipboard XML.
#[test]
fn everything_at_once_is_copied() {
    let _one = crate::fmclip::tests::ONE.lock();
    let ctx = egui::Context::default();
    let mut app = layout_app();
    let label = text(&mut app);
    let id = text(&mut app);
    let pt = |v: f64| Length {
        value: v,
        unit: Unit::Pt,
    };
    let shadow = theme::Value::Shadow {
        inset: false,
        color: theme::Rgba {
            r: 0.0,
            g: 0.0,
            b: 1.0,
            a: 0.5,
        },
        x: pt(-3.0),
        y: pt(4.5),
        blur: pt(100.0),
        spread: pt(2.0),
    };
    let title = fmp12::calc::compile(
        "\"T\"",
        0,
        &fmp12::calc::FileNames::load(&app.doc.as_ref().unwrap().file).unwrap(),
    );
    let ds = app.designer.as_mut().unwrap();
    ds.select([id]);
    ds.set_prop(&[id], "shadow", prop::BOX_SHADOW, Some(shadow));
    let o = ds.object_mut(id).unwrap();
    o.acc_title = Some(title.unwrap().tokens);
    o.label_key = Some(label);
    for m in [attr::BOLD, attr::LOWER, attr::HIGHLIGHT, attr::SUPER] {
        app.format_any(&ctx, &crate::textstyle::Fmt::Face(m));
    }
    app.designer.as_mut().unwrap().caret = Some((id, 0, 5));
    app.format_any(&ctx, &crate::textstyle::Fmt::Color([255, 0, 0]));
    app.format_any(&ctx, &crate::textstyle::Fmt::Size(30));
    app.designer.as_mut().unwrap().caret = None;
    let o = object(&app, id).clone();
    app.designer.as_mut().unwrap().select([label, id]);
    let xml = copied(&app);
    let (ds, d) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
    let had: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
    assert_eq!(crate::fmclip::paste_layout(ds, d, &xml), 2);
    let new: Vec<_> = (ds.layout.objects.iter())
        .filter(|o| !had.contains(&o.id))
        .collect();
    let n = new.iter().find(|o| o.acc_title.is_some()).unwrap();
    let l = new.iter().find(|o| o.acc_title.is_none()).unwrap();
    assert_eq!(n.label_key, Some(l.id));
    assert_eq!(n.acc_title, o.acc_title);
    let local = |o: &LayoutObject| ObjectStyle::parse(&o.style_raw).local;
    assert_eq!(local(n), local(&o), "{xml}");
    let runs = |o: &LayoutObject| styled_text(o).unwrap().chars;
    assert_eq!(runs(n), runs(&o), "{xml}");
}

/// LAY-04 v1.8 §2.12.1: the property and value of each style.
const PROPERTIES: [(&str, u16, u32, i64); 9] = [
    ("Gras", 256, 65, 2),
    ("Italique", 512, 67, 2),
    ("Souligné", 1024, 505, 1),
    ("Petites Majuscules", 2, 68, 2),
    ("Exposant", 4, 506, 2),
    ("Indice", 8, 506, 3),
    ("MAJUSCULES", 16, 75, 3),
    ("minuscules", 32, 75, 4),
    ("Nom propre", 48, 75, 2),
];

/// The local `.self` property `p` of object `id`.
fn local(app: &App, id: u64, p: u32) -> Option<theme::Value> {
    let local = ObjectStyle::parse(&object(app, id).style_raw).local;
    local.get(&(SELF, NORMAL))?.get(&p).cloned()
}

/// A text, a field and a button, selected.
fn three_kinds(app: &mut App) -> [u64; 3] {
    let id = text(app);
    let ds = app.designer.as_mut().unwrap();
    let button = ds.add(LayoutObject {
        kind: kind::BUTTON,
        bounds: Bounds {
            top: 300.0,
            left: 20.0,
            bottom: 330.0,
            right: 120.0,
        },
        style_raw: new_style(80),
        text: Some("Go".into()),
        ..Default::default()
    });
    ds.select([id, 100, button]);
    [id, 100, button]
}

/// LAY-04 v1.8 T41: every style is a property of a text, a field and a
/// button; the file read again has it, with a property nothing here knows
/// and the bytes of an object not touched; *Texte brut* takes it off.
#[test]
fn styles_are_properties_of_every_kind() {
    crate::prefs::get();
    crate::i18n::set_french(Some(true));
    let ctx = egui::Context::default();
    let mut app = layout_app();
    let ids = three_kinds(&mut app);
    // Property 999 of a form not decoded, field 14.
    let odd = [0x0A, 0x07, 0x08, 0xE7, 0x07, 0x72, 0x02, 0x08, 0x05];
    let mut raw = vec![0x0A, 0x11, 0x0A, 0x0F, 0x08, 1, 0x10, 1, 0x1A, 0x09];
    raw.extend(odd);
    raw.extend([0x18, 61]);
    let ds = app.designer.as_mut().unwrap();
    ds.object_mut(100).unwrap().style_raw = raw;
    let whole = |app: &App| -> Vec<LayoutObject> {
        let all = app.designer.as_ref().unwrap().layout.objects.iter();
        all.filter(|o| !ids.contains(&o.id)).cloned().collect()
    };
    let others = whole(&reopened(&mut app));
    assert!(!others.is_empty());
    let yellow = theme::Value::Color(theme::Rgba {
        r: 1.0,
        g: 1.0,
        b: 0.0,
        a: 1.0,
    });
    let mut cases: Vec<_> = (PROPERTIES.iter())
        .map(|c| (c.0, c.1, c.2, theme::Value::Enum(c.3)))
        .collect();
    cases.push(("Mettre en surbrillance", 4096, 609, yellow));
    for (item, bits, p, v) in cases {
        app.run_item(&ctx, &["Format", "Style", item]);
        let back = reopened(&mut app);
        for id in ids {
            assert_eq!(local(&back, id, p).as_ref(), Some(&v), "{item} {id}");
            assert_eq!(own_faces(&look_of(&back, id)), bits, "{item} {id}");
        }
        let raw = &object(&back, 100).style_raw;
        assert!(raw.windows(odd.len()).any(|w| w == odd), "{item}");
        assert_eq!(whole(&back), others, "{item}: the others' bytes");
        app.run_item(&ctx, &["Format", "Style", "Texte brut"]);
        for id in ids {
            assert_eq!(local(&app, id, p), None, "{item} {id}");
        }
    }
    crate::i18n::set_french(None);
}

/// A style of the theme (on `.self`, or on `.text`) is taken off a text, a
/// field and a button by its command.
#[test]
fn an_inherited_style_is_taken_off() {
    crate::prefs::get();
    crate::i18n::set_french(Some(true));
    let ctx = egui::Context::default();
    for (item, bits, p, v) in PROPERTIES {
        for element in [SELF, TEXT] {
            let mut app = layout_app();
            let ids = three_kinds(&mut app);
            let tys = ids.map(|id| ObjectStyle::parse(&object(&app, id).style_raw).object_type);
            let number = app.designer.as_ref().unwrap().layout.theme;
            let themes = &mut app.doc.as_mut().unwrap().db.themes;
            let th = themes.iter_mut().find(|t| t.number == number).unwrap();
            for ty in tys {
                let rules = th.styles.entry((ty, String::new())).or_default();
                let own = rules.entry((element, NORMAL)).or_default();
                own.insert(p, theme::Value::Enum(v));
            }
            for id in ids {
                assert_eq!(own_faces(&look_of(&app, id)), bits, "{item} {id}");
            }
            app.run_item(&ctx, &["Format", "Style", item]);
            // A text's runs say it.
            let shown = |id: u64| {
                let own = own_faces(&look_of(&app, id));
                let runs = object(&app, id).char_runs();
                runs.first().map_or(own, |r| r.1.faces(own))
            };
            assert_eq!(shown(ids[0]), 0, "{item} {element} text");
            // 68's normal value is not known (🔸).
            if p != 68 {
                assert_eq!(ids.map(shown), [0; 3], "{item} {element}");
            }
        }
    }
    crate::i18n::set_french(None);
}

/// Files BaseCraft wrote before LAY-04 v1.8 have lowercase, title case,
/// subscript and highlight as one run over the text, FileMaker's pasted
/// ones mask `7FB7` with face 2 or 4: drawn, and taken off by the menu.
#[test]
fn styles_stored_as_whole_runs() {
    use fmstore::styled::{CharStyle, Styled};
    crate::prefs::get();
    crate::i18n::set_french(Some(true));
    let ctx = egui::Context::default();
    for (item, m, bits) in [
        ("minuscules", mask::UPPER, face::LOWER),
        ("Nom propre", mask::UPPER, face::TITLE),
        ("Indice", mask::SUPER, face::SUB),
        ("Mettre en surbrillance", mask::HIGHLIGHT, face::HIGHLIGHT),
        ("Petites Majuscules", 0x7FB6, 2),
        ("Exposant", 0x7FB6, 4),
    ] {
        let mut app = layout_app();
        let id = text(&mut app);
        let mut st = Styled::plain("Alpha Beta Gamma");
        st.chars = vec![(0, CharStyle::new(m, 0, bits, 16, [0, 0, 0, 255]))];
        let o = app.designer.as_mut().unwrap().object_mut(id).unwrap();
        set_styled_text(o, st);
        let runs = object(&app, id).text_runs.clone();
        let mut back = reopened(&mut app);
        assert_eq!(object(&back, id).text_runs, runs, "{item}");
        let shown = |app: &App| object(app, id).char_runs()[0].1.faces(0);
        assert_eq!(shown(&back), bits, "{item}");
        let [(_, size, up, yellow)] = &drawn(&back, id)[..] else {
            panic!("{item}: one piece");
        };
        let script = [face::SUPER, face::SUB].contains(&bits);
        assert_eq!(*size < 12.0, script, "{item}: {size}");
        assert_eq!((*up, *yellow), (bits == 4, bits == 4096), "{item}");
        back.designer.as_mut().unwrap().select([id]);
        assert!(menu_node(&mut back, &["Format", "Style", item]).1, "{item}");
        back.run_item(&ctx, &["Format", "Style", item]);
        let o = object(&back, id);
        let left = o.char_runs().first().map_or(0, |r| r.1.faces(0));
        assert_eq!((left, own_faces(&look_of(&back, id))), (0, 0), "{item}");
    }
    crate::i18n::set_french(None);
}

/// Copy Object Style and Format Painter carry every face from a text to a
/// field.
#[test]
fn the_painter_carries_every_face() {
    let ctx = egui::Context::default();
    let mut app = layout_app();
    let id = text(&mut app);
    for a in attr::ALL {
        app.designer.as_mut().unwrap().select([id]);
        app.format_any(&ctx, &crate::textstyle::Fmt::Plain);
        app.format_any(&ctx, &crate::textstyle::Fmt::Face(a));
        let ds = app.designer.as_mut().unwrap();
        ds.copy_style();
        ds.select([100]);
        ds.paste_style();
        assert_eq!(own_faces(&look_of(&app, 100)), a.face, "{a:?} pasted");
        let ds = app.designer.as_mut().unwrap();
        ds.revert_style();
        ds.select([id]);
        ds.toggle_painter();
        let at = rect_of(&ds.layout.absolute(ds.object(100).unwrap())).center();
        ds.press(at, false, false, false, None);
        assert_eq!(own_faces(&look_of(&app, 100)), a.face, "{a:?} painted");
    }
}

/// `x y blur spread` and the opacity of a shadow.
fn shadow(unit: Unit, v: [f64; 4], blue: f32, a: f32) -> theme::Value {
    let [x, y, blur, spread] = v.map(|value| Length { value, unit });
    theme::Value::Shadow {
        inset: false,
        color: theme::Rgba {
            r: 0.0,
            g: 0.0,
            b: blue,
            a,
        },
        x,
        y,
        blur,
        spread,
    }
}

/// LAY-08 v1.3.1 §2.8.1: unticked, a shadow leaves property 618 only, in
/// the file too, and comes back from there; over the theme's it needs
/// `none`; pasted, `none` stays only there.
#[test]
fn an_unticked_shadow_is_property_618() {
    let _one = crate::fmclip::tests::ONE.lock();
    let mut app = layout_app();
    let id = text(&mut app);
    let v = shadow(Unit::Em, [0.5, 0.5, 1.0, 0.0], 0.0, 0.5);
    let ds = app.designer.as_mut().unwrap();
    ds.set_prop(&[id], "shadow", prop::BOX_SHADOW, Some(v.clone()));
    let tick = |app: &mut App, on: bool| {
        let doc = app.doc.as_ref().unwrap();
        let ds = app.designer.as_mut().unwrap();
        let theme = fmp12::theme::of_layout(&doc.db.themes, &ds.layout).map(|t| t.into_owned());
        ds.set_styles(&[id], "shadow", |s| {
            with_shadow(theme.as_ref(), s, NORMAL, 0, on)
        });
    };
    let pair = |app: &App| (local(app, id, 122), local(app, id, 618));
    tick(&mut app, false);
    assert_eq!(pair(&app), (None, Some(v.clone())));
    let mut back = reopened(&mut app);
    assert_eq!(pair(&back), (None, Some(v.clone())), "from the file");
    tick(&mut back, true);
    assert_eq!(pair(&back), (Some(v.clone()), Some(v.clone())));
    // Pasted as FileMaker copies it just unticked (R43).
    let paste = |app: &mut App| -> u64 {
        let xml = copied(app);
        let kept = "-fm-box-shadow-persist:";
        assert!(xml.contains(kept), "{xml}");
        let xml = xml.replace(kept, &format!("box-shadow: none;\n\t{kept}"));
        let (ds, d) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
        assert_eq!(crate::fmclip::paste_layout(ds, d, &xml), 1);
        *ds.sel.first().unwrap()
    };
    let new = paste(&mut app);
    assert_eq!(local(&app, new, 122), None);
    assert_eq!(local(&app, new, 618), Some(v.clone()));
    // The theme has one.
    app.designer.as_mut().unwrap().select([id]);
    let number = app.designer.as_ref().unwrap().layout.theme;
    let themes = &mut app.doc.as_mut().unwrap().db.themes;
    let th = themes.iter_mut().find(|t| t.number == number).unwrap();
    let rules = th.styles.entry((70, String::new())).or_default();
    let own = rules.entry((SELF, NORMAL)).or_default();
    own.insert(122, shadow(Unit::Pt, [1.0; 4], 0.0, 1.0));
    assert!(look_of(&app, id).fx.shadows[0].is_some());
    tick(&mut app, false);
    assert_eq!(local(&app, id, 122), Some(theme::Value::None));
    assert!(look_of(&app, id).fx.shadows[0].is_none());
    let new = paste(&mut app);
    assert_eq!(local(&app, new, 122), Some(theme::Value::None));
}

/// One value typed in the shadow's panel with three objects selected: the
/// others' other values stay, em lengths in em; one without a shadow has
/// none.
#[test]
fn one_shadow_value_edited() {
    let mut app = layout_app();
    let ids = three_kinds(&mut app);
    let em = shadow(Unit::Em, [0.5, 0.25, 1.0, 0.0], 0.0, 0.5);
    let blue = shadow(Unit::Pt, [7.0, 8.0, 9.0, 1.0], 1.0, 0.25);
    let ds = app.designer.as_mut().unwrap();
    ds.set_prop(&ids[2..], "a", prop::BOX_SHADOW, Some(em));
    ds.set_prop(&ids[1..2], "b", prop::BOX_SHADOW, Some(blue));
    let mut h = crate::ui_tests::harness_for(app);
    h.run_steps(3);
    // The panel shows the button, the last object added.
    h.get_by_label(tr("Appearance")).click();
    h.run_steps(3);
    let t = panes::t;
    h.get_all_by_label(t("Pencil")).next().unwrap().click();
    h.run_steps(3);
    h.get_by_role_and_label(egui::accesskit::Role::SpinButton, t("Vertical offset"))
        .set_value_accesskit(4.0);
    h.run_steps(3);
    let got = ids.map(|id| local(h.state(), id, 122));
    let y = Length {
        value: 4.0,
        unit: Unit::Pt,
    };
    let with_y = |v: theme::Value| match v {
        theme::Value::Shadow {
            inset,
            color,
            x,
            blur,
            spread,
            ..
        } => theme::Value::Shadow {
            inset,
            color,
            x,
            y,
            blur,
            spread,
        },
        v => v,
    };
    let em = shadow(Unit::Em, [0.5, 0.25, 1.0, 0.0], 0.0, 0.5);
    let blue = shadow(Unit::Pt, [7.0, 8.0, 9.0, 1.0], 1.0, 0.25);
    assert_eq!(got, [None, Some(with_y(blue)), Some(with_y(em))]);
}

/// An inner shadow stored on `.self` (pasted CSS may put it there) stays
/// when the outer one is ticked; a `none` that takes off the theme's shadow
/// of another state stays too.
#[test]
fn shadows_of_the_other_kind_and_states() {
    let set = |raw: &[u8], v: &theme::Value| {
        theme::with_local_prop(raw, SELF, NORMAL, prop::BOX_SHADOW, Some(v))
    };
    let outer = shadow(Unit::Pt, [3.0; 4], 0.0, 1.0);
    let mut inside = outer.clone();
    if let theme::Value::Shadow { inset, .. } = &mut inside {
        *inset = true;
    }
    let raw = with_shadow(None, &set(&[], &inside), NORMAL, 0, true);
    assert_eq!(shadow_of(None, &raw, NORMAL, 1).0, Some(inside), "inner");
    assert!(shadow_of(None, &raw, NORMAL, 0).0.is_some(), "outer");

    const HOVER: u32 = 2;
    let mut th = theme::Theme::default();
    let rules = th.styles.entry((0, String::new())).or_default();
    rules.entry((SELF, HOVER)).or_default().insert(122, outer);
    let raw = set(&[], &theme::Value::None);
    let kept = without_idle_none(Some(&th), &raw, NORMAL);
    let look = th.resolve(&ObjectStyle::parse(&kept), SELF, HOVER);
    assert_eq!(look.get(&122), Some(&theme::Value::None));
}

/// A padding typed in the Inspector moves a field's text under any theme: as
/// margins of `.text` where the theme gives it a place of its own, as
/// FileMaker's Inspector stores it (FileMaker Pro 26.0.1 on a Mac).
#[test]
fn a_typed_padding_moves_a_fields_text() {
    use fmp12::theme::{INNER_BORDER, NORMAL, ObjectStyle, TEXT, Theme, Value, prop};
    let list = fmp12::theme::with_object_type(&[], 62);
    let mut th = Theme::default();
    let room = |th: &Theme, raw: &[u8]| {
        let style = ObjectStyle::parse(raw);
        let parts: Vec<u32> = style.local.keys().map(|k| k.0).collect();
        (print::look::resolve(Some(th), &style).padding, parts)
    };
    let raw = super::with_padding(Some(&th), &list, NORMAL, 3, 9.0);
    assert_eq!(room(&th, &raw), ([0.0, 0.0, 0.0, 9.0], vec![INNER_BORDER]));
    let rules = [
        (prop::POSITION, Value::Enum(3)),
        (prop::TOP + 1, super::pt(17.0)),
        (prop::MARGIN + 3, super::pt(6.0)),
    ];
    let own = [((TEXT, NORMAL), rules.into())].into();
    th.styles = [((62, String::new()), own)].into();
    assert_eq!(room(&th, &list), ([0.0, 17.0, 0.0, 6.0], vec![]));
    let raw = super::with_padding(Some(&th), &list, NORMAL, 3, 9.0);
    let raw = super::with_padding(Some(&th), &raw, NORMAL, 1, 20.5);
    assert_eq!(room(&th, &raw), ([0.0, 20.5, 0.0, 9.0], vec![TEXT]));
}

/// LAY-04 T34: bold off where the style itself is in the bold face names
/// the regular face: the style's would still draw bold.
#[test]
fn plain_over_a_bold_style() {
    crate::prefs::get();
    if installed("Arial").is_none() {
        return;
    }
    crate::i18n::set_french(Some(true));
    // (With the layout's own styles.)
    let look_of = |app: &App, id: u64| {
        let l = &app.designer.as_ref().unwrap().layout;
        let theme = fmp12::theme::of_layout(&app.doc.as_ref().unwrap().db.themes, l);
        let o = l.objects.iter().find(|o| o.id == id).unwrap();
        look::resolve(theme.as_deref(), &ObjectStyle::parse(&o.style_raw))
    };
    let ctx = egui::Context::default();
    let mut app = layout_app();
    let id = text(&mut app);
    app.run_item(&ctx, &["Format", "Style", "Gras"]);
    let ds = app.designer.as_mut().unwrap();
    // The bold look saved to the layout's style, the object without its own.
    let bold = ds.object(id).unwrap().style_raw.clone();
    let style = fmstore::themes::with_style_change(&[], "", 70, &bold).unwrap();
    ds.layout.styles_raw = style;
    ds.object_mut(id).unwrap().style_raw = new_style(70);
    assert!(look_of(&app, id).bold);
    app.run_item(&ctx, &["Format", "Style", "Gras"]);
    let lk = look_of(&app, id);
    assert!(!lk.bold);
    let f = print::fonts::find(lk.family.as_deref().unwrap(), false, false).unwrap();
    assert_eq!(
        print::fonts::postscript_name(&f).as_deref(),
        Some("ArialMT")
    );
}
