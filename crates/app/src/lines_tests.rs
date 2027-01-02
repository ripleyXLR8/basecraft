//! Typing in a field whose text takes several lines: the lines stay where
//! they are drawn, the pointer and the arrows find them, and the field's box
//! grows until all of them show.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use egui::emath::GuiRounding as _;
use egui::{Key, Modifiers as M, Pos2, Rect};
use egui_kittest::Harness;
use fmp12::layouts::{LayoutObject, field_flags as ff, kind as K};
use fmp12::theme::{NORMAL, SELF, Value, prop, with_local_prop};

use super::*;
use crate::entry_tests::{bills, run, values};
use crate::journey_tests::press;

/// A blank line, a line too long for the field and a last space.
const NOTE: &str =
    "The key is in the shed.\rBeds \r\rDug in early spring, with gloves and a spade.\rEnd";

/// Two bills, the first with `text` in its Nom: a field 120 points wide and
/// `high` points high, changed by `change`.
fn notes(text: &str, high: f64, change: impl Fn(&mut LayoutObject)) -> App {
    let mut app = bills(2, 0, 1);
    let d = app.doc.as_mut().unwrap();
    let l = &mut d.layouts[app.layout];
    l.objects.retain(|o| o.id < 110);
    l.tab_order.retain(|o| *o < 110);
    let o = &mut l.objects[0];
    o.bounds.bottom = o.bounds.top + high;
    change(o);
    let (t, f) = nom(d);
    d.db.set_values(t, 0, &[(f, text.to_string())]);
    app
}

fn nom(d: &Doc) -> (u32, u32) {
    let t = d.db.tables.iter().find(|t| t.name == "Bills").unwrap();
    (t.id, t.field_by_name("Nom").unwrap().id)
}

/// The start of the page, and the notes field on it.
fn places(h: &Harness<'_, App>) -> (Pos2, Rect) {
    let key = egui::Id::NULL.with("bc_browse_origin");
    let origin: Pos2 = h.ctx.data(|d| d.get_temp(key)).unwrap();
    let a = h.state();
    let l = &a.doc.as_ref().unwrap().layouts[a.layout];
    let b = l.absolute(&l.objects[0]);
    let at = |x: f64, y: f64| origin + egui::vec2(x as f32, y as f32);
    (
        origin,
        Rect::from_min_max(at(b.left, b.top), at(b.right, b.bottom)),
    )
}

/// The lines to be seen in the notes field: the words, where they start and
/// their baseline, on whole pixels as they are drawn.
fn drawn(h: &Harness<'_, App>) -> Vec<(String, Pos2)> {
    drawn_in(h, places(h).1)
}

fn drawn_in(h: &Harness<'_, App>, b: Rect) -> Vec<(String, Pos2)> {
    let px = h.ctx.pixels_per_point();
    let mut lines = Vec::new();
    for s in &h.output().shapes {
        let egui::Shape::Text(t) = &s.shape else {
            continue;
        };
        let clear = |s: &egui::text::LayoutSection| s.format.color.a() == 0;
        if t.galley.job.sections.iter().all(clear) {
            continue;
        }
        for row in &t.galley.rows {
            let Some(g) = row.glyphs.first() else {
                continue;
            };
            let start = t.pos.round_to_pixels(px) + row.pos.to_vec2();
            let at = start + g.pos.to_vec2().round_to_pixels(px);
            if b.contains(at) && s.clip_rect.contains(at - egui::vec2(-1.0, 1.0)) {
                lines.push((row.text().trim_end().to_string(), at));
            }
        }
    }
    lines.sort_by(|a, b| a.1.y.total_cmp(&b.1.y));
    lines
}

/// A click on the first letter of the line that starts with `words`.
fn click(h: &mut Harness<'_, App>, words: &str) {
    let lines = drawn(h);
    let line = lines.iter().find(|l| l.0.starts_with(words));
    press(h, line.unwrap().1 + egui::vec2(1.0, -3.0));
    h.run_steps(4);
}

/// A click beside the fields: the field is left and the record saved.
fn leave(h: &mut Harness<'_, App>) {
    let (origin, _) = places(h);
    press(h, origin + egui::vec2(300.0, 150.0));
    h.run_steps(4);
    assert_eq!(h.ctx.memory(|m| m.focused()), None);
}

fn key(h: &mut Harness<'_, App>, k: Key) {
    h.key_press(k);
    h.run_steps(4);
}

/// The whole text of the entered field replaced.
fn retype(h: &mut Harness<'_, App>, s: &str) {
    h.key_press_modifiers(M::COMMAND, Key::A);
    h.run_steps(1);
    h.event(egui::Event::Paste(s.into()));
    h.run_steps(4);
}

fn typed(h: &mut Harness<'_, App>, s: &str) {
    h.event(egui::Event::Text(s.into()));
    h.run_steps(4);
}

/// The characters selected in the entered field: from and to.
fn selected(h: &Harness<'_, App>) -> (usize, usize) {
    let id = h.ctx.memory(|m| m.focused()).unwrap();
    let state = egui::TextEdit::load_state(&h.ctx, id).unwrap();
    let c = state.cursor.char_range().unwrap();
    (c.secondary.index.0, c.primary.index.0)
}

fn set(o: &mut LayoutObject, p: u32, v: u32) {
    let v = Value::Enum(v.into());
    o.style_raw = with_local_prop(&o.style_raw, SELF, NORMAL, p, Some(&v));
}

/// LAY-08 §2.3, §2.6: entering a field moves none of its lines, however
/// they are aligned, and whether or not all of them fit.
#[test]
fn entering_moves_no_line() {
    for (across, down, high) in [
        (1, 0, 130.0),
        (2, 0, 130.0),
        (3, 0, 130.0),
        (1, 1, 130.0),
        (2, 2, 130.0),
        (1, 0, 40.0),
        (3, 2, 40.0),
    ] {
        let mut h = run(notes(NOTE, high, |o| {
            set(o, prop::TEXT_ALIGN, across);
            set(o, prop::VERTICAL_ALIGN, down);
        }));
        let before = drawn(&h);
        assert!(before.len() >= 2, "{before:?}");
        // (A last space makes room for itself where text is added.)
        let same = |l: &&(String, Pos2)| across == 1 || l.0 != "Beds";
        click(&mut h, "The key");
        assert_eq!(selected(&h).1, 0);
        let after = drawn(&h);
        // (The box of a low field grows, and a line it cut shows.)
        let low = high < 100.0 && after.len() == before.len() + 1;
        let same_lines = after.len() == before.len() || low;
        assert!(same_lines, "{across} {down} {high}: {before:?} {after:?}");
        for (b, a) in before.iter().zip(&after).filter(|l| same(&l.0)) {
            assert_eq!(b, a, "{across} {down} {high}");
        }
        leave(&mut h);
        assert_eq!(drawn(&h), before);
    }
}

/// A click goes to its line, the arrows to the line above and below, and
/// Return begins a new one.
#[test]
fn the_pointer_and_the_arrows_find_the_lines() {
    let mut h = run(notes("alpha\rbeta\rgamma", 100.0, |_| {}));
    click(&mut h, "beta");
    assert_eq!(selected(&h), (6, 6));
    key(&mut h, Key::ArrowDown);
    assert_eq!(selected(&h), (11, 11));
    key(&mut h, Key::End);
    assert_eq!(selected(&h), (16, 16));
    key(&mut h, Key::ArrowUp);
    assert_eq!(selected(&h), (10, 10));
    key(&mut h, Key::ArrowUp);
    key(&mut h, Key::Home);
    assert_eq!(selected(&h), (0, 0));
    // Every line end counts as one character.
    h.key_press_modifiers(M::COMMAND, Key::A);
    h.run_steps(2);
    assert_eq!(selected(&h), (0, 16));
    click(&mut h, "gamma");
    key(&mut h, Key::ArrowUp);
    key(&mut h, Key::End);
    typed(&mut h, "s");
    key(&mut h, Key::Enter);
    typed(&mut h, "new");
    let lines = drawn(&h);
    let words: Vec<_> = lines.iter().map(|l| l.0.as_str()).collect();
    assert_eq!(words, ["alpha", "betas", "new", "gamma"]);
    leave(&mut h);
    assert_eq!(values(&h, "Bills", "Nom")[0], "alpha\rbetas\rnew\rgamma");
    assert_eq!(drawn(&h), lines);
}

/// The letters `of` the notes field's value in red.
fn in_red(app: &mut App, of: std::ops::Range<u32>) {
    let d = app.doc.as_mut().unwrap();
    let (t, f) = nom(d);
    let text = d.db.table(t).unwrap().raw(0, f).unwrap().clone();
    let style = |rgba, set| {
        let mut style = fmstore::styled::CharStyle::plain(12, rgba);
        style.set_mask(set);
        style
    };
    let plain = style([0, 0, 0, 255], 0);
    let red = style([200, 0, 0, 255], fmstore::styled::mask::COLOR);
    let mut value = engine::Styled::plain(&text);
    value.chars = vec![(0, plain), (of.start, red), (of.end, plain)];
    d.db.set_styled(t, 0, engine::rep_key(f, 1), Some(value));
}

/// Lines that end after a hyphen, without a space: they stay when the field
/// is entered, and a click, the arrows and typed text find them.
#[test]
fn lines_without_spaces_are_entered_as_drawn() {
    for text in [
        "rose-tulip-lily-daisy-iris-poppy-aster-phlox-sage",
        // (egui would break this one after its spaces.)
        "rose and tulip-lily-daisy, iris-poppy and aster-phlox-sage",
    ] {
        let plain = entered(text, |_| {});
        assert!(plain[0].iter().any(|l| l.ends_with('-')), "{plain:?}");
        // Words in another color, over the end of a line, change none of this.
        assert_eq!(entered(text, |app| in_red(app, 5..22)), plain);
    }
}

/// The words of the lines of `text`, before and after more are typed.
fn entered(text: &str, change: impl Fn(&mut App)) -> [Vec<String>; 2] {
    let mut app = notes(text, 130.0, |_| {});
    change(&mut app);
    let mut h = run(app);
    let before = drawn(&h);
    let words: Vec<_> = before.iter().map(|l| l.0.clone()).collect();
    // Where each line begins ([`drawn`] leaves out the space at its end).
    let (mut starts, mut end) = (Vec::new(), 0);
    for line in &words {
        let at = end + text[end..].find(line.as_str()).unwrap();
        assert!(at <= end + 1, "{words:?}");
        starts.push(at);
        end = at + line.len();
    }
    assert!(end == text.len() && starts.len() > 2, "{words:?}");
    let (second, third) = (starts[1], starts[2]);
    click(&mut h, &words[1]);
    assert_eq!(selected(&h), (second, second));
    assert_eq!(drawn(&h), before);
    key(&mut h, Key::ArrowDown);
    assert_eq!(selected(&h).1, third);
    key(&mut h, Key::ArrowUp);
    assert_eq!(selected(&h).1, second);
    key(&mut h, Key::ArrowLeft);
    assert_eq!(selected(&h).1, second - 1);
    key(&mut h, Key::ArrowRight);
    typed(&mut h, "moss-");
    let last = drawn(&h).pop().unwrap().0;
    click(&mut h, &last);
    key(&mut h, Key::End);
    typed(&mut h, "-mint-thyme");
    let lines = drawn(&h);
    leave(&mut h);
    assert_eq!(drawn(&h), lines);
    let (a, b) = text.split_at(second);
    assert_eq!(
        values(&h, "Bills", "Nom")[0],
        format!("{a}moss-{b}-mint-thyme")
    );
    [words, lines.into_iter().map(|l| l.0).collect()]
}

/// Where the first letter `c` in the notes field is.
fn letter(h: &Harness<'_, App>, c: char) -> Rect {
    let b = places(h).1;
    let shapes = h.output().shapes.iter();
    // (A styled line has a copy that only shows words in a bold face.)
    let seen = |s: &egui::text::LayoutSection| s.format.color.a() > 0;
    let texts = shapes.filter_map(|s| match &s.shape {
        egui::Shape::Text(t) if t.galley.job.sections.iter().any(seen) => Some(t),
        _ => None,
    });
    texts
        .flat_map(|t| t.galley.rows.iter().map(|row| (t.pos, row)))
        .flat_map(|(at, row)| row.glyphs.iter().map(move |g| (at + row.pos.to_vec2(), g)))
        .filter(|(_, g)| g.chr == c)
        .map(|(at, g)| g.logical_rect().translate(at.to_vec2()))
        .find(|r| b.contains(r.center()))
        .unwrap()
}

/// What follows a tab stays at its stop while the field is edited. A click
/// finds both halves of the gap, the insertion point after a tab is at the
/// stop, and a selection covers the gap.
#[test]
fn a_tab_is_as_wide_as_its_gap() {
    for styled in [false, true] {
        let text = "ab\tcd\t";
        let mut app = notes(text, 60.0, |_| {});
        if styled {
            let d = app.doc.as_mut().unwrap();
            let (t, f) = nom(d);
            let mut st = engine::Styled::plain(text);
            let mut red = fmstore::styled::CharStyle::plain(12, [200, 0, 0, 255]);
            red.set_mask(fmstore::styled::mask::COLOR);
            st.chars = vec![(0, red)];
            d.db.set_styled(t, 0, engine::rep_key(f, 1), Some(st));
        }
        let mut h = run(app);
        let [a, b, c, d] = ['a', 'b', 'c', 'd'].map(|c| letter(&h, c));
        let stop = |x: f32, n: f32| (-0.6..1.6).contains(&(x - a.left() - 36.0 * n));
        assert!(stop(c.left(), 1.0), "{a:?} {c:?}");
        press(&mut h, c.left_center() - egui::vec2(3.0, 0.0));
        h.run_steps(4);
        assert_eq!(selected(&h), (3, 3));
        assert_eq!(letter(&h, 'c').left(), c.left());
        press(&mut h, b.right_center() + egui::vec2(3.0, 0.0));
        h.run_steps(4);
        assert_eq!(selected(&h), (2, 2));
        key(&mut h, Key::End);
        assert_eq!(selected(&h), (6, 6));
        let cursor = h.output().platform_output.ime.unwrap().cursor_rect;
        assert!(stop(cursor.center().x, 2.0), "{a:?} {cursor:?}");
        h.key_press_modifiers(M::SHIFT, Key::ArrowLeft);
        h.run_steps(2);
        assert_eq!(selected(&h), (6, 5));
        let color = h.ctx.global_style().visuals.selection.bg_fill;
        let mut marked = Rect::NOTHING;
        for s in &h.output().shapes {
            let egui::Shape::Text(t) = &s.shape else {
                continue;
            };
            for row in &t.galley.rows {
                let at = (t.pos + row.pos.to_vec2()).to_vec2();
                for v in &row.visuals.mesh.vertices {
                    if v.color == color {
                        marked.extend_with(v.pos + at);
                    }
                }
            }
        }
        assert!((marked.left() - d.right()).abs() < 0.6, "{d:?} {marked:?}");
        assert!(stop(marked.right(), 2.0), "{a:?} {marked:?}");
    }
}

/// A text of one line that gets a second one: both stay when it is left.
#[test]
fn a_second_line_stays_where_it_was_typed() {
    let mut h = run(notes("Oak", 60.0, |_| {}));
    click(&mut h, "Oak");
    key(&mut h, Key::End);
    key(&mut h, Key::Enter);
    typed(&mut h, "Elm");
    let lines = drawn(&h);
    assert_eq!(lines.len(), 2, "{lines:?}");
    leave(&mut h);
    assert_eq!(drawn(&h), lines);
    assert_eq!(values(&h, "Bills", "Nom")[0], "Oak\rElm");
}

/// Lines with tabs, in paragraphs of several lines: they stay when the field
/// is entered, and a click and typed text find them.
#[test]
fn lines_with_tabs_are_entered_as_drawn() {
    let text = "Tea\t2 a small box of green leaves\rOil\t3 bottles, one of them large";
    let mut h = run(notes(text, 130.0, |_| {}));
    let before = drawn(&h);
    let words: Vec<_> = before.iter().map(|l| l.0.clone()).collect();
    assert!(words.len() >= 4 && words[0].contains('\t'), "{words:?}");
    click(&mut h, &words[1]);
    assert_eq!(drawn(&h), before);
    let second = text.find(words[1].trim_end()).unwrap();
    assert_eq!(selected(&h), (second, second));
    typed(&mut h, "very ");
    let lines = drawn(&h);
    leave(&mut h);
    assert_eq!(drawn(&h), lines);
    let (a, b) = text.split_at(second);
    assert_eq!(values(&h, "Bills", "Nom")[0], format!("{a}very {b}"));
}

/// Reading a field changes nothing: its line ends stay as they are, and the
/// record is not opened. Control and an arrow go to the next record.
#[test]
fn reading_the_lines_changes_nothing() {
    let text = "one\ntwo\r\nthree\t3\u{b}\rfour ";
    let mut h = run(notes(text, 100.0, |_| {}));
    click(&mut h, "two");
    for k in [Key::ArrowDown, Key::ArrowDown, Key::ArrowDown, Key::End] {
        key(&mut h, k);
    }
    assert_eq!(selected(&h).1, text.chars().count());
    assert!(h.state().editing.is_none());
    h.key_press_modifiers(M::COMMAND, Key::ArrowDown);
    h.run_steps(4);
    assert_eq!(h.state_mut().current_record(), Some(1));
    assert_eq!(values(&h, "Bills", "Nom"), [text, "B2"]);
}

/// APP-11: the lines of a value with styled words stay too, and the words
/// keep their styles while others are typed.
#[test]
fn styled_lines_stay() {
    let mut app = notes(NOTE, 130.0, |o| set(o, prop::TEXT_ALIGN, 2));
    let d = app.doc.as_mut().unwrap();
    let (t, f) = nom(d);
    let mut st = engine::Styled::plain(NOTE);
    let plain = fmstore::styled::CharStyle::plain(12, [0, 0, 0, 255]);
    let mut large = fmstore::styled::CharStyle::plain(18, [200, 0, 0, 255]);
    large.set_mask(fmstore::styled::mask::SIZE | fmstore::styled::mask::COLOR);
    st.chars = vec![(0, plain), (24, large), (28, plain)];
    d.db.set_styled(t, 0, engine::rep_key(f, 1), Some(st));
    let mut h = run(app);
    let before = drawn(&h);
    click(&mut h, "The key");
    let after = drawn(&h);
    let words = |l: &[(String, Pos2)]| l.iter().map(|l| l.0.clone()).collect::<Vec<_>>();
    assert_eq!(words(&before), words(&after));
    for (b, a) in before.iter().zip(&after) {
        assert_eq!(b.1.y, a.1.y, "{}", b.0);
        // ("Beds" makes room for its last space.)
        assert!(b.1.x == a.1.x || b.0 == "Beds", "{}", b.0);
    }
    typed(&mut h, "x");
    leave(&mut h);
    let d = h.state().doc.as_ref().unwrap();
    let styled =
        d.db.table(t)
            .unwrap()
            .styled(0, engine::rep_key(f, 1))
            .unwrap();
    assert_eq!(styled.text, format!("x{NOTE}"));
    assert!(styled.chars.iter().any(|c| c.0 == 25 && c.1.size() == 18));
}

/// The lines under and through a styled value's words, and the color behind
/// them, stay where they are when its field is entered: in a field of one
/// line and in one of several.
#[test]
fn a_values_lines_stay_when_it_is_entered() {
    use fmstore::styled::{CharStyle, attr, mask};
    for (text, high) in [("Two words", 22.0), ("Two words\rTwo lines", 60.0)] {
        let mut app = notes(text, high, |_| {});
        let d = app.doc.as_mut().unwrap();
        let (t, f) = nom(d);
        let mut own = CharStyle::plain(12, [0, 0, 0, 255]);
        own.set_mask(mask::UNDERLINE | mask::STRIKE | mask::HIGHLIGHT);
        for a in [attr::DOUBLE_UNDERLINE, attr::STRIKE, attr::HIGHLIGHT] {
            own.set_attr(a, true);
        }
        let mut st = engine::Styled::plain(text);
        st.chars = vec![(0, own)];
        d.db.set_styled(t, 0, engine::rep_key(f, 1), Some(st));
        let mut h = run(app);
        let before = marks(&h);
        // Two lines under the words, one through them and the color.
        assert_eq!(before.len(), 4 * text.split('\r').count(), "{before:?}");
        click(&mut h, "Two");
        assert_eq!(marks(&h), before, "{text:?}");
        leave(&mut h);
        assert_eq!(marks(&h), before, "{text:?}");
    }
}

/// Where the lines and the colors in the notes field are.
fn marks(h: &Harness<'_, App>) -> Vec<Rect> {
    let field = places(h).1;
    let mut marks = Vec::new();
    for s in &h.output().shapes {
        let egui::Shape::Text(t) = &s.shape else {
            continue;
        };
        let start = t.pos.round_to_pixels(h.ctx.pixels_per_point());
        for row in &t.galley.rows {
            let at = start + row.pos.to_vec2();
            let own = crate::display::marks_of(row);
            marks.extend(own.iter().map(|(r, _)| r.translate(at.to_vec2())));
        }
    }
    marks.retain(|r| field.contains(r.center()));
    marks
}

/// More lines than fit, in a field with a scroll bar, whose box does not
/// grow: the line of the insertion point is always to be seen, the page
/// stays where it is, and the field shows its first line again once it is
/// left.
#[test]
fn the_lines_follow_the_insertion_point() {
    let lines: Vec<String> = (1..=9).map(|i| format!("Line {i}")).collect();
    let bar = |o: &mut LayoutObject| o.field_flags |= ff::FO_SCROLL_BAR;
    let mut h = run(notes(&lines.join("\r"), 50.0, bar));
    let (page, field) = places(&h);
    let before = drawn(&h);
    assert!(before.len() < 6, "{before:?}");
    click(&mut h, "Line 1");
    for line in &lines[1..] {
        key(&mut h, Key::ArrowDown);
        let seen = drawn(&h);
        let at = seen.iter().find(|l| l.0 == *line).expect(line).1;
        assert!(at.y < field.bottom() - 2.0, "{line}: {at:?} in {field:?}");
    }
    assert!(!drawn(&h).iter().any(|l| l.0 == "Line 1"));
    for line in lines[..8].iter().rev() {
        key(&mut h, Key::ArrowUp);
        assert!(drawn(&h).iter().any(|l| l.0 == *line), "{line}");
    }
    assert_eq!(drawn(&h), before);
    h.key_press_modifiers(M::CTRL, Key::End);
    h.run_steps(4);
    assert!(drawn(&h).iter().any(|l| l.0 == "Line 9"));
    assert_eq!(places(&h).0, page);
    assert_eq!(h.state().objs.grown, None);
    // Lines taken away: no empty room is left below the last one.
    for _ in 0..3 * "\rLine 9".len() {
        key(&mut h, Key::Backspace);
    }
    let seen = drawn(&h);
    let (above, last) = (&seen[seen.len() - 2], &seen[seen.len() - 1]);
    assert_eq!(last.0, "Line 6");
    let line = last.1.y - above.1.y;
    assert!(field.bottom() - last.1.y < line, "{seen:?} in {field:?}");
    h.key_press_modifiers(M::COMMAND, Key::Z);
    h.run_steps(4);
    leave(&mut h);
    assert_eq!(drawn(&h), before);
}

/// LOC-03: the questionable words of every line are underlined.
#[test]
fn questionable_words_are_underlined_in_every_line() {
    let words = fmstore::spelling::WordList::parse("fern\nmoss\nreed\n");
    crate::spelling_ui::set_main(Some(words));
    let mut h = run(notes("fern zqx\rmoss\rxzq reed", 100.0, |_| {}));
    click(&mut h, "moss");
    let mut marked = Vec::new();
    for s in &h.output().shapes {
        let egui::Shape::Text(t) = &s.shape else {
            continue;
        };
        for row in &t.galley.rows {
            let red = |v: &egui::epaint::Vertex| v.color == egui::Color32::RED;
            let seen: Vec<_> = row
                .visuals
                .mesh
                .vertices
                .iter()
                .filter(|v| red(v))
                .collect();
            if let (Some(a), Some(b)) = (seen.first(), seen.last()) {
                let under = a.pos.x.min(b.pos.x)..=a.pos.x.max(b.pos.x);
                let word = row
                    .glyphs
                    .iter()
                    .filter(|g| under.contains(&(g.pos.x + 1.0)));
                marked.push(word.map(|g| g.chr).collect::<String>());
            }
        }
    }
    crate::spelling_ui::set_main(None);
    assert_eq!(marked, ["zqx", "xzq"]);
}

const FIVE: &str = "one\rtwo\rthree\rfour\rfive";

/// The notes field's whole box, with what it covers below its place.
fn whole(h: &Harness<'_, App>) -> Rect {
    let b = places(h).1;
    h.state().objs.grown.map_or(b, |r| b.union(r))
}

fn words(h: &Harness<'_, App>) -> Vec<String> {
    drawn_in(h, whole(h)).into_iter().map(|l| l.0).collect()
}

/// The last line's end, where text is added.
fn to_the_end(h: &mut Harness<'_, App>) {
    h.key_press_modifiers(M::CTRL, Key::End);
    h.run_steps(4);
}

/// While a field is edited, its box grows downwards until all its lines
/// show, wherever its text stands; left, it is as it was (FileMaker Pro 26 on
/// a Mac).
#[test]
fn the_box_grows_with_its_lines() {
    for (display, down) in [(0, 0), (0, 1), (0, 2), (1, 0)] {
        let case = format!("display {display}, text at {down}");
        let mut h = run(notes(FIVE, 24.0, |o| {
            o.display = display;
            set(o, prop::VERTICAL_ALIGN, down);
        }));
        let (page, place) = places(&h);
        let before = drawn(&h);
        assert!(before.len() < 5, "{case}: {before:?}");
        click(&mut h, "one");
        let five = whole(&h);
        assert_eq!(five.min, place.min, "{case}");
        assert_eq!(five.right(), place.right(), "{case}");
        assert_eq!(words(&h), ["one", "two", "three", "four", "five"], "{case}");
        assert!(h.state().editing.is_none(), "{case}: the record is open");
        // A line more, a line higher; no empty room below the last one.
        to_the_end(&mut h);
        key(&mut h, Key::Enter);
        let line = whole(&h).height() - five.height();
        assert!(line > 5.0, "{case}: {line}");
        typed(&mut h, "six");
        assert_eq!(words(&h).last().unwrap(), "six", "{case}");
        let around = five.height() - 5.0 * line;
        assert!((0.0..line).contains(&around), "{case}: {around} {line}");
        key(&mut h, Key::Enter);
        assert_eq!(whole(&h).height(), five.height() + 2.0 * line, "{case}");
        // Lines taken away.
        retype(&mut h, "one\rtwo");
        assert_eq!(whole(&h).height(), 2.0 * line + around, "{case}");
        retype(&mut h, "one");
        assert_eq!(h.state().objs.grown, None, "{case}");
        retype(&mut h, FIVE);
        assert_eq!(whole(&h), five, "{case}");
        leave(&mut h);
        assert_eq!(h.state().objs.grown, None, "{case}");
        assert_eq!(drawn(&h), before, "{case}");
        assert_eq!(places(&h), (page, place), "{case}");
    }
}

/// Enough room for the lines: the box and the lines stay as they are.
#[test]
fn a_box_with_room_does_not_grow() {
    let mut h = run(notes("one\rtwo", 60.0, |o| {
        set(o, prop::VERTICAL_ALIGN, 1);
    }));
    let before = drawn(&h);
    click(&mut h, "two");
    assert_eq!(h.state().objs.grown, None);
    assert_eq!(drawn(&h), before);
}

/// More lines than the window has room for: the box ends with the window,
/// and the lines follow the insertion point.
#[test]
fn a_growing_box_ends_with_the_window() {
    let lines: Vec<String> = (1..=90).map(|i| format!("Line {i}")).collect();
    let mut h = run(notes(&lines.join("\r"), 24.0, |_| {}));
    let page = places(&h);
    click(&mut h, "Line 1");
    let window = h.ctx.content_rect();
    let high = whole(&h);
    assert!(high.bottom() > window.center().y, "{high:?} in {window:?}");
    assert!(high.bottom() <= window.bottom(), "{high:?} in {window:?}");
    assert_eq!(words(&h)[0], "Line 1");
    to_the_end(&mut h);
    assert_eq!(words(&h).last().unwrap(), "Line 90");
    assert_eq!((whole(&h), places(&h)), (high, page));
    leave(&mut h);
    assert_eq!(words(&h)[0], "Line 1");
}

/// In List view the box covers the rows below. What hangs over them is the
/// field's: a click there, or at the edge, moves the insertion point and
/// goes to no other record. What is beside it can be entered as usual.
#[test]
fn a_click_in_a_grown_box_stays_in_its_field() {
    let mut app = notes(FIVE, 22.0, |_| {});
    let body = |p: &&mut fmp12::layouts::Part| p.kind == 4;
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    l.parts.iter_mut().find(body).unwrap().height = 44.0;
    let mut h = run(app);
    h.state_mut().set_view(View::List);
    h.run_steps(4);
    let (_, place) = places(&h);
    click(&mut h, "one");
    let over = h.state().objs.grown.unwrap();
    let below = place.translate(egui::vec2(0.0, 44.0));
    assert!(over.intersects(below), "{over:?} {below:?}");
    let line = |h: &Harness<'_, App>, s: &str| {
        let lines = drawn_in(h, whole(h));
        lines.iter().find(|l| l.0 == s).unwrap().1
    };
    let four = line(&h, "four");
    assert!(below.contains(four), "{four:?} {below:?}");
    press(&mut h, four + egui::vec2(1.0, -3.0));
    h.run_steps(4);
    assert_eq!(selected(&h), (14, 14));
    assert_eq!(h.state().objs.grown, Some(over));
    // At the edge.
    let five = line(&h, "five");
    press(&mut h, egui::pos2(over.left() + 1.0, five.y - 3.0));
    h.run_steps(4);
    assert_eq!(selected(&h), (19, 19));
    assert_eq!(h.state().objs.grown, Some(over));
    typed(&mut h, "-");
    assert_eq!(h.state_mut().current_record(), Some(0));
    // The next row's other field, beside the box.
    press(&mut h, below.right_top() + egui::vec2(40.0, 11.0));
    h.run_steps(4);
    assert_eq!(h.state().objs.grown, None);
    assert_eq!(h.state_mut().current_record(), Some(1));
    assert_eq!(edited_object(&h.ctx).map(|o| o.0), Some(101));
    let want = "one\rtwo\rthree\rfour\r-five";
    assert_eq!(values(&h, "Bills", "Nom"), [want, "B2"]);
}

/// A button beside the box does its step at the first click, while the field
/// goes back to its own place.
#[test]
fn a_button_beside_a_grown_box_works_at_once() {
    use fmp12::scripts::{Calc, Step, StepParams, id};
    let mut app = notes(FIVE, 22.0, |_| {});
    let d = app.doc.as_mut().unwrap();
    let mut step = Step::new(id::SET_VARIABLE);
    step.params = StepParams::SetVariable {
        name: "$$pressed".into(),
        value: Some(Calc(design::objects::compile(d, "1").unwrap())),
        repetition: None,
    };
    let l = &mut d.layouts[app.layout];
    let mut b = l.objects[0].clone();
    (b.id, b.kind, b.field) = (120, K::BUTTON, None);
    (b.bounds.left, b.bounds.right) = (140.0, 200.0);
    (b.bounds.top, b.bounds.bottom) = (b.bounds.top + 30.0, b.bounds.bottom + 30.0);
    b.button = Some(step);
    l.objects.push(b);
    let mut h = run(app);
    let (_, place) = places(&h);
    click(&mut h, "one");
    assert!(h.state().objs.grown.is_some());
    let pos = place.right_bottom() + egui::vec2(40.0, 20.0);
    h.event(egui::Event::PointerMoved(pos));
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: M::NONE,
        });
        h.run_steps(3);
    }
    assert_eq!(h.state().objs.grown, None);
    let g = &h.state().engine.as_ref().unwrap().session.globals;
    let pressed = g.get(&("$$pressed".to_string(), 1)).map(|v| v.to_text());
    assert_eq!(pressed.as_deref(), Some("1"));
}

/// The cursor goes from a field of an open popover to one of the layout's
/// (a script's Go to Field: Tab stays in the popover), whose box grows then: the popover stays over that box, and keeps its clicks.
#[test]
fn a_growing_box_stays_under_an_open_popover() {
    use fmp12::layouts::{Bounds, anchor};
    let mut app = notes(FIVE, 22.0, |_| {});
    let l = &mut app.doc.as_mut().unwrap().layouts[app.layout];
    let top = l.objects[0].bounds.top;
    let o = |id, kind, top, left, high| LayoutObject {
        id,
        kind,
        bounds: Bounds {
            top,
            left,
            bottom: top + high,
            right: left + 100.0,
        },
        options: anchor::LEFT | anchor::TOP,
        ..Default::default()
    };
    let button = LayoutObject {
        popover: Some(121),
        ..o(120, K::POPOVER_BUTTON, top + 110.0, 10.0, 22.0)
    };
    let popover = LayoutObject {
        popover: Some(120),
        popover_side: 3,
        flags: fmp12::layouts::popover::NO_TITLE_BAR,
        ..o(121, K::POPOVER, 150.0, 10.0, 90.0)
    };
    let text = LayoutObject {
        parent: Some(121),
        text: Some("upper".into()),
        ..o(122, K::TEXT, 5.0, 5.0, 20.0)
    };
    let mut field = l.objects[1].clone();
    (field.id, field.parent) = (123, Some(121));
    field.bounds = o(0, 0, 35.0, 5.0, 22.0).bounds;
    l.objects.extend([button, popover, text, field]);
    l.tab_order = vec![123, 100, 101];
    let mut h = run(app);
    let note = places(&h).1;
    press(&mut h, note.min + egui::vec2(50.0, 121.0));
    h.run_steps(3);
    let inside = h.state().objs.popover_box.unwrap().min + egui::vec2(40.0, 46.0);
    press(&mut h, inside);
    h.run_steps(3);
    let edited = |h: &Harness<'_, App>| crate::edited_object(&h.ctx).map(|o| o.0);
    assert_eq!(edited(&h), Some(123));
    h.ctx
        .data_mut(|d| d.insert_temp(crate::objects::focus_id(), 100u64));
    h.run_steps(4);
    assert_eq!((edited(&h), h.state().objs.popover), (Some(100), Some(121)));
    assert!(whole(&h).contains(inside), "{:?} {inside}", whole(&h));
    let drawn = |s: &str| {
        let text = |c: &egui::epaint::ClippedShape| match &c.shape {
            egui::Shape::Text(t) => t.galley.text().contains(s),
            _ => false,
        };
        h.output().shapes.iter().rposition(text).unwrap()
    };
    assert!(drawn("five") < drawn("upper"));
    press(&mut h, inside);
    h.run_steps(3);
    assert_eq!(edited(&h), Some(123));
}

/// In a portal the box covers the next rows, and ends where the portal does.
#[test]
fn a_growing_box_stays_in_its_portal() {
    let mut app = bills(1, 3, 3);
    let d = app.doc.as_mut().unwrap();
    let t = d.db.tables.iter().find(|t| t.name == "Lines").unwrap();
    let (t, f) = (t.id, t.field_by_name("Item").unwrap().id);
    d.db.set_values(t, 1, &[(f, "1\r2\r3\r4\r5\r6".to_string())]);
    let mut h = run(app);
    let (origin, _) = places(&h);
    let l = {
        let a = h.state();
        a.doc.as_ref().unwrap().layouts[a.layout].clone()
    };
    let b = |id: u64| l.absolute(l.objects.iter().find(|o| o.id == id).unwrap());
    let (portal, item) = (b(110), b(111));
    let second = origin + egui::vec2(item.left as f32, item.top as f32 + 30.0);
    press(&mut h, second + egui::vec2(20.0, 8.0));
    h.run_steps(4);
    let over = h.state().objs.grown.unwrap();
    assert_eq!(over.left_top(), second + egui::vec2(0.0, 22.0));
    assert_eq!(over.bottom(), origin.y + portal.bottom as f32);
}
