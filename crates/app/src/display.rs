//! Browse mode drawn from LAY-08's display list ([`fmstore::render`]):
//! an object's [`Look`] becomes a [`RenderStyle`], its font the TrueType
//! file egui draws it with, and the resulting [`pdf::Shape`]s are painted
//! here, each clipped to its item's clip.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use eframe::egui::{self, Color32, FontFamily, Pos2, Rect, Stroke, StrokeKind, Vec2};
use fmp12::layouts::LayoutObject;
use fmstore::layouts::{Bounds, Object, Portal};
use fmstore::pdf::{self, Align, Dash, Geometry, Seg, Shape, TrueType};
use fmstore::render::{DisplayItem, RenderStyle, VAlign, render_layout};

use crate::lines::Line;
use crate::look::{CASES, Look};

const OVAL: u64 = 7;
const LINE: u64 = 4;
const PORTAL: u64 = 9;
const BUTTON: u64 = 10;

/// A font as both egui and the display list see it: the same face.
pub struct Font {
    /// The standalone TrueType file, whose metrics lines are broken with and
    /// tabs led to their stops.
    data: Arc<[u8]>,
    family: FontFamily,
    fake_bold: bool,
    fake_italic: bool,
    /// Ascent, descent and line gap, em.
    hhea: [f64; 3],
}

/// The `hhea` of a font file, for [`Font`].
fn hhea(data: &[u8]) -> [f64; 3] {
    TrueType::parse(data).map_or([0.8, 0.2, 0.0], |t| pdf::hhea(&t))
}

/// The fonts of print's pages, as egui draws them. Bold and italic the font
/// has no face for are not faked, as in the PDF.
pub fn printed(fonts: &[print::FontFile]) -> Vec<Arc<Font>> {
    let family = |f: &print::FontFile| match &f.list {
        Some((list, bold, italic)) => crate::fonts::family(Some(list), *bold, *italic).0,
        None if f.family == "Hack" => FontFamily::Monospace,
        None => FontFamily::Proportional,
    };
    let font = |f: &print::FontFile| Font {
        data: f.data.clone(),
        family: family(f),
        fake_bold: false,
        fake_italic: false,
        hhea: hhea(&f.data),
    };
    fonts.iter().map(|f| Arc::new(font(f))).collect()
}

/// The face of `lk`'s font ([`face`]).
fn font(lk: &Look) -> Arc<Font> {
    face(lk.family.as_deref(), lk.bold, lk.italic)
}

/// The line FileMaker makes of a text of `size` in the face of this family
/// list, bold and italic, if known ([`pdf::line`]).
pub fn line(family: Option<&str>, bold: bool, italic: bool, size: f64) -> Option<pdf::Line> {
    pdf::line([(&face(family, bold, italic).data[..], size)])
}

/// The face of a font (family list, bold, italic), loaded once: the
/// installed face egui draws ([`crate::fonts::family`]), else egui's own
/// proportional font (no family, the web build, a CFF face).
fn face(family: Option<&str>, bold: bool, italic: bool) -> Arc<Font> {
    type Key = (Option<String>, bool, bool);
    static CACHE: OnceLock<Mutex<HashMap<Key, Arc<Font>>>> = OnceLock::new();
    let key = (family.map(str::to_string), bold, italic);
    let cache = CACHE.get_or_init(Default::default);
    if let Some(f) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return f;
    }
    let installed = family.and_then(|list| {
        let (family @ FontFamily::Name(_), fake_bold, fake_italic) =
            crate::fonts::family(Some(list), bold, italic)
        else {
            return None;
        };
        let face = print::fonts::find(list, bold, italic)?;
        let (_, data) = print::fonts::pdf_font(&face, bold, italic)?;
        Some((data, family, fake_bold, fake_italic))
    });
    let (data, family, fake_bold, fake_italic) = installed.unwrap_or_else(|| {
        let data = print::fonts::fallback("sans-serif").2;
        (data, FontFamily::Proportional, bold, italic)
    });
    let f = Arc::new(Font {
        hhea: hhea(&data),
        data: data.into(),
        family,
        fake_bold,
        fake_italic,
    });
    if let Ok(mut c) = cache.lock() {
        c.insert(key, f.clone());
    }
    f
}

fn rgb(c: Color32) -> [f64; 3] {
    let [r, g, b, _] = c.to_srgba_unmultiplied();
    [r, g, b].map(|x| f64::from(x) / 255.0)
}

fn color(c: [f64; 3]) -> Color32 {
    let u = |x: f64| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(u(c[0]), u(c[1]), u(c[2]))
}

/// The style closure's value for an object of `kind` drawn with `lk`.
/// Sides that differ, dashed ones and `.inner_border`'s are drawn by
/// [`Look::paint_borders`] in [`draw`]: here their widths are padding.
/// [`with_line`] adds the lines of its font.
pub fn style(lk: &Look, kind: u64) -> RenderStyle {
    let stroke = |(w, c): (f32, Color32)| pdf::Stroke {
        width: f64::from(w),
        rgb: rgb(c),
    };
    let drawn = |s: &&(f32, Color32)| s.0 > 0.0 && s.1.a() > 0;
    let side = match kind {
        LINE | OVAL => lk.borders.iter().find(drawn).copied(),
        _ => lk.even_border(),
    }
    .map(stroke);
    let more = if side.is_some() {
        [0.0; 4]
    } else {
        lk.insets()
    };
    // A text object without a border keeps `lk.least` free all the same.
    let inset = lk.insets();
    let pad = |i: usize| lk.padding[i] + more[i] + (lk.least - inset[i]).max(0.0);
    let [top, right, bottom, left] = [0, 1, 2, 3].map(|i| f64::from(pad(i)));
    RenderStyle {
        // A gradient or a translucent fill is painted under the box
        // instead ([`draw`]).
        fill: (lk.background)
            .filter(|c| lk.fx.gradient.is_none() && c.a() == 255)
            .map(rgb),
        border: side.or((kind == LINE).then_some(pdf::Stroke {
            width: 1.0,
            rgb: rgb(lk.color),
        })),
        radius: f64::from(lk.radius),
        font: 0,
        size: f64::from(lk.font_size.max(4.0)),
        text_rgb: rgb(lk.color),
        align: [Align::Left, Align::Center, Align::Right][usize::from(lk.align.min(2))],
        valign: [VAlign::Top, VAlign::Middle, VAlign::Bottom][usize::from(lk.valign.min(2))],
        pad_left: left,
        pad_top: top,
        pad_right: right,
        pad_bottom: bottom,
        leading: pdf::LEADING * f64::from(lk.spacing),
        line: None,
        // ponytail: the theme's alternate row state is not decoded: not
        // drawn. The portal's scroll bar is set by [`render`].
        alt_fill: None,
        scroll_bar: false,
        one_line: false,
    }
}

/// `st` with the lines that FileMaker makes of `lk`'s font, if known.
fn with_line(st: RenderStyle, lk: &Look) -> RenderStyle {
    let line = line(lk.family.as_deref(), lk.bold, lk.italic, st.size);
    let leading = line.map_or(st.leading, |l| lk.apart(&l) / st.size);
    RenderStyle {
        leading,
        line,
        ..st
    }
}

fn bounds(r: Rect) -> Bounds {
    Bounds {
        top: f64::from(r.top()),
        left: f64::from(r.left()),
        bottom: f64::from(r.bottom()),
        right: f64::from(r.right()),
    }
}

pub fn rect(b: &Bounds) -> Rect {
    Rect::from_min_max(
        egui::pos2(b.left as f32, b.top as f32),
        egui::pos2(b.right as f32, b.bottom as f32),
    )
}

/// LAY-08's display list of object `o` at `r` (screen points) showing
/// `text`, and the fonts its text items use: its own first, then those of
/// the characters it lacks.
pub fn render(
    o: &LayoutObject,
    lk: &Look,
    r: Rect,
    text: Option<&str>,
) -> (Vec<DisplayItem>, Vec<Arc<Font>>) {
    let own = font(lk);
    let text = text.map(|t| print::look::cased(t, lk.faces));
    let mut used = vec![own.clone()];
    if let (Some(t), Some(tt)) = (&text, TrueType::parse(&own.data)) {
        for (family, _) in print::fonts::pieces(t, |c| tt.glyph(c) != 0, lk.bold, lk.italic) {
            let Some(family) = family else { continue };
            let f = font(&Look {
                family: Some(family),
                ..lk.clone()
            });
            if !used.iter().any(|u| Arc::ptr_eq(u, &f)) {
                used.push(f);
            }
        }
    }
    let mut obj = Object::new(o.kind, o.id as u32, bounds(r));
    if o.kind == PORTAL {
        obj.portal = o.portal.map(|(_, rows, _)| Portal {
            occurrence: 0,
            flags: 0,
            first_row: None,
            rows: Some(f64::from(rows.max(1))),
            first_object: None,
        });
    }
    // (`font` keeps only files that parse.)
    let fonts: Vec<TrueType> = (used.iter())
        .filter_map(|f| TrueType::parse(&f.data))
        .collect();
    let mut st = with_line(style(lk, o.kind), lk);
    // LAY-09 v1.7 §2.5 (P09): without bits 02 and 08 a text read from a
    // file stays on one line; BaseCraft's own (no 7.1) wraps as before.
    st.one_line = o.wraps() == Some(false);
    // A button's one-word label too wide for its text box runs into the
    // padding, centred on it (CSS: a word is not broken), as long as it
    // fits inside the border; LAY-08 would cut it ("Id" drawn "I").
    if let (BUTTON, Some(t), Some(tt)) = (o.kind, &text, fonts.first())
        && !t.is_empty()
        && !t.contains(char::is_whitespace)
    {
        let run = pdf::Run::new(t, 0, st.size);
        let w: f64 = t.chars().map(|c| pdf::run_advance(tt, &run, c)).sum();
        let inner = f64::from(r.width()) - 2.0 * st.border.map_or(0.0, |b| b.width);
        let over = w - (inner - st.pad_left - st.pad_right);
        if over > 0.0 && w <= inner {
            st.pad_left = (st.pad_left - over / 2.0).max(0.0);
            st.pad_right = inner - w - st.pad_left;
        }
    }
    // LAY-02 §2.6: the vertical scroll bar (0x01), not when it only shows
    // while scrolling (0x100).
    {
        use fmp12::layouts::portal_flags as pf;
        let f = o.portal_flags;
        st.scroll_bar = o.kind == PORTAL && f & pf::SCROLL_BAR != 0 && f & pf::WHEN_SCROLLING == 0;
        // On screen, Windows' own (`chrome::portal_bar`).
        st.scroll_bar = false;
    }
    let mut items = render_layout(
        &[obj],
        &|_, _| text.clone(),
        0,
        &|_| vec![],
        &fonts,
        &|_| st,
    );
    // The display list draws boxes; an oval is its box's ellipse; LAY-14
    // §2.2: corners of their own.
    let round = lk.radii.iter().any(|r| *r != lk.radius);
    let dash = match lk.fx.lines[0] {
        print::look::DASHED if o.kind == LINE => Dash::Dashed,
        print::look::DOTTED if o.kind == LINE => Dash::Dotted,
        _ => Dash::Solid,
    };
    if lk.faces != 0 {
        for it in &mut items {
            if let Shape::Block(b) = &mut it.shape {
                for r in &mut b.runs {
                    r.face |= lk.faces;
                    let [red, green, blue, _] = lk.fx.highlight;
                    r.highlight = [red, green, blue].map(f64::from);
                }
            }
        }
    }
    if dash != Dash::Solid {
        for it in &mut items {
            if let Shape::Path { dash: d, .. } = &mut it.shape {
                *d = dash;
            }
        }
    }
    if o.kind == OVAL || round {
        for it in &mut items {
            if let Shape::Path { geometry, .. } = &mut it.shape {
                *geometry = if o.kind == OVAL {
                    Geometry::Ellipse
                } else {
                    Geometry::Round(lk.radii.map(f64::from))
                };
            }
        }
    }
    (items, used)
}

/// Draws `o` at `r` with `text`: its box (unless `boxed` is false) and
/// text, from the display list.
pub fn draw(
    painter: &egui::Painter,
    o: &LayoutObject,
    lk: &Look,
    r: Rect,
    text: Option<&str>,
    boxed: bool,
) {
    let (items, fonts) = render(o, lk, r, text);
    let (texts, boxes): (Vec<_>, Vec<_>) = items
        .iter()
        .partition(|it| matches!(it.shape, Shape::Block(_)));
    if boxed {
        let oval = o.kind == OVAL;
        lk.paint_under(painter, r, oval);
        let clear = |c: &Color32| lk.fx.gradient.is_none() && c.a() < 255;
        if let Some(bg) = lk.background.filter(clear) {
            if oval {
                painter.add(egui::Shape::ellipse_filled(r.center(), r.size() / 2.0, bg));
            } else if o.kind != LINE {
                painter.rect_filled(r, lk.corners(r), bg);
            }
        }
        for it in boxes {
            paint(painter, &it.clip, &it.shape, &[]);
        }
        lk.paint_inner_shadow(painter, r, oval);
        if !matches!(o.kind, LINE | OVAL) && lk.even_border().is_none() {
            lk.paint_borders(painter, r);
        }
    }
    for it in texts {
        paint(painter, &it.clip, &it.shape, &fonts);
    }
}

/// §2.6: the text box, bounds − border − padding.
pub fn text_box(lk: &Look, kind: u64, r: Rect) -> Rect {
    let st = style(lk, kind);
    let bw = st.border.map_or(0.0, |b| b.width) as f32;
    Rect::from_min_max(
        r.min + Vec2::new(bw + st.pad_left as f32, bw + st.pad_top as f32),
        r.max - Vec2::new(bw + st.pad_right as f32, bw + st.pad_bottom as f32),
    )
}

/// The height an edit box drawn with `lk` needs for one whole line: its
/// line box between the borders and the padding (32 points in FileMaker's
/// default theme, Arial 16 in 7 / 6, LAY-13 §2.1).
pub fn one_line_height(lk: &Look) -> f64 {
    let size = f64::from(lk.font_size.max(4.0));
    let f = font(lk);
    let (asc, desc) = TrueType::parse(&f.data).map_or((0.8, 0.2), |t| {
        let k = 1.0 / f64::from(t.units);
        (f64::from(t.ascent) * k, -f64::from(t.descent) * k)
    });
    let r = Rect::from_min_size(Pos2::ZERO, Vec2::splat(100.0));
    let inset = f64::from(100.0 - text_box(lk, 1, r).height());
    (inset + pdf::line_box(asc * size, desc * size).0).ceil()
}

/// The height text object `o` needs to show all of `text`, `w` points
/// wide. FileMaker 26: a line box for each line, and 1 point above and
/// below (Helvetica Neue: 17 at 12 points, 31 at 24, 116 for two lines at
/// 48). [`render`]'s lines may be further apart than that.
pub fn text_height(o: &LayoutObject, lk: &Look, w: f64, text: &str) -> f64 {
    let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(w as f32, 1e5));
    let items = render(o, lk, r, Some(text)).0;
    let lines = items.iter().filter(|i| matches!(i.shape, Shape::Block(_)));
    let n = lines.count().max(1) as f64;
    let st = with_line(style(lk, o.kind), lk);
    let inset = st.pad_top + st.pad_bottom + 2.0 * st.border.map_or(0.0, |b| b.width);
    let line = one_line_height(lk) - inset;
    let apart = line.max(st.leading * st.size);
    (inset + (n - 1.0) * apart + line).ceil()
}

/// How far apart single-spaced lines in `lk`'s font are.
pub fn line_height(lk: &Look) -> f64 {
    let size = f64::from(lk.font_size.max(4.0));
    line(lk.family.as_deref(), lk.bold, lk.italic, size).map_or(pdf::LEADING * size, |l| l.height())
}

/// Words of a text with their family list, size and faces
/// ([`fmp12::layouts::face`]).
pub struct Words<'a> {
    pub text: &'a str,
    pub family: Option<String>,
    pub size: f32,
    pub faces: u16,
}

impl Words<'_> {
    /// Whether they are bold, and italic.
    fn style(&self) -> (bool, bool) {
        use fmp12::layouts::face::{BOLD, ITALIC};
        (self.faces & BOLD != 0, self.faces & ITALIC != 0)
    }

    /// The space between their letters that makes them as wide as FileMaker
    /// draws them condensed or extended: 90 % or 110 % of the width.
    pub fn apart(&self) -> f32 {
        let wider = if self.faces & pdf::FACE_CONDENSED != 0 {
            -0.1
        } else if self.faces & pdf::FACE_EXTENDED != 0 {
            0.1
        } else {
            return 0.0;
        };
        let (bold, italic) = self.style();
        let own = face(self.family.as_deref(), bold, italic);
        let text = self.text.replace('\t', "");
        let all =
            TrueType::parse(&own.data).map_or(0.0, |t| t.width(&text, f64::from(self.size)) as f32);
        wider * all / text.chars().count().max(1) as f32
    }
}

/// `words` as the printed page takes them, each piece in a face that has its
/// characters, and the faces.
fn runs_of(words: &[Words<'_>]) -> (Vec<pdf::Run>, Vec<Arc<Font>>) {
    let mut fonts: Vec<Arc<Font>> = Vec::new();
    let mut runs = Vec::new();
    for w in words {
        let (bold, italic) = w.style();
        let own = face(w.family.as_deref(), bold, italic);
        let tt = TrueType::parse(&own.data);
        let has = |c| tt.as_ref().is_none_or(|t| t.glyph(c) != 0);
        for (other, text) in print::fonts::pieces(w.text, has, bold, italic) {
            let f = other.map_or_else(|| own.clone(), |f| face(Some(&f), bold, italic));
            let known = fonts.iter().position(|u| Arc::ptr_eq(u, &f));
            let font = known.unwrap_or_else(|| {
                fonts.push(f);
                fonts.len() - 1
            });
            runs.push(pdf::Run {
                face: w.faces,
                ..pdf::Run::new(&text, font, f64::from(w.size))
            });
        }
    }
    (runs, fonts)
}

/// How wide a character of a run is on the printed page.
fn advance<'a>(fonts: &'a [Arc<Font>]) -> impl Fn(&pdf::Run, char) -> f64 + 'a {
    let faces: Vec<_> = fonts.iter().map(|f| TrueType::parse(&f.data)).collect();
    move |r, c| {
        let tt = faces.get(r.font).and_then(Option::as_ref);
        tt.map_or(0.0, |tt| pdf::run_advance(tt, r, c))
    }
}

/// How many characters each line of a text in several styles has, broken in
/// `width` points where [`render`] breaks a plain one. (Control characters
/// other than a tab are not drawn, and not counted.)
pub fn broken(words: &[Words<'_>], width: f32) -> Vec<usize> {
    let (runs, fonts) = runs_of(words);
    let block = pdf::TextBlock {
        bounds: Bounds {
            top: 0.0,
            left: 0.0,
            bottom: 0.0,
            right: f64::from(width),
        },
        runs,
        align: Align::Left,
        wrap: true,
    };
    let lines = pdf::wrap_runs_split(&block, advance(&fonts), true);
    lines.iter().map(Vec::len).collect()
}

/// Where the tabs of a line of `words` lead, in points from its start: to
/// the stops of the printed page.
pub fn stops(words: &[Words<'_>]) -> Vec<f32> {
    if !words.iter().any(|w| w.text.contains('\t')) {
        return Vec::new();
    }
    let (runs, fonts) = runs_of(words);
    run_stops(&runs, &fonts)
}

/// [`stops`] of a line of `runs`.
fn run_stops(runs: &[pdf::Run], fonts: &[Arc<Font>]) -> Vec<f32> {
    if !runs.iter().any(|r| r.text.contains('\t')) {
        return Vec::new();
    }
    let advance = advance(fonts);
    let mut w = 0.0;
    let mut stops = Vec::new();
    for r in runs {
        for c in r.text.chars() {
            w = pdf::line_end(w, c, advance(r, c));
            if c == '\t' {
                stops.push(w as f32);
            }
        }
    }
    stops
}

/// The galley of the line `job` where its tabs lead to `stops`. egui makes a
/// tab as wide as four spaces.
pub fn tabbed(ctx: &egui::Context, job: egui::text::LayoutJob, stops: &[f32]) -> Arc<egui::Galley> {
    use egui::text::LayoutJob;
    let lay = |job: LayoutJob| ctx.fonts_mut(|f| f.layout_job(job));
    if stops.is_empty() {
        return lay(job);
    }
    let mut line = LayoutJob {
        text: String::new(),
        sections: Vec::new(),
        ..job.clone()
    };
    let mut stops = stops.iter();
    // How much further than egui puts it the next piece starts.
    let mut more = 0.0;
    for s in &job.sections {
        more += s.leading_space;
        let text = job.text.get(s.byte_range.start.0..s.byte_range.end.0);
        for piece in text.unwrap_or_default().split_inclusive('\t') {
            let words = piece.trim_end_matches('\t');
            if !words.is_empty() {
                line.append(words, std::mem::take(&mut more), s.format.clone());
            }
            if words.len() < piece.len() {
                line.append("\t", std::mem::take(&mut more), s.format.clone());
                let here = lay(line.clone()).rows.first().map_or(0.0, |r| r.size.x);
                more = stops.next().map_or(0.0, |stop| stop - here);
            }
        }
    }
    let mut g = Arc::unwrap_or_clone(lay(line));
    for row in &mut g.rows {
        let row = Arc::make_mut(&mut row.row);
        row.size.x += more;
        // A click finds the gap, and the insertion point goes to its end.
        let mut next = row.size.x;
        for glyph in row.glyphs.iter_mut().rev() {
            if glyph.chr == '\t' {
                glyph.advance_width = next - glyph.pos.x;
            }
            next = glyph.pos.x;
        }
    }
    g.rect.max.x += more;
    Arc::new(g)
}

/// A piece of a text in one style, for [`marked`].
pub struct Piece {
    /// How many characters it has.
    pub letters: usize,
    /// Its style bits, [`pdf::FACE_UNDERLINE`] and the others.
    pub faces: u16,
    /// The size it is given and the one it is drawn in, in points.
    pub size: (f32, f32),
    /// Its font's ascent, descent and line gap, em.
    pub hhea: [f64; 3],
    pub ink: Color32,
    /// What is behind it if it has [`pdf::FACE_HIGHLIGHT`].
    pub behind: Color32,
}

/// The ascent, descent and line gap of a font, em.
pub fn font_hhea(family: Option<&str>, bold: bool, italic: bool) -> [f64; 3] {
    face(family, bold, italic).hhea
}

/// `galley`, a text of these `pieces`, with the lines under and through them
/// and the color behind them where the printed page has them ([`pdf::marks`],
/// [`pdf::behind`]). egui's own underline is at the foot of the line, where
/// the edge of a low field cuts it off. `zoom`: how much larger the galley is
/// than the text.
pub fn marked(galley: Arc<egui::Galley>, pieces: &[Piece], zoom: f32) -> Arc<egui::Galley> {
    const MARKS: u16 = pdf::FACE_UNDERLINE
        | pdf::FACE_WORD_UNDERLINE
        | pdf::FACE_DOUBLE_UNDERLINE
        | pdf::FACE_STRIKE
        | pdf::FACE_HIGHLIGHT;
    if pieces.iter().all(|p| p.faces & MARKS == 0) {
        return galley;
    }
    let mut g = Arc::unwrap_or_clone(galley);
    let pixels = f64::from(g.pixels_per_point);
    let mut each = (pieces.iter()).flat_map(|p| std::iter::repeat_n(p, p.letters));
    for placed in &mut g.rows {
        let row = Arc::make_mut(&mut placed.row);
        let own: Vec<_> = each.by_ref().take(row.glyphs.len()).collect();
        if placed.ends_with_newline {
            each.next();
        }
        let (colors, lines) = marks_in(row, &own, pixels, pixels * f64::from(zoom));
        let v = &mut row.visuals;
        for &(rect, color) in &colors {
            // Behind the letters, as egui does it for a selection.
            v.mesh.add_colored_rect(rect, color);
            if let Some(over) = v.mesh.indices.get_mut(v.glyph_index_start..) {
                over.rotate_right(6);
            }
            v.glyph_index_start += 6;
        }
        for &(rect, ink) in &lines {
            v.mesh.add_colored_rect(rect, ink);
        }
        for (rect, _) in colors.iter().chain(&lines) {
            v.mesh_bounds |= *rect;
            g.mesh_bounds |= rect.translate(placed.pos.to_vec2());
        }
    }
    Arc::new(g)
}

/// Rectangles to fill.
type Fills = Vec<(Rect, Color32)>;

/// The colors behind the letters of `row` and the lines under and through
/// them, on whole pixels. `own`: the piece each letter is of. There are
/// `pixels` for a point of the row, and `scale` for a point of the text.
fn marks_in(
    row: &egui::epaint::text::Row,
    own: &[&Piece],
    pixels: f64,
    scale: f64,
) -> (Fills, Fills) {
    let (mut colors, mut lines) = (Vec::new(), Vec::new());
    let tall = (row.glyphs.iter()).max_by(|a, b| a.font_ascent.total_cmp(&b.font_ascent));
    let Some(base) = tall.map(|g| f64::from(g.pos.y) * pixels) else {
        return (colors, lines);
    };
    let line = pdf::hhea_line(own.iter().map(|p| (p.hhea, f64::from(p.size.0))));
    // Each letter with where it begins and ends.
    let ends =
        (row.glyphs.iter().skip(1).map(|g| g.pos.x)).chain(row.glyphs.last().map(|g| g.max_x()));
    let mut left: Vec<_> = row.glyphs.iter().zip(ends).collect();
    // On macOS, the spaces at a line's end have no line and no color.
    while pdf::MAC && left.pop_if(|(g, _)| g.chr == ' ').is_some() {}
    let mut left = &left[..];
    let fill = |from: f32, to: f32, top: f64, bottom: f64| {
        let x = |x: f32| (f64::from(x) * pixels).round();
        let at = |x: f64, y: f64| egui::pos2((x / pixels) as f32, (y / pixels) as f32);
        Rect::from_min_max(at(x(from), top), at(x(to), bottom))
    };
    for same in own.chunk_by(|a, b| std::ptr::eq(*a, *b)) {
        let letters;
        (letters, left) = left.split_at(same.len().min(left.len()));
        let (Some(p), Some((first, _)), Some((_, end))) =
            (same.first(), letters.first(), letters.last())
        else {
            break;
        };
        let size = (f64::from(p.size.0), f64::from(p.size.1));
        if p.faces & pdf::FACE_HIGHLIGHT != 0 {
            let (up, down) = pdf::behind(size.0, p.hhea, &line);
            let (top, bottom) = (base - up * scale, base + down * scale);
            let rect = fill(first.pos.x, *end, top.round(), bottom.round());
            colors.push((rect, p.behind));
        }
        let low = (f64::from(first.pos.y) * pixels - base) / scale;
        for m in pdf::marks(p.faces, size, low, p.hhea[0]) {
            let thick = (m.thick * scale).round().max(1.0);
            let top = on_pixels(base + m.down * scale, thick);
            // A tab has none. On macOS, each word of a word underline has its
            // own; elsewhere one line ends with the last word.
            let gap = |c: char| c == '\t' || (m.words && pdf::MAC && c == ' ');
            for words in letters.split(|(g, _)| gap(g.chr)) {
                let end = words.iter().rfind(|(g, _)| !m.words || g.chr != ' ');
                if let (Some((first, _)), Some((_, end))) = (words.first(), end) {
                    lines.push((fill(first.pos.x, *end, top, top + thick), p.ink));
                }
            }
        }
    }
    (colors, lines)
}

/// The pixel at which a line `thick` pixels thick begins that is to have its
/// middle at `middle`: on macOS, where FileMaker Pro 26.0.1 begins it on a
/// screen with one pixel per point.
/// 🔸 Elsewhere at the nearest one.
fn on_pixels(middle: f64, thick: f64) -> f64 {
    // (Places come as f32: 14.9999999 is 15.)
    let middle = (middle * 64.0).round() / 64.0;
    if !pdf::MAC {
        (middle - thick / 2.0).round()
    } else if thick % 2.0 == 0.0 {
        middle.ceil() - thick / 2.0
    } else {
        middle.floor() - (thick + 1.0) / 2.0
    }
}

/// What [`marked`] added to a row: the colors behind its letters, then the
/// lines.
#[cfg(test)]
pub fn marks_of(row: &egui::epaint::text::Row) -> Vec<(Rect, Color32)> {
    let v = &row.visuals;
    let own = v.mesh.vertices.get(v.glyph_vertex_range.end..);
    (own.unwrap_or_default().chunks(4))
        .map(|c| {
            let corners: Vec<_> = c.iter().map(|v| v.pos).collect();
            (Rect::from_points(&corners), c[0].color)
        })
        .collect()
}

/// The width of `text` on one line in `lk`'s font.
pub fn one_line_width(lk: &Look, text: &str) -> f64 {
    let size = f64::from(lk.font_size.max(4.0));
    TrueType::parse(&font(lk).data).map_or(0.0, |t| t.width(text, size))
}

/// Where a one-line editor for `o` goes: across the text box, on the line
/// box of the first line LAY-08 draws for `text` (an empty text as one
/// line), so that the editor's text sits where the painted text was.
pub fn edit_rect(o: &LayoutObject, lk: &Look, r: Rect, text: &str) -> Rect {
    edit_place(o, lk, r, text).0
}

/// [`edit_rect`], and whether LAY-08 breaks `text` into several lines.
pub fn edit_place(o: &LayoutObject, lk: &Look, r: Rect, text: &str) -> (Rect, bool) {
    let tb = text_box(lk, o.kind, r);
    let shown = if text.is_empty() { "X" } else { text };
    let (items, fonts) = render(o, lk, r, Some(shown));
    let mut blocks = items.iter().filter_map(|it| match &it.shape {
        Shape::Block(b) => Some(b),
        _ => None,
    });
    let Some(b) = blocks.next() else {
        return (tb, false);
    };
    // A line below the box is left out.
    let drawn: usize = b.runs.iter().map(|r| r.text.chars().count()).sum();
    let several = blocks.next().is_some()
        || text.contains(['\r', '\n'])
        || drawn < text.chars().filter(|c| !c.is_control()).count();
    // The block's top is the line box's top + its half-leading.
    let size = f64::from(lk.font_size.max(4.0));
    let pitch = pdf::LEADING * size;
    let (asc, desc) = TrueType::parse(&fonts[0].data).map_or((0.8 * size, -0.2 * size), |t| {
        let k = size / f64::from(t.units);
        (f64::from(t.ascent) * k, f64::from(t.descent) * k)
    });
    let top = b.bounds.top - (pitch - (asc - desc)) / 2.0;
    let line = Rect::from_min_max(
        egui::pos2(tb.left(), top as f32),
        egui::pos2(tb.right(), (top + pitch) as f32),
    );
    (line, several)
}

/// The lines [`draw`] draws of `text`, and those below the box, in the case
/// they were typed in, as an editor shows them. An empty text is one line.
pub fn lines(o: &LayoutObject, lk: &Look, r: Rect, text: &str) -> Vec<Line> {
    let mut lk = Look {
        faces: lk.faces & !CASES,
        ..lk.clone()
    };
    if text.is_empty() {
        let mut one = lines_in(o, &lk, r, "X");
        one.iter_mut().for_each(|l| l.at = 0..0);
        return one;
    }
    let fit = lines_in(o, &lk, r, text);
    if fit.last().is_none_or(|l| l.at.end == text.len()) {
        return fit;
    }
    // Lines that do not all fit start at the top.
    lk.valign = 0;
    lines_in(o, &lk, r.with_max_y(r.bottom() + 1e6), text)
}

fn lines_in(o: &LayoutObject, lk: &Look, r: Rect, text: &str) -> Vec<Line> {
    let (items, fonts) = render(o, lk, r, Some(text));
    let mut rest = text.char_indices().peekable();
    // (Control characters other than a tab are not drawn.)
    let shown = |c: char| c == '\t' || !c.is_control();
    let mut lines = Vec::new();
    for it in &items {
        let Shape::Block(b) = &it.shape else { continue };
        let start = rest.peek().map_or(text.len(), |c| c.0);
        let mut drawn: usize = b.runs.iter().map(|r| r.text.chars().count()).sum();
        while let Some(&(_, c)) = rest.peek() {
            if matches!(c, '\r' | '\n') || (drawn == 0 && shown(c)) {
                break;
            }
            drawn -= usize::from(shown(c));
            rest.next();
        }
        let end = rest.peek().map_or(text.len(), |c| c.0);
        let room = rect(&b.bounds);
        lines.push(Line {
            at: start..end,
            ends: rest.next_if(|c| matches!(c.1, '\r' | '\n')).is_some(),
            baseline: room.top() + ascent(b, &fonts) as f32,
            room,
        });
    }
    lines
}

/// How far below the top of `b` its first baseline is.
fn ascent(b: &pdf::TextBlock, fonts: &[Arc<Font>]) -> f64 {
    let of = |run: &pdf::Run| fonts.get(run.font).map_or(0.8, |f| f.hhea[0]) * run.size;
    b.runs.iter().map(of).fold(0.0, f64::max)
}

/// Puts `ed` at exactly `at`: egui's theme otherwise makes a text edit at
/// least `interact_size.y` (20 pt) high, taller than a 12 pt line box. A
/// click anywhere in the field's box `field` is one on the editor `id`.
pub fn put_editor(
    ui: &mut egui::Ui,
    (id, field): (egui::Id, Rect),
    at: Rect,
    ed: egui::TextEdit<'_>,
) -> egui::Response {
    // Not a Tab stop, nor a control of its own to a screen reader.
    let hit = ui.interact(field, id.with("box"), egui::Sense::CLICK);
    let h = ui.spacing().interact_size.y;
    ui.spacing_mut().interact_size.y = 0.0;
    let resp = ui.put(at, ed);
    ui.spacing_mut().interact_size.y = h;
    if hit.clicked() {
        resp.request_focus();
    }
    resp.union(hit)
}

/// Paints one shape of a display list or of a printed page, clipped to
/// `clip`.
pub fn paint(painter: &egui::Painter, clip: &Bounds, shape: &Shape, fonts: &[Arc<Font>]) {
    let mut clip = rect(clip);
    // A horizontal or vertical line's clip has no area: its stroke's.
    if let Shape::Path {
        geometry: Geometry::Line,
        stroke: Some(s),
        ..
    } = shape
    {
        clip = clip.expand(s.width as f32);
    }
    let p = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
    match shape {
        Shape::Fill { bounds, rgb } => {
            p.rect_filled(rect(bounds), 0.0, color(*rgb));
        }
        Shape::Text {
            bounds,
            text,
            font,
            size,
            rgb,
        } => {
            let family = fonts
                .get(*font)
                .map_or(FontFamily::Proportional, |f| f.family.clone());
            p.text(
                rect(bounds).min,
                egui::Align2::LEFT_TOP,
                text.replace('\r', "\n"),
                egui::FontId::new(*size as f32, family),
                color(*rgb),
            );
        }
        Shape::Path {
            bounds,
            geometry,
            fill,
            stroke,
            dash,
        } => path(&p, rect(bounds), *geometry, *fill, *stroke, *dash),
        Shape::Block(b) => block(&p, b, fonts),
        Shape::Image { bounds, data } => {
            crate::container::picture(&p, rect(bounds), data, false);
        }
        Shape::Picture { bounds, data } => {
            crate::container::picture(&p, rect(bounds), data, true);
        }
        Shape::ChartImage {
            bounds,
            width,
            height,
            rgba,
        } => {
            let id = egui::Id::NULL.with(("basecraft-chart-image", rgba));
            let tex = p
                .ctx()
                .data(|d| d.get_temp::<egui::TextureHandle>(id))
                .unwrap_or_else(|| {
                    let img = egui::ColorImage::from_rgba_unmultiplied(
                        [*width as usize, *height as usize],
                        rgba,
                    );
                    let t = p
                        .ctx()
                        .load_texture("chart", img, egui::TextureOptions::LINEAR);
                    p.ctx().data_mut(|d| d.insert_temp(id, t.clone()));
                    t
                });
            let r = rect(bounds);
            let img = Rect::from_min_size(
                r.min,
                Vec2::new(*width as f32, *height as f32) / pdf::CHART_PX_PER_PT as f32,
            );
            let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
            p.image(tex.id(), img, uv, Color32::WHITE);
        }
        Shape::Icon {
            bounds,
            size,
            paths,
        } => {
            let k = (*size / pdf::ICON_VIEW) as f32;
            let at = rect(bounds).center() - Vec2::splat(*size as f32 / 2.0);
            let pt = |x: f64, y: f64| at + Vec2::new(x as f32, y as f32) * k;
            let paths: Vec<_> = (paths.iter()).map(|ip| (ip, subpaths(ip, pt))).collect();
            // What egui cannot fill, as pixels.
            let fan = |(ip, subs): &(&pdf::IconPath, Vec<(Vec<Pos2>, bool)>)| {
                ip.fill.is_none() || matches!(&subs[..], [(pts, _)] if is_fan(pts))
            };
            if !paths.iter().all(fan) {
                let r = Rect::from_min_size(at, Vec2::splat(*size as f32));
                let paths: Vec<_> = paths.into_iter().map(|p| p.0.clone()).collect();
                return crate::svg::paint_paths(&p, r, &paths);
            }
            for (ip, subs) in paths {
                for (pts, closed) in subs {
                    if let Some(f) = ip.fill {
                        p.add(egui::Shape::convex_polygon(
                            pts.clone(),
                            color(f),
                            Stroke::NONE,
                        ));
                    }
                    if let Some(s) = ip.stroke {
                        let st = Stroke::new(s.width as f32 * k, color(s.rgb));
                        p.add(if closed {
                            egui::Shape::closed_line(pts, st)
                        } else {
                            egui::Shape::line(pts, st)
                        });
                    }
                }
            }
        }
        Shape::Faded { alpha, shape } => {
            let mut p = painter.clone();
            p.multiply_opacity(*alpha as f32);
            paint(&p, shape.bounds(), shape, fonts);
        }
        Shape::Rotated {
            bounds,
            tenths,
            shapes,
        } => {
            // What shows is known once turned.
            let _turn = Turn::by(painter, *tenths, rect(bounds));
            let mut p = painter.clone();
            p.set_clip_rect(Rect::EVERYTHING);
            for sh in shapes {
                paint(&p, sh.bounds(), sh, fonts);
            }
        }
    }
}

/// A path's subpaths, each point through `pt`, curves flattened, and
/// whether each is closed.
fn subpaths(ip: &pdf::IconPath, pt: impl Fn(f64, f64) -> Pos2) -> Vec<(Vec<Pos2>, bool)> {
    let mut subs: Vec<(Vec<Pos2>, bool)> = vec![];
    for s in &ip.segs {
        if let Seg::Move(x, y) = *s {
            subs.push((vec![pt(x, y)], false));
            continue;
        }
        let Some((pts, closed)) = subs.last_mut() else {
            continue;
        };
        match *s {
            Seg::Line(x, y) => pts.push(pt(x, y)),
            Seg::Curve(x1, y1, x2, y2, x, y) => {
                let from = pts[pts.len() - 1];
                let c = egui::epaint::CubicBezierShape::from_points_stroke(
                    [from, pt(x1, y1), pt(x2, y2), pt(x, y)],
                    false,
                    Color32::TRANSPARENT,
                    Stroke::NONE,
                );
                pts.extend(c.flatten(Some(0.1)).into_iter().skip(1));
            }
            Seg::Move(..) | Seg::Close => *closed = true,
        }
    }
    subs
}

/// Whether triangles from the first point fill the polygon `pts`, as egui
/// fills one: a convex one, or one of a chart (a slice from its centre).
fn is_fan(pts: &[Pos2]) -> bool {
    let sides = pts.windows(2).skip(1).map(|w| {
        let (a, b) = (w[0] - pts[0], w[1] - pts[0]);
        a.x * b.y - a.y * b.x
    });
    let (low, high) = sides.fold((0.0, 0.0), |(l, h), s| (f32::min(l, s), f32::max(h, s)));
    low > -1e-2 || high < 1e-2
}

/// Where `painter`'s layer is at, for [`since`].
pub fn mark(painter: &egui::Painter) -> usize {
    (painter.ctx()).graphics(|g| g.get(painter.layer_id()).map_or(0, |l| l.next_idx().0))
}

/// `f` on every shape added to `painter`'s layer since `from` ([`mark`]).
pub fn since(
    painter: &egui::Painter,
    from: usize,
    mut f: impl FnMut(&mut egui::epaint::ClippedShape),
) {
    painter.ctx().graphics_mut(|g| {
        let list = g.entry(painter.layer_id());
        for i in from..list.next_idx().0 {
            list.mutate_shape(egui::layers::ShapeIdx(i), &mut f);
        }
    });
}

/// LAY-06 v1.7 §2.5: an object drawn rotated. While the guard lives, the
/// object is painted in its unrotated rectangle; when it is dropped,
/// every shape painted since (text included) is turned about the centre.
pub struct Turn {
    painter: egui::Painter,
    from: usize,
    centre: Pos2,
    /// What the object shows of itself, before the turn.
    clip: Rect,
    tenths: u64,
}

impl Turn {
    /// For object `o` whose stored (rotated) rectangle is at `r`: the
    /// rectangle to paint it in, and the guard (`None` when unrotated,
    /// 🔸 or turned by another angle than a quarter's).
    pub fn start(painter: &egui::Painter, o: &LayoutObject, r: Rect) -> (Rect, Option<Turn>) {
        let tenths = fmstore::themes::style_rotation(&o.style_raw);
        if fmstore::layouts::clockwise_quarters(tenths).unwrap_or(0) == 0 {
            return (r, None);
        }
        let frame = rect(&bounds(r).unrotated(tenths));
        let clip = frame.expand(1.0);
        let mut turn = Self::by(painter, tenths, r);
        turn.clip = clip;
        (frame, Some(turn))
    }

    /// The guard of a turn of `tenths` of a degree about `r`'s centre. Texts
    /// turn by any angle, the rest by quarters.
    fn by(painter: &egui::Painter, tenths: u64, r: Rect) -> Turn {
        Turn {
            painter: painter.clone(),
            from: mark(painter),
            centre: r.center(),
            clip: Rect::EVERYTHING,
            tenths,
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        use egui::epaint::Shape as S;
        let (cos, sin) = pdf::turn(self.tenths);
        let (cos, sin) = (cos as f32, sin as f32);
        let c = self.centre;
        let pt = |p: Pos2| {
            let d = p - c;
            c + Vec2::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos)
        };
        let rc = |r: Rect| {
            let corners = [r.min, r.right_top(), r.max, r.left_bottom()];
            Rect::from_points(&corners.map(pt))
        };
        // Clockwise, as egui's angles: y is down.
        let angle = sin.atan2(cos);
        fn turn(s: &mut S, pt: &dyn Fn(Pos2) -> Pos2, rc: &dyn Fn(Rect) -> Rect, angle: f32) {
            match s {
                S::Vec(v) => v.iter_mut().for_each(|s| turn(s, pt, rc, angle)),
                S::Circle(c) => c.center = pt(c.center),
                S::Ellipse(e) => {
                    e.center = pt(e.center);
                    if angle.sin().abs() > 0.5 {
                        e.radius = Vec2::new(e.radius.y, e.radius.x);
                    }
                }
                S::LineSegment { points, .. } => points.iter_mut().for_each(|p| *p = pt(*p)),
                S::Path(p) => p.points.iter_mut().for_each(|p| *p = pt(*p)),
                S::Rect(r) => r.rect = rc(r.rect),
                S::Text(t) => {
                    t.pos = pt(t.pos);
                    t.angle += angle;
                }
                S::Mesh(m) => std::sync::Arc::make_mut(m)
                    .vertices
                    .iter_mut()
                    .for_each(|v| v.pos = pt(v.pos)),
                S::QuadraticBezier(b) => b.points.iter_mut().for_each(|p| *p = pt(*p)),
                S::CubicBezier(b) => b.points.iter_mut().for_each(|p| *p = pt(*p)),
                S::Callback(cb) => cb.rect = rc(cb.rect),
                _ => {}
            }
        }
        // A clip inside the object turns with it; the panel's stays.
        let outer = self.painter.clip_rect();
        since(&self.painter, self.from, |cs| {
            cs.clip_rect = rc(cs.clip_rect.intersect(self.clip)).intersect(outer);
            turn(&mut cs.shape, &pt, &rc, angle);
        });
    }
}

/// §2.8.3: the border inside the bounds, the fill inside the border.
fn path(
    p: &egui::Painter,
    r: Rect,
    geometry: Geometry,
    fill: Option<[f64; 3]>,
    stroke: Option<pdf::Stroke>,
    dash: Dash,
) {
    let w = stroke.map_or(0.0, |s| s.width as f32);
    let st = stroke.map_or(Stroke::NONE, |s| Stroke::new(w, color(s.rgb)));
    let dashed = |pts: &[Pos2]| {
        let (on, off) = match dash {
            Dash::Dashed => (3.027_374 * w, 3.027_374 * w),
            _ => (w, w),
        };
        p.extend(egui::Shape::dashed_line(pts, st, on, off));
    };
    match geometry {
        Geometry::Line => {
            let pts = [r.left_top(), r.right_bottom()];
            match dash {
                Dash::Solid => {
                    p.line_segment(pts, st);
                }
                _ => dashed(&pts),
            }
        }
        Geometry::Ellipse => {
            let c = r.center();
            if let Some(f) = fill {
                let rad = (r.size() / 2.0 - Vec2::splat(w)).max(Vec2::ZERO);
                p.add(egui::Shape::ellipse_filled(c, rad, color(f)));
            }
            if w > 0.0 {
                let rad = (r.size() / 2.0 - Vec2::splat(w / 2.0)).max(Vec2::ZERO);
                p.add(egui::Shape::ellipse_stroke(c, rad, st));
            }
        }
        Geometry::Rect { .. } | Geometry::Round(_) => {
            let rs = match geometry {
                Geometry::Round(rs) => rs,
                Geometry::Rect { radius } => [radius; 4],
                _ => [0.0; 4],
            };
            let rs = pdf::reduced_radii(f64::from(r.width()), f64::from(r.height()), rs);
            // Top-right, bottom-right, bottom-left, top-left.
            let corners = |less: f32| {
                let c = |v: f64| (v as f32 - less).clamp(0.0, 255.0) as u8;
                egui::CornerRadius {
                    nw: c(rs[3]),
                    ne: c(rs[0]),
                    sw: c(rs[2]),
                    se: c(rs[1]),
                }
            };
            let rad = corners(0.0);
            if let Some(f) = fill {
                let inner = r.shrink(w);
                p.rect_filled(inner, corners(w), color(f));
            }
            if w > 0.0 {
                match dash {
                    Dash::Solid => {
                        p.rect_stroke(r, rad, st, StrokeKind::Inside);
                    }
                    // ponytail: dashed borders square their corners.
                    _ => {
                        let i = r.shrink(w / 2.0);
                        let pts = [
                            i.left_top(),
                            i.right_top(),
                            i.right_bottom(),
                            i.left_bottom(),
                            i.left_top(),
                        ];
                        dashed(&pts);
                    }
                }
            }
        }
    }
}

/// §2.8.4–2.8.5: the runs from the block's top-left corner, the first
/// line's baseline at the top + their largest ascent, aligned across the
/// block (less a line's last spaces). Laid out at the size it has on the
/// screen, sharp whatever the zoom.
fn block(p: &egui::Painter, b: &pdf::TextBlock, fonts: &[Arc<Font>]) {
    use egui::text::{LayoutJob, TextFormat};
    let z = crate::phone::zoom(p);
    let mut job = LayoutJob::default();
    let mut pieces = Vec::new();
    let mut fake_bold = false;
    for (i, run) in b.runs.iter().enumerate() {
        let f = fonts.get(run.font);
        fake_bold |= f.is_some_and(|f| f.fake_bold);
        let on = |bit: u16| run.face & bit != 0;
        let c = color(run.rgb);
        let size = run.size as f32 * z;
        let script = on(pdf::FACE_SUPERSCRIPT | pdf::FACE_SUBSCRIPT);
        let drawn = if script { size * 0.6 } else { size };
        let mut fmt = TextFormat {
            font_id: egui::FontId::new(
                drawn,
                f.map_or(FontFamily::Proportional, |f| f.family.clone()),
            ),
            color: c,
            italics: f.is_some_and(|f| f.fake_italic),
            valign: if on(pdf::FACE_SUPERSCRIPT) {
                egui::Align::Min
            } else {
                egui::Align::BOTTOM
            },
            ..Default::default()
        };
        let mut text = run.text.replace('\r', "\n");
        if i + 1 == b.runs.len() && !b.wrap && b.align != Align::Left {
            text.truncate(text.trim_end_matches(' ').len());
        }
        // 90 % and 110 % of the width, by the space between the letters.
        let wider = if on(pdf::FACE_CONDENSED) {
            -0.1
        } else if on(pdf::FACE_EXTENDED) {
            0.1
        } else {
            0.0
        };
        if wider != 0.0 {
            let w = |c| p.ctx().fonts_mut(|f| f.glyph_width(&fmt.font_id, c));
            let letters = || text.chars().filter(|c| *c != '\t');
            let all: f32 = letters().map(w).sum();
            fmt.extra_letter_spacing = wider * all / letters().count().max(1) as f32;
        }
        pieces.push(Piece {
            letters: text.chars().count(),
            faces: run.face,
            size: (size / z, drawn / z),
            hhea: f.map_or([0.8, 0.2, 0.0], |f| f.hhea),
            ink: c,
            behind: color(run.highlight),
        });
        job.append(&text, 0.0, fmt);
    }
    let r = rect(&b.bounds);
    let halign = match b.align {
        Align::Left => egui::Align::LEFT,
        Align::Center => egui::Align::Center,
        Align::Right => egui::Align::RIGHT,
    };
    if b.wrap {
        job.wrap.max_width = r.width() * z;
        job.halign = halign;
    }
    let stops: Vec<_> = (run_stops(&b.runs, fonts).iter())
        .map(|stop| stop * z)
        .collect();
    let galley = tabbed(p.ctx(), job, &stops);
    let shape = |galley| {
        let mut text = egui::epaint::TextShape::new(Pos2::ZERO, galley, Color32::BLACK);
        if z != 1.0 {
            text.transform(egui::emath::TSTransform::from_scaling(1.0 / z));
        }
        text
    };
    let mut text = shape(marked(galley.clone(), &pieces, z));
    let across = text.galley.rect;
    let first_base = galley
        .rows
        .first()
        .and_then(|row| row.row.glyphs.first().map(|g| row.pos.y + g.pos.y))
        .unwrap_or(0.0);
    let asc = ascent(b, fonts);
    let x = match halign {
        egui::Align::Min => r.left() - across.min.x,
        egui::Align::Center => r.center().x - across.center().x,
        egui::Align::Max => r.right() - across.max.x,
    };
    text.pos = egui::pos2(x, r.top() + asc as f32 - first_base / z);
    let again = fake_bold.then(|| {
        let mut again = shape(galley);
        again.pos = text.pos + Vec2::new(0.6, 0.0);
        again
    });
    p.add(text);
    p.extend(again.map(egui::Shape::from));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2 % black fill stays see-through on a rectangle.
    #[test]
    fn translucent_fill_drawn() {
        let bg = Color32::from_black_alpha(5);
        let lk = Look {
            background: Some(bg),
            ..Look::default()
        };
        let o = LayoutObject {
            kind: fmstore::layouts::OBJ_RECTANGLE,
            ..Default::default()
        };
        let r = Rect::from_min_size(Pos2::ZERO, Vec2::new(50.0, 20.0));
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            draw(ui.painter(), &o, &lk, r, None, true);
        });
        out.textures_delta.clear();
        let fills: Vec<Color32> = (out.shapes.iter())
            .filter_map(|s| match &s.shape {
                egui::Shape::Rect(x) if x.rect == r => Some(x.fill),
                _ => None,
            })
            .filter(|c| c.a() > 0)
            .collect();
        assert_eq!(fills, [bg]);
    }

    /// §2.6: the text box is the bounds less the border and the padding;
    /// the box is one rectangle with the border inside the bounds.
    #[test]
    fn text_box_and_box() {
        let lk = Look {
            borders: [(2.0, Color32::RED); 4],
            background: Some(Color32::WHITE),
            padding: [3.0, 6.0, 2.0, 6.0],
            ..Look::default()
        };
        let r = Rect::from_min_size(egui::pos2(10.0, 20.0), Vec2::new(100.0, 30.0));
        let tb = text_box(&lk, 1, r);
        assert_eq!(tb.min, egui::pos2(18.0, 25.0));
        assert_eq!(tb.max, egui::pos2(102.0, 46.0));
        let o = LayoutObject {
            kind: 1,
            ..Default::default()
        };
        let (items, _) = render(&o, &lk, r, Some("Hello"));
        let Shape::Path { bounds, stroke, .. } = &items[0].shape else {
            panic!("no box first")
        };
        assert_eq!(rect(bounds), r);
        assert_eq!(stroke.map(|s| s.width), Some(2.0));
        let Shape::Block(b) = &items[1].shape else {
            panic!("no text")
        };
        assert_eq!(b.runs[0].text, "Hello");
        assert_eq!(b.bounds.left as f32, tb.left());
    }

    /// PRN-02 v1.9 §2.1a, F35: Browse mode places the value and the
    /// placeholder as the PDF does. A 160 × 60 field inset 9 / 7 / 9 / 6,
    /// Arial 16 pt: baseline at field top + 22 (top), + 36 (centre),
    /// bottom − 10 (bottom); ink from 10–11 points after the left edge.
    /// Within a point for our metrics (the half-leading model gives 22.5 at
    /// the top); another face where Arial is missing is within a point too, or
    /// in its own line on Windows ([`line`]: with Arial's 15 + 4, as above).
    #[test]
    fn f35_browse_places_text_as_the_pdf() {
        let (x, y) = (50.0, 100.0);
        let r = Rect::from_min_size(egui::pos2(x, y), Vec2::new(160.0, 60.0));
        let o = LayoutObject {
            kind: 5,
            ..Default::default()
        };
        let place = |valign: u8, s: &str, color: Color32| {
            let lk = Look {
                font_size: 16.0,
                family: Some("arial,sans-serif".into()),
                padding: [7.0, 9.0, 6.0, 9.0],
                valign,
                color,
                ..Look::default()
            };
            let (items, fonts) = render(&o, &lk, r, Some(s));
            let tt = TrueType::parse(&fonts[0].data).unwrap();
            let b = items
                .iter()
                .find_map(|it| match &it.shape {
                    Shape::Block(b) => Some(b.clone()),
                    _ => None,
                })
                .unwrap();
            let base = fmstore::render::baseline(&b, std::slice::from_ref(&tt));
            let ink = fmstore::render::text_ink(&tt, &b.runs[0], b.bounds.left, base).unwrap();
            (base - f64::from(r.top()), ink.left - f64::from(r.left()))
        };
        let own = line(Some("arial,sans-serif"), false, false, 16.0);
        let (up, high) = match own.filter(|_| cfg!(windows)) {
            Some(own) => (own.ascent, own.height()),
            None => (15.0, 19.0),
        };
        let middle = (7.0 + up + (47.0 - high) / 2.0).round();
        for (valign, want) in [(0, 7.0 + up), (1, middle), (2, 54.0 - high + up)] {
            let (value, ink) = place(valign, "PHX", Color32::from_gray(0x28));
            let (ph, _) = place(valign, "PB", Color32::from_gray(0xCC));
            assert!((value - want).abs() <= 1.0, "F35 valign {valign}: {value}");
            assert_eq!(value, ph, "F35: placeholder on the value's rows");
            assert!((9.5..=11.5).contains(&ink), "F35 ink left {ink}");
        }
    }

    /// A box's radii longer than half of it, a picture of other proportions
    /// than its object, and characters the font lacks, as the PDF draws
    /// them.
    #[test]
    fn round_boxes_pictures_and_other_fonts() {
        let r = Rect::from_min_size(egui::pos2(10.0, 10.0), Vec2::new(40.0, 20.0));
        let lk = Look {
            radius: 100.0,
            radii: [100.0; 4],
            background: Some(Color32::RED),
            ..Look::default()
        };
        assert_eq!(lk.corners(r), egui::CornerRadius::same(10));
        let mut png = std::io::Cursor::new(Vec::new());
        image::RgbaImage::from_pixel(8, 8, image::Rgba([9, 9, 9, 255]))
            .write_to(&mut png, image::ImageFormat::Png)
            .unwrap();
        let o = LayoutObject {
            kind: 2,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            draw(ui.painter(), &o, &lk, r, None, true);
            crate::container::picture(ui.painter(), r, png.get_ref(), true);
        });
        out.textures_delta.clear();
        let boxes: Vec<_> = (out.shapes.iter())
            .filter_map(|s| match &s.shape {
                egui::Shape::Rect(x) => Some(x.clone()),
                _ => None,
            })
            .collect();
        assert!(
            boxes
                .iter()
                .any(|x| x.rect == r && x.corner_radius == egui::CornerRadius::same(10))
        );
        let square = Rect::from_center_size(r.center(), Vec2::splat(20.0));
        let picture = out.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::Mesh(m) => Some(m.calc_bounds()),
            _ => None,
        });
        assert_eq!(picture, Some(square));

        // (The fonts given: `render` finds the installed ones only with the
        // app's font provider, a global other tests must not see.)
        let kana = '\u{3042}';
        let file = |family: &str| {
            let face = print::fonts::find(family, false, false)?;
            Some(print::fonts::pdf_font(&face, false, false)?.1)
        };
        let Some(files) = print::fonts::covering(kana, false, false)
            .and_then(|other| Some([file("arial,sans-serif")?, file(&other)?]))
        else {
            return;
        };
        let fonts = files.each_ref().map(|f| TrueType::parse(f).unwrap());
        if fonts[0].glyph(kana) != 0 {
            return;
        }
        let wide = Rect::from_min_size(r.min, Vec2::new(300.0, 30.0));
        let items = render_layout(
            &[Object::new(2, 1, bounds(wide))],
            &|_, _| Some(format!("a{kana}b")),
            0,
            &|_| vec![],
            &fonts,
            &|_| style(&lk, 2),
        );
        let Some(Shape::Block(b)) = items.last().map(|i| &i.shape) else {
            panic!("no text")
        };
        let texts: Vec<&str> = b.runs.iter().map(|r| r.text.as_str()).collect();
        assert_eq!(texts, ["a", "\u{3042}", "b"]);
        for run in &b.runs {
            let tt = &fonts[run.font];
            assert!(run.text.chars().all(|c| tt.glyph(c) != 0));
        }
    }
}
