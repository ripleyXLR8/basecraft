//! The editor of a field whose text takes several lines: each line stays
//! where it is drawn while the field is not being edited.

use std::ops::Range;
use std::sync::Arc;

use eframe::egui::emath::GuiRounding as _;
use eframe::egui::text::LayoutJob;
use eframe::egui::{self, Color32, Galley, Pos2, Rect, Stroke, TextFormat, Vec2};
use fmp12::layouts::{LayoutObject, field_flags};

use crate::look::Look;

/// A line [`crate::display::draw`] draws of a text.
pub struct Line {
    /// Its bytes in the text, without its line end.
    pub at: Range<usize>,
    /// Whether a line end follows them.
    pub ends: bool,
    pub baseline: f32,
    /// The box it is drawn in: the next line's is right below.
    pub room: Rect,
}

/// A piece of laid out text: whole lines, one after the other.
pub struct Part {
    pub galley: Arc<Galley>,
    pub pos: Pos2,
    /// 0 left, 1 centre, 2 right.
    pub align: u8,
    /// Whether a line end follows it.
    pub ends: bool,
}

/// The field being edited: its object, how it looks and where it is.
pub type Field<'a> = (&'a LayoutObject, &'a Look, Rect);

/// How the box of a field goes beyond its place while it is edited.
#[derive(Clone, Copy)]
pub struct Grow {
    /// How much higher it is.
    pub more: f32,
    /// How much further down it may go.
    pub below: f32,
}

/// Whether the box of field object `o` grows downwards while it is edited,
/// until all its lines show. FileMaker Pro 26.0.1 on a Mac does so for an
/// edit box and a drop-down list, wherever their text stands, and not for a
/// field with a scroll bar.
// ponytail: a repeating field's box too (the repetition being edited only).
pub fn grows(o: &LayoutObject) -> bool {
    let bar = o.display == 0 && o.field_flags & field_flags::FO_SCROLL_BAR != 0;
    let shown = fmstore::layouts::shown_repetitions(o.repetitions).0;
    o.kind == 1 && o.display <= 1 && !bar && shown == 1
}

fn height_key() -> egui::Id {
    egui::Id::NULL.with("bc_field_height")
}

/// The editor that has the focus, and how high its field's box has to be
/// for all its lines ([`needs`]).
pub fn height(ctx: &egui::Context) -> Option<(egui::Id, f32)> {
    ctx.data(|d| d.get_temp::<(egui::Id, f32)>(height_key()))
        .filter(|x| ctx.memory(|m| m.has_focus(x.0)))
}

/// The box of the field edited by `id` has to be high enough for the lines
/// `g` (`None`: a single one) and `around`, what is above and below them: it
/// is drawn so from the next frame on.
pub fn needs(ctx: &egui::Context, id: egui::Id, g: Option<&Galley>, around: f32) {
    let high = g.map_or(0.0, |g| {
        let top = g.rows.first().map_or(0.0, |r| r.min_y());
        let end = g.rows.last().map_or(0.0, |r| r.max_y());
        // (To whole points, not one more for a rounding.)
        (end - top + around - 0.01).ceil()
    });
    let now = Some((id, high));
    if ctx.data(|d| d.get_temp(height_key())) != now {
        ctx.data_mut(|d| d.insert_temp(height_key(), (id, high)));
        ctx.request_repaint();
    }
}

/// Whether the styled value `st` takes several lines in `r`.
pub fn several(ctx: &egui::Context, lk: &Look, r: Rect, st: &engine::Styled) -> bool {
    let parts = lk.value_parts(ctx, r, st);
    parts.len() > 1 || parts.iter().any(|p| p.galley.rows.len() > 1)
}

/// Where the editor of several lines goes: over the field's text box, from a
/// whole pixel on, so that its lines are rounded as those drawn. egui shows
/// one point more than an editor's box: here to the end of the text box.
pub fn room(ui: &egui::Ui, (o, lk, r): Field<'_>) -> Rect {
    let c = crate::display::text_box(lk, o.kind, r);
    let min = c.min.round_to_pixels(ui.pixels_per_point());
    Rect::from_min_max(min, c.max - Vec2::new(0.0, 1.0))
}

/// The layouter of an editor over the whole text box `at`, for the text of
/// `field` as it is typed: each line where it is drawn, `scrolled` higher.
/// `styles` are those of a styled value. The text is only drawn with
/// `shown`; `spell` underlines the questionable words.
pub fn layouter<'a>(
    (o, lk, r): Field<'a>,
    at: Rect,
    styles: Option<engine::Styled>,
    (shown, spell): (bool, bool),
    scrolled: f32,
) -> impl FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> Arc<Galley> + use<'a> {
    move |ui, buf, _| {
        let text = buf.as_str();
        let color = if shown {
            lk.color
        } else {
            Color32::TRANSPARENT
        };
        let parts = match &styles {
            Some(st) if shown => {
                let st = st.fit(text).unwrap_or_else(|| engine::Styled::plain(text));
                lk.value_parts(ui.ctx(), r, &st)
            }
            // The words are drawn already.
            Some(st) => {
                let st = st.fit(text).unwrap_or_else(|| engine::Styled::plain(text));
                let clear = |p: Part| Part {
                    galley: unseen(ui, &p.galley),
                    ..p
                };
                let parts = lk.value_parts(ui.ctx(), r, &st);
                parts.into_iter().map(clear).collect()
            }
            None => {
                let marks = if spell {
                    crate::spelling_ui::questionable(text)
                } else {
                    Vec::new()
                };
                plain(ui, (o, lk, r), text, &marks, color)
            }
        };
        join((text, color), &parts, at, scrolled, ui.pixels_per_point())
    }
}

/// `galley` with nothing to see.
fn unseen(ui: &egui::Ui, galley: &Galley) -> Arc<Galley> {
    let mut job = LayoutJob::clone(&galley.job);
    for s in &mut job.sections {
        s.format.color = Color32::TRANSPARENT;
    }
    let clear = ui.fonts_mut(|f| f.layout_job(job));
    let mut clear = Arc::unwrap_or_clone(clear);
    for (row, seen) in clear.rows.iter_mut().zip(&galley.rows) {
        row.pos = seen.pos;
        // (A tab is as wide as its gap.)
        let row = Arc::make_mut(&mut row.row);
        row.size.x = seen.size.x;
        for (glyph, seen) in row.glyphs.iter_mut().zip(&seen.glyphs) {
            glyph.advance_width = seen.advance_width;
        }
    }
    Arc::new(clear)
}

/// The lines of `text`, a plain value of the field, where
/// [`crate::display::draw`] puts them, with the words `marks` underlined.
fn plain(
    ui: &egui::Ui,
    (o, lk, r): Field<'_>,
    text: &str,
    marks: &[Range<usize>],
    color: Color32,
) -> Vec<Part> {
    let laid = |line: &Line, pieces: &[(&str, bool)], stops: &[f32]| {
        let mut job = LayoutJob {
            keep_trailing_whitespace: true,
            ..Default::default()
        };
        for (s, bad) in pieces {
            let underline = match bad {
                true if color.a() > 0 => Stroke::new(1.0, Color32::RED),
                _ => Stroke::NONE,
            };
            let format = TextFormat {
                font_id: lk.font(),
                color,
                line_height: Some(line.room.height()),
                underline,
                ..Default::default()
            };
            job.append(s, 0.0, format);
        }
        crate::display::tabbed(ui.ctx(), job, stops)
    };
    // As drawn: at the font's own height.
    let plain = |s: &str, stops: &[f32]| {
        let job = LayoutJob::simple(s.into(), lk.font(), color, f32::INFINITY);
        crate::display::tabbed(ui.ctx(), job, stops)
    };
    // How far below its top the baseline of a line is, drawn and here.
    let drawn = plain("X", &[]);
    let base = |galley: &Galley| {
        let glyph = galley.rows.first().and_then(|row| row.row.glyphs.first());
        glyph.map_or(0.0, |g| g.pos.y)
    };
    let pixels = ui.pixels_per_point();
    let mut drop = None;
    crate::display::lines(o, lk, r, text)
        .iter()
        .map(|line| {
            let mut pieces = Vec::new();
            let mut from = line.at.start;
            let first = marks.partition_point(|m| m.end <= from);
            for m in marks[first..].iter().take_while(|m| m.start < line.at.end) {
                let (a, b) = (m.start.max(from), m.end.min(line.at.end));
                pieces.extend([(&text[from..a], false), (&text[a..b], true)]);
                from = b;
            }
            pieces.push((&text[from..line.at.end], false));
            let stops = lk.stops(&text[line.at.clone()]);
            let galley = laid(line, &pieces, &stops);
            let drop = *drop.get_or_insert_with(|| {
                let here = base(&laid(line, &[("X", false)], &[]));
                base(&drawn).round_to_pixels(pixels) - here.round_to_pixels(pixels)
            });
            // As drawn, a line's last spaces do not count.
            let words = match lk.align {
                0 => Rect::ZERO,
                _ => plain(text[line.at.clone()].trim_end_matches(' '), &stops).rect,
            };
            let x = [
                line.room.left(),
                line.room.center().x - words.center().x,
                line.room.right() - words.right(),
            ];
            Part {
                galley,
                pos: Pos2::new(
                    x[lk.align as usize],
                    (line.baseline - base(&drawn)).round_to_pixels(pixels) + drop,
                ),
                align: lk.align,
                ends: line.ends,
            }
        })
        .collect()
}

/// One galley of `text` for the editor over `at`, `scrolled` higher, from
/// its `parts`. As large as `at`, it is not moved by the editor.
fn join(
    (text, color): (&str, Color32),
    parts: &[Part],
    at: Rect,
    scrolled: f32,
    pixels: f32,
) -> Arc<Galley> {
    // (A galley whose job has no section is not drawn.)
    let whole = LayoutJob::simple(
        text.replace('\r', "\n"),
        egui::FontId::default(),
        color,
        f32::INFINITY,
    );
    let galleys: Vec<_> = parts.iter().map(|p| p.galley.clone()).collect();
    let mut g = Galley::concat(Arc::new(whole), &galleys, pixels);
    let origin = at.min.to_vec2() + Vec2::new(0.0, scrolled);
    let mut rows = g.rows.iter_mut();
    g.mesh_bounds = Rect::NOTHING;
    for (i, p) in parts.iter().enumerate() {
        let count = p.galley.rows.len();
        for (k, (old, row)) in p.galley.rows.iter().zip(rows.by_ref()).enumerate() {
            let last = k + 1 == count;
            row.ends_with_newline = old.ends_with_newline || (last && p.ends);
            let mut pos = p.pos.round_to_pixels(pixels) + old.pos.to_vec2();
            // The insertion point goes after the last spaces, and where
            // text is added the line makes room for them.
            let end = row.row.glyphs.last().map_or(0.0, |g| g.max_x());
            let words = |g: &&egui::epaint::text::Glyph| g.chr != ' ';
            let end_of_words = row.row.glyphs.iter().rev().find(words);
            let spaces = end - end_of_words.map_or(0.0, |g| g.max_x());
            if row.ends_with_newline || (last && i + 1 == parts.len()) {
                pos.x -= spaces * [0.0, 0.5, 1.0][p.align as usize];
            }
            if row.row.size.x < end {
                Arc::make_mut(&mut row.row).size.x = end;
            }
            row.pos = (pos.round_to_pixels(pixels) - origin).round_to_pixels(pixels);
            g.mesh_bounds |= row.visuals.mesh_bounds.translate(row.pos.to_vec2());
        }
    }
    g.rect = Rect::from_min_size(Pos2::ZERO, at.size());
    Arc::new(g)
}

/// How far the lines of the editor `id` are scrolled: only while it has the
/// focus. A field that is left shows its first line again.
pub fn scrolled(ui: &egui::Ui, id: egui::Id, focused: bool) -> f32 {
    let key = id.with("lines_scrolled");
    ui.data_mut(|d| {
        if focused {
            d.get_temp(key).unwrap_or(0.0)
        } else {
            d.remove::<f32>(key);
            0.0
        }
    })
}

/// Scrolls the lines `g` of the editor `id` over `at`, `scrolled` now, so
/// that the line of the insertion point can be read.
pub fn follow(ui: &egui::Ui, id: egui::Id, at: Rect, scrolled: f32, g: &Galley) {
    let Some(cursor) = egui::TextEdit::load_state(ui.ctx(), id)
        .and_then(|s| s.cursor.char_range())
        .map(|c| c.primary)
    else {
        return;
    };
    let line = g
        .pos_from_cursor(cursor)
        .translate(Vec2::new(0.0, scrolled));
    let first = g.rows.first().map_or(0.0, |r| r.min_y() + scrolled);
    // The room under a line's letters may be out of the box, as it is when
    // the last line that fits is drawn.
    const PLAY: f32 = 3.0;
    let to = if line.min.y <= first {
        0.0
    } else if line.min.y < scrolled {
        line.min.y
    } else if line.max.y > scrolled + at.height() + PLAY {
        (line.max.y - at.height()).min(line.min.y)
    } else {
        scrolled
    };
    // No further than the last line.
    let end = g.rows.last().map_or(0.0, |r| r.max_y() + scrolled);
    let to = to.min(end - at.height()).max(0.0);
    let to = to.round_to_pixels(ui.pixels_per_point());
    if to != scrolled {
        ui.data_mut(|d| d.insert_temp(id.with("lines_scrolled"), to));
        // egui has asked to show the line where it was, out of the box: the
        // page would scroll there.
        let seen = line.translate(at.min.to_vec2() - Vec2::new(0.0, to));
        ui.scroll_to_rect(seen.intersect(at), None);
        ui.ctx().request_repaint();
    }
}
