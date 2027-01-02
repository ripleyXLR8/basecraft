//! Resolves FileMaker theme styles into what egui needs to paint an object.

use std::sync::Arc;

use eframe::egui::emath::GuiRounding as _;
use eframe::egui::text::LayoutJob;
use eframe::egui::{self, Color32, CornerRadius, Pos2, Rect, Stroke, StrokeKind, Vec2};
use fmp12::layouts::CharStyle;
use fmp12::theme::{INNER_BORDER, NORMAL, ObjectStyle, PropsExt, SELF, TEXT, Theme, Value, prop};
use fmstore::pdf::Line;

use crate::display::{Piece, Words};
use crate::lines::Part;

/// The styles that change the case of a text.
pub const CASES: u16 = {
    use fmp12::layouts::face::{LOWERCASE, SMALL_CAPS, UPPERCASE};
    UPPERCASE | LOWERCASE | SMALL_CAPS
};

/// The height of a single line, per point of size.
const LEADING: f64 = 1.2;

/// Paint attributes of one layout object (or part, or layout background).
#[derive(Debug, Clone)]
pub struct Look {
    pub background: Option<Color32>,
    /// The gradient, shadows, border styles, underline, case and line
    /// pitch, as print draws them too.
    pub fx: print::look::Effects,
    /// Border width and colour per side: top, right, bottom, left.
    pub borders: [(f32, Color32); 4],
    /// Borders of the `.inner_border` element, drawn inside those (fields
    /// of layouts converted from older versions have theirs there).
    pub inner_borders: [(f32, Color32); 4],
    /// The top-right corner's radius ([`Look::radii`]' first).
    pub radius: f32,
    /// LAY-14 §2.2: each corner's radius, properties 32–35: top-right,
    /// bottom-right, bottom-left, top-left (35 = top-left as observed;
    /// 🔸 the others in FileMaker's XML order).
    pub radii: [f32; 4],
    pub color: Color32,
    pub font_size: f32,
    /// 0 left, 1 centre, 2 right.
    pub align: u8,
    /// 0 top, 1 centre, 2 bottom.
    pub valign: u8,
    /// Padding: top, right, bottom, left.
    pub padding: [f32; 4],
    /// What stays free inside the edge without a border
    /// ([`print::look::least_inset`]).
    pub least: f32,
    /// Bold text (`font-weight: bold`).
    pub bold: bool,
    /// `font-style: italic`.
    pub italic: bool,
    /// The style's other faces ([`print::look::text_faces`]).
    // ponytail: not drawn in a field while it is typed in.
    pub faces: u16,
    /// Line spacing, in lines ([`print::look::line_spacing`]).
    pub spacing: f32,
    /// The same in points, where the style gives points.
    pub pitch: Option<f32>,
    /// Font family list from the font catalog, e.g. "arial,sans-serif"
    /// (`None`: egui's font).
    pub family: Option<String>,
    /// The file's font catalog, for the fonts of styled-text runs.
    pub fonts: std::sync::Arc<std::collections::BTreeMap<u32, String>>,
    /// The faces they name.
    pub font_faces: std::sync::Arc<std::collections::BTreeMap<u32, String>>,
    /// `-fm-icon-color` of the `.icon` element (buttons' icons); `None`:
    /// the text colour.
    pub icon_color: Option<Color32>,
    /// Where a checkbox's or radio button's box and text stand
    /// ([`print::look::item`]).
    pub item: Option<(f32, f32)>,
    /// Navigation dot size of a slide control (`.dot` width, points).
    pub dot: f32,
    /// LAY-04 v1.2 §2.6: the text colour of the placeholder state (18),
    /// when a style rule sets one.
    pub placeholder: Option<Color32>,
}

impl Default for Look {
    fn default() -> Self {
        Look {
            background: None,
            fx: Default::default(),
            borders: [(0.0, Color32::TRANSPARENT); 4],
            inner_borders: [(0.0, Color32::TRANSPARENT); 4],
            radius: 0.0,
            radii: [0.0; 4],
            color: Color32::BLACK,
            font_size: 12.0,
            align: 0,
            valign: 1,
            // LAY-08 §2.6: the inspector's default.
            padding: print::look::PADDING,
            least: 0.0,
            bold: false,
            italic: false,
            faces: 0,
            spacing: 1.0,
            pitch: None,
            family: None,
            fonts: Default::default(),
            font_faces: Default::default(),
            icon_color: None,
            item: None,
            dot: 9.0,
            placeholder: None,
        }
    }
}

pub(crate) fn color(c: fmp12::theme::Rgba) -> Color32 {
    let u = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgba_unmultiplied(u(c.r), u(c.g), u(c.b), u(c.a))
}

/// Effective look of an object style under `theme`, in the normal state.
pub fn resolve(theme: Option<&Theme>, style: &ObjectStyle) -> Look {
    resolve_in(theme, style, NORMAL)
}

/// LAY-04 v1.2 §2.6: the states the app draws (hover, pressed, focus;
/// the placeholder's colour is [`Look::placeholder`]).
pub const HOVER: u32 = fmstore::themes::STATE_HOVER as u32;
pub const PRESSED: u32 = fmstore::themes::STATE_PRESSED as u32;
pub const FOCUS: u32 = fmstore::themes::STATE_FOCUS as u32;
pub const PLACEHOLDER: u32 = fmstore::themes::STATE_PLACEHOLDER as u32;

/// Whether `state` changes how `style` looks under `theme`, by a rule of
/// any layer (the theme's default, the named style, the object's own).
pub fn state_differs(theme: Option<&Theme>, style: &ObjectStyle, state: u32) -> bool {
    theme.is_some_and(|th| {
        [SELF, TEXT, INNER_BORDER, fmp12::theme::ICON]
            .into_iter()
            .any(|e| th.resolve(style, e, state) != th.resolve(style, e, NORMAL))
    })
}

/// Whether the object's own overrides have a rule for `state`.
pub fn has_state(style: &ObjectStyle, state: u32) -> bool {
    style
        .local
        .iter()
        .any(|((_, s), p)| *s == state && !p.is_empty())
}

/// [`resolve`] in `state` (each layer's normal rule, then its `state`
/// rule).
pub fn resolve_in(theme: Option<&Theme>, style: &ObjectStyle, state: u32) -> Look {
    resolve_box(theme, style, SELF, state)
}

/// The look of row `n` of a portal ([`fmp12::theme::portal_row`]), its box
/// only.
pub fn portal_row(
    theme: Option<&Theme>,
    style: &ObjectStyle,
    n: usize,
    active: bool,
) -> Option<Look> {
    let e = fmp12::theme::portal_row(theme?, style, n, active)?;
    Some(resolve_box(theme, style, e, NORMAL))
}

/// [`resolve_in`] with `element` as the box; another than `.self` has no
/// `.inner_border` nor `.text` of its own.
fn resolve_box(theme: Option<&Theme>, style: &ObjectStyle, element: u32, state: u32) -> Look {
    let own = Look {
        padding: print::look::default_padding(style.object_type),
        least: print::look::least_inset(style.object_type),
        ..Look::default()
    };
    let Some(th) = theme else {
        return own;
    };
    let p = th.resolve(style, element, state);
    let part = |e| match element {
        SELF => th.resolve(style, e, state),
        _ => fmp12::theme::Props::new(),
    };
    let inner = part(INNER_BORDER);
    let mut l = Look {
        icon_color: th
            .resolve(style, fmp12::theme::ICON, state)
            .color(prop::ICON_COLOR)
            .map(color),
        ..own
    };
    if let Some(d) = th
        .resolve(style, fmp12::theme::DOT, NORMAL)
        .length(prop::WIDTH)
    {
        l.dot = d.pt(12.0, 0.0) as f32;
    }
    let font_size = p.length(prop::FONT_SIZE).map_or(12.0, |x| x.pt(12.0, 12.0));
    l.font_size = font_size as f32;
    l.item = print::look::item(th, style, font_size);
    l.background = p
        .color(prop::BACKGROUND_COLOR)
        .map(color)
        .filter(|c| c.a() > 0);
    for i in 0..4u32 {
        let side = |p: &fmp12::theme::Props| {
            // Border style 1 = none.
            let none = p.enum_value(prop::BORDER_STYLE + i) == Some(1);
            let w = p
                .length(prop::BORDER_WIDTH + i)
                .map_or(0.0, |x| x.pt(font_size, 0.0) as f32);
            let c = p
                .color(prop::BORDER_COLOR + i)
                .map_or(Color32::TRANSPARENT, color);
            if none { (0.0, c) } else { (w, c) }
        };
        l.borders[i as usize] = side(&p);
        l.inner_borders[i as usize] = side(&inner);
    }
    // Corner radii are (horizontal, vertical) pairs.
    // A corner without its own takes the first's (as before LAY-14).
    let corner = |i| match p.get(&(prop::BORDER_RADIUS + i)) {
        Some(Value::Pair(x, _) | Value::Length(x)) => Some(x.pt(font_size, 0.0) as f32),
        _ => None,
    };
    l.radius = corner(0).unwrap_or(0.0);
    l.radii = [0, 1, 2, 3].map(|i| corner(i).unwrap_or(l.radius));
    // Text colour may live on the `.text` element or on `.self`; the
    // object's own (local) colour wins over the theme's.
    let text = part(TEXT);
    l.padding = print::look::text_room(style.object_type, &inner, &text, font_size);
    l.fx = print::look::Effects::of(&p, &inner, font_size);
    let local = |e| {
        let get = |s| style.local.get(&(e, s)).and_then(|p| p.color(prop::COLOR));
        get(state).or_else(|| get(NORMAL))
    };
    if let Some(c) = local(TEXT)
        .or_else(|| local(SELF))
        .or_else(|| text.color(prop::COLOR))
        .or_else(|| p.color(prop::COLOR))
        .filter(|c| c.a > 0.0)
    {
        l.color = color(c);
    }
    l.align = match p.enum_value(prop::TEXT_ALIGN) {
        Some(2) => 1,
        Some(3) => 2,
        _ => 0,
    };
    l.bold = [&p, &text]
        .iter()
        .any(|x| x.enum_value(prop::FONT_WEIGHT) == Some(2));
    l.italic = [&p, &text]
        .iter()
        .any(|x| x.enum_value(prop::FONT_STYLE) == Some(2));
    l.faces = print::look::text_faces(&p, &text);
    l.fx.highlight = print::look::highlight(&p, &text).unwrap_or(print::look::YELLOW);
    l.spacing = print::look::line_spacing(&p, &text, font_size, LEADING);
    l.pitch = print::look::line_pitch(&p, &text);
    l.family = print::look::text_family(th, &p, &text);
    l.fonts = th.fonts.clone();
    l.font_faces = th.faces.clone();
    l.valign = p
        .enum_value(prop::VERTICAL_ALIGN)
        .map_or(print::look::default_valign(style.object_type), |v| {
            v.clamp(0, 2) as u8
        });
    if state == NORMAL && has_state(style, PLACEHOLDER) {
        l.placeholder = Some(resolve_in(theme, style, PLACEHOLDER).color);
    }
    l
}

impl Look {
    /// [`Look::radii`] as egui's corners of the box `r`.
    pub fn corners(&self, r: Rect) -> CornerRadius {
        corner_radius(r, self.radii)
    }

    pub fn font(&self) -> egui::FontId {
        egui::FontId::new(self.font_size.max(6.0), self.face().0)
    }

    /// The egui family of the object's font, and whether its bold and
    /// italic are faked ([`crate::fonts::family`]).
    fn face(&self) -> (egui::FontFamily, bool, bool) {
        crate::fonts::family(self.family.as_deref(), self.bold, self.italic)
    }

    /// Paints shadows, background and borders.
    pub fn paint_box(&self, painter: &egui::Painter, r: Rect) {
        self.paint_under(painter, r, false);
        if let Some(bg) = self.background.filter(|_| self.fx.gradient.is_none()) {
            painter.rect_filled(r, self.corners(r), bg);
        }
        self.paint_inner_shadow(painter, r, false);
        self.paint_borders(painter, r);
    }

    /// What is under the box's fill: its outer shadow, its gradient (the
    /// fill is then not drawn).
    pub fn paint_under(&self, painter: &egui::Painter, r: Rect, oval: bool) {
        if let Some(s) = &self.fx.shadows[0] {
            raster(painter, r, self.radii, oval, Paint::Shadow(s));
        }
        if let Some(g) = &self.fx.gradient {
            if let Some(bg) = self.background {
                // Seen through a gradient's clear stops.
                if oval {
                    painter.add(egui::Shape::ellipse_filled(r.center(), r.size() / 2.0, bg));
                } else {
                    painter.rect_filled(r, self.corners(r), bg);
                }
            }
            raster(painter, r, self.radii, oval, Paint::Gradient(g));
        }
    }

    /// The inner shadow, inside the borders.
    pub fn paint_inner_shadow(&self, painter: &egui::Painter, r: Rect, oval: bool) {
        if let Some(s) = &self.fx.shadows[1] {
            let [t, ri, b, le] = self.borders.map(|s| s.0);
            let inner = Rect::from_min_max(r.min + Vec2::new(le, t), r.max - Vec2::new(ri, b));
            let less = t.min(ri).min(b).min(le);
            let radii = self.radii.map(|v| (v - less).max(0.0));
            raster(painter, inner, radii, oval, Paint::Shadow(s));
        }
    }

    /// The borders of `.self`, then `.inner_border`'s inside them.
    pub fn paint_borders(&self, painter: &egui::Painter, r: Rect) {
        stroke_sides(painter, r, self.radii, self.borders, self.fx.lines);
        let [t, ri, b, le] = self.borders.map(|s| s.0);
        let inner = Rect::from_min_max(r.min + Vec2::new(le, t), r.max - Vec2::new(ri, b));
        stroke_sides(painter, inner, self.radii, self.inner_borders, [5; 4]);
    }

    /// A layout part's borders, as printed: not those that would cover all
    /// of it.
    pub fn paint_part_borders(&self, painter: &egui::Painter, r: Rect) {
        let [t, _, b, _] = self.insets();
        if t + b < r.height() {
            self.paint_borders(painter, r);
        }
    }

    /// The borders' widths: top, right, bottom, left (LAY-08 §2.6: drawn
    /// inside the bounds, the content inside them).
    pub fn insets(&self) -> [f32; 4] {
        let drawn = |s: (f32, Color32)| if s.1.a() > 0 { s.0 } else { 0.0 };
        [0, 1, 2, 3].map(|i| drawn(self.borders[i]) + drawn(self.inner_borders[i]))
    }

    /// The one border drawn alike on the four sides, in a solid line.
    pub fn even_border(&self) -> Option<(f32, Color32)> {
        let one = self.borders[0];
        let drawn = |s: &(f32, Color32)| s.0 > 0.0 && s.1.a() > 0;
        (drawn(&one)
            && self.borders.iter().all(|s| *s == one)
            && !self.fx.lines.iter().any(|l| special(*l))
            && !self.inner_borders.iter().any(drawn))
        .then_some(one)
    }

    /// Frameless single-line editor styled like the field.
    pub fn edit<'a>(&self, s: &'a mut dyn egui::TextBuffer) -> egui::TextEdit<'a> {
        let h = [egui::Align::Min, egui::Align::Center, egui::Align::Max][self.align as usize];
        egui::TextEdit::singleline(s)
            .frame(egui::Frame::NONE)
            // The padding is the field's own (`content_rect`).
            .margin(egui::Margin::ZERO)
            .font(self.font())
            .text_color(self.color)
            .align(egui::Align2([h, egui::Align::Center]))
    }

    /// How far below `line` the next one is ([`print::look::Look::apart`]).
    pub fn apart(&self, line: &Line) -> f64 {
        let spaced = line.height() * f64::from(self.spacing);
        self.pitch.map_or(spaced, f64::from)
    }

    /// The text box: the bounds less the borders and the padding (LAY-08
    /// §2.6), as [`crate::display::text_box`].
    pub fn content_rect(&self, r: Rect) -> Rect {
        let inset = self.insets();
        let [t, ri, b, le] = [0, 1, 2, 3].map(|i| self.padding[i] + inset[i].max(self.least));
        Rect::from_min_max(r.min + Vec2::new(le, t), r.max - Vec2::new(ri, b))
    }

    /// Paints text aligned inside the content area.
    pub fn paint_text(&self, painter: &egui::Painter, r: Rect, text: &str) {
        self.paint_text_in(painter, r, r, text);
    }

    /// The label of a button, broken between words to the content width.
    pub fn paint_label(&self, painter: &egui::Painter, r: Rect, text: &str) {
        let none = (&[][..], &[][..]);
        self.paint_runs_in(painter, (r, r), text, none, true, str::to_string);
    }

    /// A field's name in Layout mode, clipped to `clip`, its text box, as
    /// its value in Browse mode (PRN-02 F31, F32).
    pub fn paint_name(&self, painter: &egui::Painter, r: Rect, clip: Rect, name: &str) {
        let clip = painter.clip_rect().intersect(clip);
        self.paint_text_in(painter, r, clip, name);
    }

    /// Where the dotted line under a field's name `name` starts (APP-13
    /// v1.5 §2.7).
    pub fn name_line(&self, painter: &egui::Painter, r: Rect, name: &str) -> Pos2 {
        let c = self.content_rect(r);
        let g = painter.layout_no_wrap(name.to_string(), self.font(), self.color);
        let (w, half) = (g.size().x, g.size().y / 2.0);
        let x = [c.left(), c.center().x - w / 2.0, c.right() - w][self.align as usize];
        let middle = [c.top() + half, c.center().y, c.bottom() - half][self.valign as usize];
        let y = (middle + self.font_size * 0.42).round() + 0.5;
        egui::pos2(x.max(c.left()), y)
    }

    /// No face but bold and italic, single line spacing.
    fn simple(&self) -> bool {
        self.faces == 0 && self.spacing == 1.0 && self.pitch.is_none()
    }

    /// [`Self::paint_text`] clipped to `clip`.
    fn paint_text_in(&self, painter: &egui::Painter, r: Rect, clip: Rect, text: &str) {
        if !self.simple() || text.contains('\t') {
            let none = (&[][..], &[][..]);
            return self.paint_runs_in(painter, (r, clip), text, none, false, str::to_string);
        }
        let c = self.content_rect(r);
        let x = [c.left(), c.center().x, c.right()][self.align as usize];
        let y = [c.top(), c.center().y, c.bottom()][self.valign as usize];
        let anchor = egui::Align2([
            [egui::Align::Min, egui::Align::Center, egui::Align::Max][self.align as usize],
            [egui::Align::Min, egui::Align::Center, egui::Align::Max][self.valign as usize],
        ]);
        let (_, fake_bold, fake_italic) = self.face();
        let (family, size) = (self.family.as_deref(), f64::from(self.font_size.max(4.0)));
        let line = crate::display::line(family, self.bold, self.italic, size);
        let mut job = egui::text::LayoutJob::simple(
            text.replace('\r', "\n"),
            self.font(),
            self.color,
            f32::INFINITY,
        );
        if let Some(s) = job.sections.first_mut() {
            s.format.italics = fake_italic;
        }
        job.halign = anchor.x();
        let made: Vec<_> = line
            .map(|l| (text.chars().count(), l))
            .into_iter()
            .collect();
        let (galley, _) = self.placed(painter.layout_job(job), &made);
        let mut at = anchor.anchor_size(egui::pos2(x, y), galley.size());
        // Text of several lines that does not fit starts at the top (P09;
        // LAY-08 §2.3: the first line of a field shows).
        if galley.rows.len() > 1 && galley.size().y > c.height() {
            at = at.translate(Vec2::new(0.0, c.top() - at.top()));
        }
        let pos = at.min - galley.rect.min.to_vec2();
        let p = painter.with_clip_rect(clip);
        // A font without a bold face: bold text is drawn twice.
        if fake_bold {
            p.galley(pos + Vec2::new(0.6, 0.0), galley.clone(), self.color);
        }
        p.galley(pos, galley, self.color);
    }

    /// Paints a text object's text with its style runs and paragraph
    /// alignment (FORMAT.md §10), each piece of stored text passed through
    /// `f` (merge fields resolved, or spelled by name in Layout mode).
    pub fn paint_styled(
        &self,
        painter: &egui::Painter,
        r: Rect,
        o: &fmp12::layouts::LayoutObject,
        f: impl Fn(&str) -> String,
    ) {
        // LAY-09 v1.7 §2.5 (P09): in Browse (and Layout) mode a one-line
        // text read from a file runs out of the box across. FileMaker Pro
        // 26.0.1 cuts every text's lines at the text box's bottom.
        let across = match o.wraps() {
            Some(false) => r.width() + 1e4,
            _ => 0.0,
        };
        let clip = r
            .expand2(Vec2::new(across, 0.0))
            .with_max_y(self.content_rect(r).bottom());
        // A text read with bit `02` or `08` wraps inside the content width;
        // without a stored 7.1, one line per paragraph as before.
        let text = o.text.as_deref().unwrap_or("");
        let runs = (o.char_runs(), o.paragraph_aligns());
        let wrap = o.wraps() == Some(true);
        self.paint_runs_in(painter, (r, clip), text, (&runs.0, &runs.1), wrap, f);
    }

    /// APP-11: a styled field value drawn with its runs (only the
    /// attributes its masks set; [`fmp12::layouts::value_char_runs`]), on
    /// the lines a plain one has (LAY-08 §2.3, §2.6): broken to the text
    /// box, clipped to it across and at its bottom.
    pub fn paint_value(&self, painter: &egui::Painter, r: Rect, s: &engine::Styled) {
        let runs = fmp12::layouts::value_char_runs(s);
        let aligns = fmp12::layouts::value_paragraph_aligns(s);
        let clip = self.content_rect(r).with_min_y(r.top() + self.insets()[0]);
        self.paint_runs_in(
            painter,
            (r, clip.intersect(painter.clip_rect())),
            &s.text,
            (&runs, &aligns),
            true,
            str::to_string,
        );
    }

    /// APP-11: the field editor's layouter for a styled value: its runs
    /// fitted to the text being typed, with no case change (the cursor
    /// counts the characters typed).
    pub fn value_layouter(
        &self,
        st: engine::Styled,
    ) -> impl FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley> + use<>
    {
        let h = [egui::Align::Min, egui::Align::Center, egui::Align::Max][self.align as usize];
        let lk = self.uncased();
        move |ui, buf, _| {
            let text = buf.as_str();
            let st = st.fit(text).unwrap_or_else(|| engine::Styled::plain(text));
            let runs = uncased_runs(&st);
            let pieces: Vec<(String, CharStyle)> = fmp12::layouts::styled_pieces(text, &runs)
                .into_iter()
                .map(|(p, c)| (p.to_string(), c))
                .collect();
            let (mut job, _, made, marks) = lk.styled_job(&pieces);
            job.halign = h;
            job.keep_trailing_whitespace = true;
            let galley = ui.fonts_mut(|f| f.layout_job(job));
            lk.placed(crate::display::marked(galley, &marks, 1.0), &made)
                .0
        }
    }

    /// This look with no case change.
    fn uncased(&self) -> Look {
        Look {
            faces: self.faces & !CASES,
            ..self.clone()
        }
    }

    /// The lines of a styled value where [`Self::paint_value`] draws them,
    /// for an editor of several lines: with no case change, as in
    /// [`Self::value_layouter`].
    pub fn value_parts(&self, ctx: &egui::Context, r: Rect, st: &engine::Styled) -> Vec<Part> {
        let runs = uncased_runs(st);
        let aligns = fmp12::layouts::value_paragraph_aligns(st);
        self.uncased()
            .laid(ctx, r, &st.text, (&runs, &aligns), true, str::to_string)
            .into_iter()
            .map(|(part, _)| part)
            .collect()
    }

    /// [`Self::paint_styled`] for `text` with character runs and
    /// paragraph alignments (a text object's or a field value's).
    fn paint_runs_in(
        &self,
        painter: &egui::Painter,
        (r, clip): (Rect, Rect),
        text: &str,
        (runs, aligns): (&[(usize, CharStyle)], &[u8]),
        wrap: bool,
        f: impl Fn(&str) -> String,
    ) {
        let plain = runs.is_empty() && aligns.iter().all(|a| *a == 0) && self.simple();
        // egui leaves the last spaces of an aligned line out.
        let ends = |line: &str| self.align != 0 && line.ends_with(' ');
        let own = text.contains('\t') || text.split(['\r', '\n']).any(ends);
        if plain && !wrap && !own {
            let text = fmp12::layouts::filled(text, f);
            return self.paint_text_in(painter, r, clip, &text);
        }
        let p = painter.with_clip_rect(clip);
        for (part, bold) in self.laid(painter.ctx(), r, text, (runs, aligns), wrap, f) {
            p.galley(part.pos, part.galley, self.color);
            // Fonts without a bold face: bold pieces are drawn twice.
            p.galley(part.pos + Vec2::new(0.6, 0.0), bold, self.color);
        }
    }

    /// The lines [`Self::paint_runs_in`] draws, each with a copy where only
    /// its pieces in a font without a bold face are visible.
    fn laid(
        &self,
        ctx: &egui::Context,
        r: Rect,
        text: &str,
        (runs, aligns): (&[(usize, CharStyle)], &[u8]),
        wrap: bool,
        f: impl Fn(&str) -> String,
    ) -> Vec<(Part, Arc<egui::Galley>)> {
        let c = self.content_rect(r);
        // How much higher the last line is than its spacing makes it.
        let mut more = 0.0;
        let mut parts = Vec::new();
        for (i, words) in fmp12::layouts::filled_lines(text, runs, f) {
            // FileMaker: 1 left, 2 centre, 3 right, 4 full (drawn left).
            let align = match aligns.get(i).copied().unwrap_or(0) {
                0 => self.align,
                2 => 1,
                3 => 2,
                _ => 0,
            };
            let mut lines = vec![self.cased(words)];
            if wrap {
                lines = lines
                    .iter()
                    .flat_map(|l| self.broken(l, c.width()))
                    .collect();
            }
            for line in &lines {
                let stops = crate::display::stops(&self.words(line));
                let lay = |job| crate::display::tabbed(ctx, job, &stops);
                let (job, bold, made, marks) = self.styled_job(line);
                let (bold, _) = self.placed(lay(bold), &made);
                let galley;
                (galley, more) = self.placed(crate::display::marked(lay(job), &marks, 1.0), &made);
                // Where a text is broken, a line's last spaces do not count.
                let w = match wrap {
                    true => words_width(&galley),
                    false => galley.size().x,
                };
                let x = [c.left(), c.center().x - w / 2.0, c.right() - w][align as usize];
                let part = Part {
                    galley,
                    pos: egui::pos2(x, 0.0),
                    align,
                    ends: false,
                };
                parts.push((part, bold));
            }
            if let Some((last, _)) = parts.last_mut() {
                last.ends = true;
            }
        }
        if let Some((last, _)) = parts.last_mut() {
            last.ends = false;
        }
        let height = more + (parts.iter()).map(|p| p.0.galley.size().y).sum::<f32>();
        let mut y = match self.valign {
            0 => c.top(),
            _ if (wrap || parts.len() > 1) && height > c.height() => c.top(),
            1 => c.center().y - height / 2.0,
            _ => c.bottom() - height,
        };
        for (part, _) in &mut parts {
            part.pos.y = y;
            y += part.galley.size().y;
        }
        parts
    }

    /// `words` in the case they are drawn in.
    fn cased(&self, mut words: Vec<(String, CharStyle)>) -> Vec<(String, CharStyle)> {
        for (s, st) in &mut words {
            *s = print::look::cased(s, self.type_of(st).2);
        }
        words
    }

    /// Where the tabs of a plain line lead ([`crate::display::stops`]).
    pub fn stops(&self, line: &str) -> Vec<f32> {
        crate::display::stops(&self.words(&[(line.to_string(), CharStyle::default())]))
    }

    /// The family list, size and faces of words in style `st`.
    fn type_of(&self, st: &CharStyle) -> (Option<String>, f32, u16) {
        use fmp12::layouts::face;
        let own = |id| print::look::family(&self.fonts, &self.font_faces, i64::from(id));
        let family = (st.font.and_then(own)).or_else(|| self.family.clone());
        let size = st.size.map_or(self.font_size, f32::from).max(4.0);
        let faces = st.faces(
            self.faces
                | if self.bold { face::BOLD } else { 0 }
                | if self.italic { face::ITALIC } else { 0 },
        );
        (family, size, faces)
    }

    /// `words` for the functions that measure them.
    fn words<'a>(&self, words: &'a [(String, CharStyle)]) -> Vec<Words<'a>> {
        let typed = |(text, st): &'a (String, CharStyle)| {
            let (family, size, faces) = self.type_of(st);
            Words {
                text,
                family,
                size,
                faces,
            }
        };
        words.iter().map(typed).collect()
    }

    /// The words of a paragraph, cut into the lines of a box `width` points
    /// wide, where those of a plain text are ([`crate::display::broken`]).
    fn broken(&self, words: &[(String, CharStyle)], width: f32) -> Vec<Vec<(String, CharStyle)>> {
        let mut lengths = crate::display::broken(&self.words(words), width).into_iter();
        let mut left = lengths.next().unwrap_or(0);
        let mut lines = Vec::new();
        let mut line = Vec::new();
        for (s, st) in words {
            let mut from = 0;
            for (i, c) in s.char_indices() {
                if c.is_control() && c != '\t' {
                    continue;
                }
                if left == 0
                    && let Some(next) = lengths.next()
                {
                    left = next;
                    line.push((s[from..i].to_string(), *st));
                    lines.push(std::mem::take(&mut line));
                    from = i;
                }
                left = left.saturating_sub(1);
            }
            line.push((s[from..].to_string(), *st));
        }
        lines.push(line);
        lines
    }

    /// `galley` with the lines FileMaker makes of it, where they are known:
    /// `made` says of how many characters each is. A line is as far from the
    /// next as [`Self::apart`] says, with its letters at the top of that room;
    /// egui puts them in the middle. Also how much higher the last line is on
    /// its own than its spacing makes it.
    fn placed(
        &self,
        galley: Arc<egui::Galley>,
        made: &[(usize, Line)],
    ) -> (Arc<egui::Galley>, f32) {
        let Some(&(_, last)) = made.last() else {
            return (galley, 0.0);
        };
        let mut g = Arc::unwrap_or_clone(galley);
        let mut lines = (made.iter()).flat_map(|&(n, line)| std::iter::repeat_n(line, n));
        let pixels = g.pixels_per_point;
        let (mut top, mut more) = (0.0, 0.0);
        g.mesh_bounds = Rect::NOTHING;
        for row in &mut g.rows {
            let line = lines.by_ref().take(row.glyphs.len()).reduce(Line::with);
            let end = row.ends_with_newline.then(|| lines.next()).flatten();
            let line = line.or(end).unwrap_or(last);
            let apart = self.apart(&line);
            let tall = (row.glyphs.iter()).max_by(|a, b| a.font_ascent.total_cmp(&b.font_ascent));
            let up = tall.map_or(0.0, |g| line.ascent as f32 - g.pos.y);
            row.pos.y = (top as f32 + up).round_to_pixels(pixels);
            g.mesh_bounds |= row.visuals.mesh_bounds.translate(row.pos.to_vec2());
            top += apart;
            more = (line.height() - apart).max(0.0);
        }
        g.rect.max.y = top as f32;
        (Arc::new(g), more as f32)
    }

    /// The layout job of one paragraph, a copy where only its pieces in a
    /// font without a bold face are visible, and what [`Self::placed`] and
    /// [`crate::display::marked`] want.
    fn styled_job(
        &self,
        pieces: &[(String, CharStyle)],
    ) -> (LayoutJob, LayoutJob, Vec<(usize, Line)>, Vec<Piece>) {
        use fmp12::layouts::face;
        let mut job = LayoutJob::default();
        let mut bold = LayoutJob::default();
        let mut made = Vec::new();
        let mut marks = Vec::new();
        for (s, st) in pieces {
            let (family, size, f) = self.type_of(st);
            let on = |bit: u16| f & bit != 0;
            let faces = (on(face::BOLD), on(face::ITALIC));
            let known = crate::display::line(family.as_deref(), faces.0, faces.1, f64::from(size));
            let pitch = known.map_or(size * LEADING as f32 * self.spacing, |l| {
                self.apart(&l) as f32
            });
            let script = on(face::SUPERSCRIPT) || on(face::SUBSCRIPT);
            let words = Words {
                text: s,
                size: if script { size * 0.6 } else { size },
                family,
                faces: f,
            };
            let apart = words.apart();
            let (family, fake_bold, fake_italic) =
                crate::fonts::family(words.family.as_deref(), faces.0, faces.1);
            let color = st.color.map_or(self.color, |[r, g, b, a]| {
                Color32::from_rgba_unmultiplied(r, g, b, a)
            });
            let [r, g, b, a] = match st.over & face::HIGHLIGHT {
                0 => self.fx.highlight,
                _ => print::look::YELLOW,
            };
            marks.push(Piece {
                letters: s.chars().count(),
                faces: f,
                size: (size, words.size),
                hhea: crate::display::font_hhea(words.family.as_deref(), faces.0, faces.1),
                ink: color,
                behind: self::color(fmp12::theme::Rgba { r, g, b, a }),
            });
            let mut fmt = egui::TextFormat {
                font_id: egui::FontId::new(words.size, family),
                extra_letter_spacing: apart,
                color,
                italics: fake_italic,
                line_height: Some(pitch),
                ..Default::default()
            };
            // Small text on the row's top reads as superscript (egui
            // aligns pieces on their bottom otherwise).
            if on(face::SUPERSCRIPT) {
                fmt.valign = egui::Align::Min;
            }
            made.extend(known.map(|line| (s.chars().count(), line)));
            job.append(s, 0.0, fmt.clone());
            if !fake_bold {
                fmt.color = Color32::TRANSPARENT;
            }
            bold.append(s, 0.0, fmt);
        }
        job.wrap.max_width = f32::INFINITY;
        bold.wrap.max_width = f32::INFINITY;
        (job, bold, made, marks)
    }
}

/// How wide the line `galley` is without its last spaces.
fn words_width(galley: &egui::Galley) -> f32 {
    let last = |r: &egui::epaint::text::PlacedRow| {
        let words = r.glyphs.iter().rev().find(|g| g.chr != ' ');
        words.map(|g| g.max_x())
    };
    galley.rows.first().and_then(last).unwrap_or(0.0)
}

/// The runs of a styled value with no case change.
fn uncased_runs(st: &engine::Styled) -> Vec<(usize, CharStyle)> {
    let mut runs = fmp12::layouts::value_char_runs(st);
    for (_, c) in &mut runs {
        c.face = c.face.map(|f| f & !CASES);
    }
    runs
}

/// [`Look::radii`] for egui, reduced to what the box `r` holds.
fn corner_radius(r: Rect, radii: [f32; 4]) -> CornerRadius {
    let (w, h) = (f64::from(r.width()), f64::from(r.height()));
    let [ne, se, sw, nw] =
        fmstore::pdf::reduced_radii(w, h, radii.map(f64::from)).map(|v| v.min(255.0) as u8);
    CornerRadius { nw, ne, sw, se }
}

/// Border styles not drawn as one solid line.
fn special(style: i64) -> bool {
    use print::look::{DASHED, DOTTED, DOUBLE};
    matches!(style, DASHED | DOTTED | DOUBLE)
}

/// Strokes the sides of `r` inside it: top, right, bottom, left, each in
/// its `lines` style.
fn stroke_sides(
    painter: &egui::Painter,
    r: Rect,
    radii: [f32; 4],
    sides: [(f32, Color32); 4],
    lines: [i64; 4],
) {
    use print::look::{DASHED, DOTTED, DOUBLE, side_path};
    let t = sides[0];
    if sides.iter().all(|s| s == &t) && !lines.iter().any(|l| special(*l)) {
        if t.0 > 0.0 {
            painter.rect_stroke(
                r,
                corner_radius(r, radii),
                Stroke::new(t.0, t.1),
                StrokeKind::Inside,
            );
        }
        return;
    }
    let f = f64::from;
    let at = (f(r.left()), f(r.top()), f(r.width()), f(r.height()));
    for (i, (w, c)) in sides.into_iter().enumerate() {
        if w <= 0.0 || c.a() == 0 {
            continue;
        }
        let path = |inset: f32| -> Vec<egui::Pos2> {
            side_path(at, radii.map(f64::from), i, f(inset))
                .into_iter()
                .map(|(x, y)| egui::pos2(x as f32, y as f32))
                .collect()
        };
        match lines[i] {
            // PRN-02 §2.8.3: dashes about 3 × the width, dots the width.
            DASHED | DOTTED => {
                let on = if lines[i] == DASHED { 3.027_374 * w } else { w };
                let s = Stroke::new(w, c);
                painter.extend(egui::Shape::dashed_line(&path(w / 2.0), s, on, on));
            }
            DOUBLE if w >= 3.0 => {
                let s = Stroke::new(w / 3.0, c);
                painter.line(path(w / 6.0), s);
                painter.line(path(w * 5.0 / 6.0), s);
            }
            _ => {
                painter.line(path(w / 2.0), Stroke::new(w, c));
            }
        }
    }
}

/// What [`raster`] draws.
enum Paint<'a> {
    Shadow(&'a print::look::Shadow),
    Gradient(&'a print::look::Gradient),
}

/// Rasters drawn lately, by content: when each was last used (seconds).
type Rasters = std::collections::HashMap<egui::Id, (f64, Placed)>;
/// Where a raster goes and its texture; `None`: nothing shows.
type Placed = Option<(Rect, egui::TextureHandle)>;

/// The most pixels kept in [`Rasters`] (64 MB) beside those of the frame.
const RASTER_PIXELS: usize = 16 << 20;
/// Pixels along a gradient's texture.
const GRADIENT_SIDE: f32 = 512.0;

/// Draws a shadow or gradient of the box `r`, as a texture kept while it
/// is in use. A box's gradient is one texture stretched over it whatever
/// its size; the others are made at the box's size.
fn raster(painter: &egui::Painter, r: Rect, radii: [f32; 4], oval: bool, p: Paint<'_>) {
    let ctx = painter.ctx();
    let stretched = !oval && matches!(p, Paint::Gradient(_));
    let (scale, b) = match &p {
        Paint::Gradient(g) if stretched => {
            let side = |a: f32, b: f32| if a == b { 1.0 } else { GRADIENT_SIDE };
            let b = print::raster::Shape {
                size: (side(g.start.0, g.end.0), side(g.start.1, g.end.1)),
                radii: [0.0; 4],
                oval,
            };
            (1.0, b)
        }
        _ => {
            let b = print::raster::Shape {
                size: (r.width(), r.height()),
                radii,
                oval,
            };
            (ctx.pixels_per_point(), b)
        }
    };
    let what = match &p {
        Paint::Shadow(s) => format!("{s:?}"),
        Paint::Gradient(g) => format!("{g:?}"),
    };
    let key = egui::Id::NULL.with((format!("{b:?}"), what, scale.to_bits()));
    let store = egui::Id::NULL.with("basecraft-rasters");
    let now = ctx.input(|i| i.time);
    let kept: Option<Placed> = ctx.data_mut(|d| {
        let m = d.get_temp_mut_or_default::<Rasters>(store);
        m.get_mut(&key).map(|e| {
            e.0 = now;
            e.1.clone()
        })
    });
    let placed = kept.unwrap_or_else(|| {
        let made = match p {
            Paint::Shadow(s) => print::raster::shadow(s, &b, scale),
            Paint::Gradient(g) => print::raster::gradient(g, &b, scale),
        };
        let placed = made.map(|m| {
            let (x, y, w, h) = m.rect;
            let img = egui::ColorImage::from_rgba_unmultiplied(m.size, &m.rgba);
            let tex = ctx.load_texture("raster", img, egui::TextureOptions::LINEAR);
            (Rect::from_min_size(egui::pos2(x, y), Vec2::new(w, h)), tex)
        });
        ctx.data_mut(|d| {
            let m = d.get_temp_mut_or_default::<Rasters>(store);
            m.retain(|_, e| now - e.0 < 5.0);
            m.insert(key, (now, placed.clone()));
            let px = |e: &(f64, Placed)| e.1.as_ref().map_or(0, |t| t.1.size().iter().product());
            let mut total: usize = m.values().map(px).sum();
            while total > RASTER_PIXELS {
                let past = m.iter().filter(|e| e.1.0 < now);
                let Some(k) = past.min_by(|a, b| a.1.0.total_cmp(&b.1.0)).map(|e| *e.0) else {
                    break;
                };
                total -= m.remove(&k).as_ref().map_or(0, px);
            }
        });
        placed
    });
    if let Some((at, tex)) = placed {
        let uv = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        if stretched {
            let s = egui::epaint::RectShape::filled(r, corner_radius(r, radii), Color32::WHITE);
            painter.add(s.with_texture(tex.id(), uv));
        } else {
            let at = at.translate(r.min.to_vec2());
            painter.image(tex.id(), at, uv, Color32::WHITE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fmp12::theme::{Length, Rgba, Unit};

    /// A field as layouts converted from older versions have it: bold
    /// text, a white outset border on `.self` and its visible border on
    /// `.inner_border`.
    #[test]
    fn bold_and_inner_borders() {
        let mut style = ObjectStyle::default();
        let black = Value::Color(Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        });
        let pt = Value::Length(Length {
            value: 1.0,
            unit: Unit::Pt,
        });
        let own = style.local.entry((SELF, NORMAL)).or_default();
        own.insert(prop::FONT_WEIGHT, Value::Enum(2));
        let inner = style.local.entry((INNER_BORDER, NORMAL)).or_default();
        for i in 0..4 {
            inner.insert(prop::BORDER_STYLE + i, Value::Enum(5));
            inner.insert(prop::BORDER_WIDTH + i, pt.clone());
            inner.insert(prop::BORDER_COLOR + i, black.clone());
        }
        let l = resolve(Some(&Theme::default()), &style);
        assert!(l.bold);
        assert_eq!(l.borders[0].0, 0.0);
        assert_eq!(l.inner_borders, [(1.0, Color32::BLACK); 4]);
    }

    /// An object is in the font it names; one that names none, in the
    /// first of the file's.
    #[test]
    fn an_object_without_a_font_takes_the_files_first() {
        // Any font this computer has.
        let Some(first) = print::fonts::find("sans-serif", false, false) else {
            return;
        };
        let first = first.family;
        let fonts = [(128, first.clone()), (129, "arial,sans-serif".into())];
        let theme = Theme {
            fonts: std::sync::Arc::new(fonts.into()),
            ..Default::default()
        };
        let mut style = ObjectStyle::default();
        let l = resolve(Some(&theme), &style);
        assert_eq!(l.family, Some(first));
        let own = style.local.entry((SELF, NORMAL)).or_default();
        own.insert(prop::FONT_FAMILY, Value::Enum(1));
        let l = resolve(Some(&theme), &style);
        assert_eq!(l.family.as_deref(), Some("arial,sans-serif"));
    }

    /// An object style's underline, case and line spacing reach the drawn
    /// text (one row per line, twice the pitch).
    #[test]
    fn object_faces_are_drawn() {
        use fmp12::layouts::face;
        let ctx = egui::Context::default();
        let rows = |lk: &Look| {
            let mut out = ctx.run_ui(Default::default(), |ui| {
                let r = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(200.0, 200.0));
                lk.paint_text(ui.painter(), r, "ab\rcd");
            });
            out.textures_delta.clear();
            let mut rows = Vec::new();
            for s in &out.shapes {
                if let egui::Shape::Text(t) = &s.shape
                    && t.galley.job.sections.iter().any(|x| x.format.color.a() > 0)
                {
                    for row in &t.galley.rows {
                        let ul = crate::display::marks_of(row).len() == 1;
                        rows.push((t.pos.y + row.pos.y, row.text(), ul));
                    }
                }
            }
            rows
        };
        let lk = Look {
            faces: face::UNDERLINE | face::UPPERCASE,
            ..Look::default()
        };
        let one = rows(&lk);
        let text: Vec<_> = one.iter().map(|r| (r.1.as_str(), r.2)).collect();
        assert_eq!(text, [("AB", true), ("CD", true)]);
        let two = rows(&Look { spacing: 2.0, ..lk });
        // Rows are placed on whole pixels (14.4 and 28.8 pt here).
        let pitch = |r: &[(f32, String, bool)]| r[1].0 - r[0].0;
        assert!((pitch(&two) - 2.0 * pitch(&one)).abs() <= 1.0);
    }

    /// LAY-08 §2.3: a field too low for its lines shows the first of
    /// them, plain or styled, centred or aligned at the bottom too.
    #[test]
    fn lines_that_do_not_fit_start_at_the_top() {
        let ctx = egui::Context::default();
        for (valign, spacing) in [(1, 1.0), (2, 1.0), (1, 1.5), (2, 1.5)] {
            let lk = Look {
                valign,
                spacing,
                ..Look::default()
            };
            let r = Rect::from_min_size(egui::pos2(0.0, 100.0), Vec2::new(200.0, 20.0));
            let mut out = ctx.run_ui(Default::default(), |ui| {
                lk.paint_text(ui.painter(), r, "one\rtwo\rthree\rfour");
            });
            out.textures_delta.clear();
            let top = (out.shapes.iter())
                .filter_map(|s| match &s.shape {
                    egui::Shape::Text(t) => Some(t.pos.y),
                    _ => None,
                })
                .fold(f32::MAX, f32::min);
            assert!(top >= r.top() - 1.0, "{valign} {spacing}: {top}");
        }
    }

    /// Where each line that `paint` shows is cut.
    fn cuts(paint: impl Fn(&egui::Painter)) -> Vec<f32> {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| paint(ui.painter()));
        out.textures_delta.clear();
        let mut shown = Vec::new();
        for s in &out.shapes {
            if let egui::Shape::Text(t) = &s.shape
                && t.galley.job.sections.iter().any(|x| x.format.color.a() > 0)
            {
                let end = s.clip_rect.bottom();
                // (A row is as far below its line's top as the first one.)
                let rows = &t.galley.rows;
                let tops = (rows.iter()).map(|row| t.pos.y + row.pos.y - rows[0].pos.y);
                shown.extend(tops.filter(|top| *top < end).map(|_| end));
            }
        }
        shown
    }

    /// How many of up to `lines` lines begin in a text box `high` points high
    /// on Windows, where a 12-point line may be higher than on a Mac.
    fn begun(lines: usize, high: f32) -> usize {
        let line = crate::display::line(None, false, false, 12.0).filter(|_| cfg!(windows));
        line.map_or(lines, |l| {
            lines.min((high / l.height() as f32).ceil() as usize)
        })
    }

    /// Measured in Browse mode of FileMaker Pro 26.0.1: a field shows every
    /// line that begins in its text box, cut at the box's bottom, with styled
    /// words or without.
    #[test]
    fn a_value_is_cut_at_its_text_box() {
        let lk = Look {
            borders: [(1.0, Color32::BLACK); 4],
            padding: print::look::PADDING,
            valign: 0,
            font_size: 12.0,
            ..Look::default()
        };
        let styled = Look {
            faces: fmp12::layouts::face::UNDERLINE,
            ..lk.clone()
        };
        let text = "one\rtwo\rthree";
        let value = engine::Styled::plain(text);
        let field = fmp12::layouts::LayoutObject {
            kind: fmp12::layouts::kind::FIELD,
            ..Default::default()
        };
        // The text box begins 4 points below the top and ends 3 above the
        // bottom; the lines are 13 points apart on a Mac, elsewhere 15 in the
        // drawing list and 14.4 in egui's.
        for (high, lines) in [(20.0, 1), (24.0, 2), (33.0, 2), (38.0, 3), (60.0, 3)] {
            let r = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(100.0, high));
            let cut = high - 3.0;
            let lines = begun(lines, cut - 4.0);
            let (items, _) = crate::display::render(&field, &lk, r, Some(text));
            let drawn: Vec<f64> = (items.iter())
                .filter(|i| matches!(i.shape, fmstore::pdf::Shape::Block(_)))
                .map(|i| i.clip.bottom)
                .collect();
            assert_eq!(drawn, vec![f64::from(cut); lines], "{high} points");
            for lk in [&lk, &styled] {
                let shown = cuts(|p| lk.paint_value(p, r, &value));
                assert_eq!(shown, vec![cut; lines], "{high} points");
            }
        }
    }

    /// Measured in Browse mode of FileMaker Pro 26.0.1: a text object's text
    /// box is the object less its padding (0 unless given), and less its
    /// border or, without one, 1 point. Every line that begins in the box is
    /// drawn, and cut at its bottom, with styled words or without.
    #[test]
    fn a_text_is_cut_at_its_text_box() {
        let pt = |value| {
            Value::Length(Length {
                value,
                unit: Unit::Pt,
            })
        };
        let black = Rgba {
            r: 0.0,
            g: 0.0,
            b: 0.0,
            a: 1.0,
        };
        let o = fmp12::layouts::LayoutObject {
            kind: fmp12::layouts::kind::TEXT,
            text: Some("one\rtwo".into()),
            text_flags: Some(fmstore::layouts::TEXT_WRAP),
            ..Default::default()
        };
        for (high, border, pad, lines, inside, cut) in [
            (15.0, 0.0, None, 1, 1.0, 14.0),
            (20.0, 0.0, None, 2, 1.0, 19.0),
            (30.0, 0.0, None, 2, 1.0, 29.0),
            (28.0, 0.0, Some(2.0), 2, 3.0, 25.0),
            (36.0, 0.0, Some(8.0), 2, 9.0, 27.0),
            (36.0, 4.0, Some(2.0), 2, 6.0, 30.0),
        ] {
            let mut style = ObjectStyle {
                object_type: 70,
                ..Default::default()
            };
            for i in 0..4 {
                let own = style.local.entry((SELF, NORMAL)).or_default();
                if border > 0.0 {
                    own.insert(prop::BORDER_STYLE + i, Value::Enum(5));
                    own.insert(prop::BORDER_WIDTH + i, pt(border));
                    own.insert(prop::BORDER_COLOR + i, Value::Color(black));
                }
                let inner = style.local.entry((INNER_BORDER, NORMAL)).or_default();
                if let Some(pad) = pad {
                    inner.insert(prop::PADDING + i, pt(pad));
                }
            }
            let lk = resolve(Some(&Theme::default()), &style);
            let case = format!("{high} points, border {border}, padding {pad:?}");
            let lines = begun(lines, cut - inside);
            let r = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(100.0, high));
            let text_box =
                Rect::from_min_max(egui::pos2(inside, inside), egui::pos2(100.0 - inside, cut));
            assert_eq!(lk.content_rect(r), text_box, "{case}");
            assert_eq!(crate::display::text_box(&lk, o.kind, r), text_box, "{case}");

            let (items, _) = crate::display::render(&o, &lk, r, o.text.as_deref());
            let drawn: Vec<f64> = (items.iter())
                .filter(|i| matches!(i.shape, fmstore::pdf::Shape::Block(_)))
                .map(|i| i.clip.bottom)
                .collect();
            assert_eq!(drawn, vec![f64::from(cut); lines], "{case}");

            let styled = Look {
                faces: fmp12::layouts::face::UNDERLINE,
                ..lk.clone()
            };
            for lk in [&lk, &styled] {
                let shown = cuts(|p| lk.paint_styled(p, r, &o, str::to_string));
                assert_eq!(shown.len(), lines, "{case}: {shown:?}");
                assert!(shown.iter().all(|end| *end <= cut), "{case}: {shown:?}");
                assert!(lines == 1 || shown == vec![cut; lines], "{case}: {shown:?}");
            }
        }
    }

    /// Measured in Browse mode of FileMaker Pro 26.0.1 on a Mac: the letters
    /// of a line stand at its top, and the room that spacing adds is below
    /// them; the last line is at least as high as it is single-spaced; a line
    /// of two sizes has the larger ascent, descent and gap.
    #[cfg(target_os = "macos")]
    #[test]
    fn a_macs_lines_on_the_screen() {
        let ctx = egui::Context::default();
        // How far below the top of a box of 100 points each baseline is.
        let baselines = |lk: &Look, value: &engine::Styled| {
            let r = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(200.0, 100.0));
            assert_eq!(lk.content_rect(r), r);
            let mut out = ctx.run_ui(Default::default(), |ui| {
                lk.paint_value(ui.painter(), r, value);
            });
            out.textures_delta.clear();
            let mut found = Vec::new();
            for s in &out.shapes {
                if let egui::Shape::Text(t) = &s.shape
                    && t.galley.job.sections.iter().any(|x| x.format.color.a() > 0)
                {
                    found.extend(
                        (t.galley.rows.iter()).map(|r| t.pos.y + r.pos.y + r.glyphs[0].pos.y),
                    );
                }
            }
            found
        };
        let line = |size| crate::display::line(None, false, false, size).unwrap();
        let (up, high) = (line(12.0).ascent as f32, line(12.0).height() as f32);
        let lk = Look {
            padding: [0.0; 4],
            valign: 0,
            ..Look::default()
        };
        let three = engine::Styled::plain("one\rtwo\rthree");
        for (spacing, pitch, valign) in [
            (1.0, None, 0),
            (2.0, None, 0),
            (2.0, None, 1),
            (2.0, None, 2),
            (1.0, Some(6.0), 2),
        ] {
            let lk = Look {
                spacing,
                pitch,
                valign,
                ..lk.clone()
            };
            let apart = pitch.unwrap_or(spacing * high);
            let free = 100.0 - 2.0 * apart - apart.max(high);
            let first = up + free * f32::from(valign) / 2.0;
            let want = [first, first + apart, first + 2.0 * apart];
            assert_eq!(baselines(&lk, &three), want, "{spacing} {pitch:?} {valign}");
        }
        let mut mixed = engine::Styled::plain("big small\rsmall");
        let size = |size| {
            let mut of = fmstore::styled::CharStyle::plain(size, [0, 0, 0, 255]);
            of.set_mask(fmstore::styled::mask::SIZE);
            of
        };
        mixed.chars = vec![(0, size(24)), (4, size(12))];
        let both = line(24.0).with(line(12.0));
        let want = [both.ascent as f32, both.height() as f32 + up];
        assert_eq!(baselines(&lk, &mixed), want);
    }

    /// LAY-08 §2.3, §2.6 (G05, F6): a value with a styled word wraps in the
    /// text box, inside the border and the padding; a word longer than the
    /// line too, and nothing is drawn past the box's side.
    #[test]
    fn styled_values_wrap_inside_the_border() {
        let lk = Look {
            borders: [(4.0, Color32::BLACK); 4],
            padding: [3.0, 6.0, 2.0, 6.0],
            valign: 0,
            font_size: 12.0,
            ..Look::default()
        };
        let text = "Ceci est un texte assez long pour passer sur plusieurs lignes \
                    Anticonstitutionnellementanticonstitutionnellement fin";
        let mut styled = engine::Styled::plain(text);
        let mut bold = fmstore::styled::CharStyle::plain(12, [0, 0, 0, 255]);
        bold.set_face_attr(fmstore::styled::mask::BOLD, true);
        let plain = fmstore::styled::CharStyle::plain(12, [0, 0, 0, 255]);
        styled.chars = vec![(0, bold), (4, plain)];
        let r = Rect::from_min_size(egui::pos2(10.0, 20.0), Vec2::new(200.0, 160.0));
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            lk.paint_value(ui.painter(), r, &styled);
        });
        out.textures_delta.clear();
        let texts: Vec<_> = (out.shapes.iter())
            .filter_map(|s| match &s.shape {
                egui::Shape::Text(t) => Some((t, s.clip_rect)),
                _ => None,
            })
            .collect();
        // (Each line is there twice, the second time without its bold word.)
        assert!(texts.len() >= 2 * 4, "{} texts", texts.len());
        let inner = crate::display::text_box(&lk, 1, r);
        assert_eq!(inner, lk.content_rect(r));
        let down = texts[0].0.pos.y - inner.top();
        assert!(down.abs() < 0.6, "{down}");
        for (t, clip) in texts {
            assert_eq!(t.galley.rows.len(), 1);
            // (A line's last space may be past the side.)
            assert!(words_width(&t.galley) <= inner.width() + 0.5);
            // (Bold without a bold face: a second copy 0.6 to the right.)
            assert!((t.pos.x + t.galley.rect.left() - inner.left()).abs() < 0.7);
            assert!(clip.right() <= inner.right() && clip.bottom() <= r.bottom() - 4.0);
        }
    }

    /// The words of each line that `paint` draws, from the top, and where
    /// they begin.
    fn lines_of(paint: impl Fn(&egui::Painter)) -> Vec<(String, f32)> {
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| paint(ui.painter()));
        out.textures_delta.clear();
        let mut lines = Vec::new();
        for s in &out.shapes {
            if let egui::Shape::Text(t) = &s.shape
                && t.galley.job.sections.iter().any(|x| x.format.color.a() > 0)
            {
                let begins = |row: &egui::epaint::text::PlacedRow| t.pos.x + row.pos.x;
                lines.extend((t.galley.rows.iter()).map(|row| (row.text(), begins(row))));
            }
        }
        lines
    }

    /// A text with a word in another color has the lines of a plain one, left,
    /// centred and right, and so has the label of a button: FileMaker Pro
    /// 26.0.1 breaks a line after a hyphen even if a space is before it.
    #[test]
    fn styled_lines_are_those_of_a_plain_text() {
        let text = "Rose and tulip-bulbs, half-price: 2-for-1 (until May) \
                    or 12.50 each, daisy/iris/poppy and so on";
        let mut value = engine::Styled::plain(text);
        let mut red = fmstore::styled::CharStyle::plain(12, [200, 0, 0, 255]);
        red.set_mask(fmstore::styled::mask::COLOR);
        let mut plain = fmstore::styled::CharStyle::plain(12, [0, 0, 0, 255]);
        plain.set_mask(0);
        value.chars = vec![(0, plain), (11, red), (18, plain)];
        let field = fmp12::layouts::LayoutObject {
            kind: fmp12::layouts::kind::FIELD,
            ..Default::default()
        };
        let mut after_hyphens = 0;
        for width in [64.0, 90.0, 97.0, 120.0, 166.0, 240.0] {
            for align in 0..3 {
                let lk = Look {
                    valign: 0,
                    align,
                    ..Look::default()
                };
                let r = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 400.0));
                let want = lines_of(|p| crate::display::draw(p, &field, &lk, r, Some(text), false));
                after_hyphens += want.iter().filter(|l| l.0.ends_with('-')).count();
                for (name, drawn) in [
                    ("value", lines_of(|p| lk.paint_value(p, r, &value))),
                    ("label", lines_of(|p| lk.paint_label(p, r, text))),
                ] {
                    // (A plain line is drawn without its last spaces.)
                    let words = |l: &[(String, f32)]| -> Vec<_> {
                        l.iter().map(|l| l.0.trim_end().to_string()).collect()
                    };
                    assert_eq!(words(&drawn), words(&want), "{name}, {width} wide");
                    for (a, b) in drawn.iter().zip(&want) {
                        assert!(
                            (a.1 - b.1).abs() <= 1.0,
                            "{name}, {width} wide: {a:?} {b:?}"
                        );
                    }
                }
            }
        }
        assert!(after_hyphens > 0);
    }

    /// In a text object that does not wrap, the spaces at the end of a line
    /// count where it is aligned right or centred, and a line break after them
    /// adds nothing (FileMaker Pro 26.0.1 on a Mac). They do not count in
    /// other text objects, in fields and in labels.
    #[test]
    fn a_texts_last_spaces_count() {
        use fmp12::layouts::{LayoutObject, kind};
        use fmstore::styled::{CharStyle, encode_runs, mask};
        let r = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(200.0, 90.0));
        let red = CharStyle::new(mask::COLOR, 0, 0, 0, [200, 0, 0, 255]).0;
        for align in 0..3 {
            let lk = Look {
                font_size: 24.0,
                valign: 0,
                align,
                ..Look::default()
            };
            let width = |s: &str| crate::display::one_line_width(&lk, s) as f32;
            let space = width("a b") - width("ab");
            assert!(space > 4.0);
            let object = |flags: Option<u64>, text: &str| LayoutObject {
                kind: if flags.is_some() {
                    kind::TEXT
                } else {
                    kind::FIELD
                },
                text: Some(text.into()),
                text_flags: flags,
                ..Default::default()
            };
            // Where the first line begins in Browse mode, in Layout mode and
            // in red.
            let begin = |o: &LayoutObject| {
                let mut in_red = o.clone();
                in_red.text_runs = vec![(1, encode_runs(&[(0, red)]))];
                [
                    lines_of(|p| crate::draw_text(p, o, &lk, r, str::to_string))[0].1,
                    lines_of(|p| lk.paint_styled(p, r, o, str::to_string))[0].1,
                    lines_of(|p| crate::draw_text(p, &in_red, &lk, r, str::to_string))[0].1,
                ]
            };
            for (text, spaces) in [("abc ", 1.0), ("abc  ", 2.0), ("abc  \rde", 2.0)] {
                for (flags, count) in [(Some(0), 1.0), (Some(2), 0.0), (Some(8), 0.0)] {
                    let without = begin(&object(flags, "abc"));
                    let with = begin(&object(flags, text));
                    let want = count * spaces * space * [0.0, 0.5, 1.0][align as usize];
                    for (a, b) in with.iter().zip(without) {
                        assert!(
                            (b - a - want).abs() <= 1.0,
                            "{text:?}, {flags:?}, {align}: {with:?} {without:?} {want}"
                        );
                    }
                }
                let field = object(None, text);
                let value =
                    |s| lines_of(|p| crate::display::draw(p, &field, &lk, r, Some(s), false))[0].1;
                let label = |s| lines_of(|p| lk.paint_label(p, r, s))[0].1;
                assert!((value(text) - value("abc")).abs() <= 1.0, "{text:?}");
                assert!((label(text) - label("abc")).abs() <= 1.0, "{text:?}");
            }
        }
    }

    /// What follows a tab stands at the next half inch from the start of its
    /// line, and as far after it as the line was after a whole point
    /// (FileMaker Pro 26.0.1 on a Mac): in a plain text, a text with styles
    /// and a label, left, centred and right.
    #[test]
    fn tabs_lead_to_their_stops() {
        use fmstore::styled::{attr, mask};
        let text = "Oak\t2 trees\tNorth\rElderberry\t9\r\tPine";
        let mut value = engine::Styled::plain(text);
        let mut red = fmstore::styled::CharStyle::plain(12, [200, 0, 0, 255]);
        red.set_mask(mask::COLOR | mask::UNDERLINE | mask::HIGHLIGHT);
        red.set_attr(attr::UNDERLINE, true);
        red.set_attr(attr::HIGHLIGHT, true);
        let mut plain = fmstore::styled::CharStyle::plain(12, [0, 0, 0, 255]);
        plain.set_mask(0);
        value.chars = vec![(0, plain), (4, red), (13, plain)];
        let field = fmp12::layouts::LayoutObject {
            kind: fmp12::layouts::kind::FIELD,
            ..Default::default()
        };
        let galleys = |paint: &dyn Fn(&egui::Painter)| {
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(Default::default(), |ui| paint(ui.painter()));
            out.textures_delta.clear();
            let seen = |t: &egui::epaint::TextShape| {
                (t.galley.job.sections.iter()).any(|s| s.format.color.a() > 0)
            };
            (out.shapes.into_iter())
                .filter_map(|s| match s.shape {
                    egui::Shape::Text(t) if seen(&t) => Some(t.galley),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        for align in 0..3 {
            let lk = Look {
                valign: 0,
                align,
                ..Look::default()
            };
            let r = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(400.0, 400.0));
            for (name, lines) in [
                (
                    "plain",
                    galleys(&|p| crate::display::draw(p, &field, &lk, r, Some(text), false)),
                ),
                ("value", galleys(&|p| lk.paint_value(p, r, &value))),
                ("label", galleys(&|p| lk.paint_label(p, r, text))),
            ] {
                let mut after = Vec::new();
                for row in lines.iter().flat_map(|g| &g.rows) {
                    let start = row.glyphs[0].pos.x;
                    for two in row.glyphs.windows(2).filter(|two| two[0].chr == '\t') {
                        assert!((two[0].max_x() - two[1].pos.x).abs() < 0.1, "{name}");
                        after.push(two[1].pos.x - start);
                    }
                }
                let stops = [36.0, 108.0, 72.0, 36.0];
                assert_eq!(after.len(), stops.len(), "{name}");
                for (x, stop) in after.iter().zip(stops) {
                    assert!((-0.1..1.1).contains(&(x - stop)), "{name}: {after:?}");
                }
                // No line stands under a gap.
                for row in lines.iter().flat_map(|g| &g.rows) {
                    for tab in row.glyphs.iter().filter(|g| g.chr == '\t') {
                        let gap = tab.pos.x + tab.advance_width / 2.0;
                        let under = crate::display::marks_of(row);
                        let under = under.iter().filter(|(r, _)| r.height() < 3.0);
                        for (r, _) in under {
                            assert!(!r.x_range().contains(gap), "{name}: {r}");
                        }
                    }
                }
            }
        }
    }

    /// The lines under and through a value and the color behind it stand on
    /// whole pixels where the printed page has them, on macOS as FileMaker Pro
    /// 26.0.1 draws them on its screen.
    #[test]
    fn lines_and_color_stand_as_on_the_page() {
        use fmstore::styled::{attr, mask};
        let drawn = |size: u16, (own, what): (u16, fmstore::styled::Attr)| {
            let mut value = engine::Styled::plain("ab cd ");
            let mut style = fmstore::styled::CharStyle::plain(size, [0, 0, 0, 255]);
            style.set_mask(own | mask::SIZE);
            style.set_attr(what, true);
            value.chars = vec![(0, style)];
            let r = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(300.0, 60.0));
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                Look::default().paint_value(ui.painter(), r, &value);
            });
            out.textures_delta.clear();
            let galley = out.shapes.iter().find_map(|s| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.sections[0].format.color.a() > 0 => {
                    Some(t.galley.clone())
                }
                _ => None,
            });
            let galley = galley.unwrap();
            let row = &galley.rows[0];
            // From the baseline, and from the first letter to the last.
            let (base, letters) = (row.glyphs[0].pos.y, &row.glyphs[..5]);
            let place = |(r, _): &(Rect, Color32)| {
                let whole = r.left() - letters[0].pos.x < 1.0 && r.right() > letters[4].pos.x;
                (r.top() - base, r.bottom() - base, whole)
            };
            let marks = crate::display::marks_of(row);
            marks.iter().map(place).collect::<Vec<_>>()
        };
        let mac = cfg!(target_os = "macos");
        for size in [12, 24] {
            let under = drawn(size, (mask::UNDERLINE, attr::UNDERLINE));
            assert_eq!(under, [(1.0, 2.0, true)], "{size}");
            let double = drawn(size, (mask::UNDERLINE, attr::DOUBLE_UNDERLINE));
            assert_eq!(double, [(1.0, 2.0, true), (3.0, 4.0, true)], "{size}");
            // A line for each word, or one that ends with the last word.
            let words = drawn(size, (mask::UNDERLINE, attr::WORD_UNDERLINE));
            assert_eq!(words.len(), if mac { 2 } else { 1 }, "{size}: {words:?}");
        }
        // The line through a text grows with it on macOS. Elsewhere its middle
        // is 5 points above the baseline, or 10, and half a pixel goes down.
        let strike = [12, 24].map(|size| drawn(size, (mask::STRIKE, attr::STRIKE)));
        let places = if mac {
            [(-6.0, -5.0), (-10.0, -8.0)]
        } else {
            [(-5.0, -4.0), (-10.0, -9.0)]
        };
        assert_eq!(strike, places.map(|(top, bottom)| [(top, bottom, true)]));
        // The bundled font's ascent and descent: 11.2 and 2.3 points of 12.
        let color = drawn(12, (mask::HIGHLIGHT, attr::HIGHLIGHT));
        assert_eq!(color, [(-11.0, 2.0, true)]);
    }

    /// A field that is just high enough for its text shows the line under it.
    #[test]
    fn a_low_fields_underline_shows() {
        use fmp12::layouts::face;
        for (faces, lines) in [(face::UNDERLINE, 1), (face::DOUBLE_UNDERLINE, 2)] {
            let lk = Look {
                faces,
                valign: 0,
                ..Look::default()
            };
            let field = fmp12::layouts::LayoutObject {
                kind: fmp12::layouts::kind::FIELD,
                ..Default::default()
            };
            // (Of 12 pt: the second line has 2 pt more to go.)
            let high = 20.0 + 2.0 * (lines - 1) as f32;
            let r = Rect::from_min_size(egui::pos2(0.0, 10.0), Vec2::new(200.0, high));
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                crate::display::draw(ui.painter(), &field, &lk, r, Some("Word"), false);
            });
            out.textures_delta.clear();
            let mut seen = 0;
            for s in &out.shapes {
                let egui::Shape::Text(t) = &s.shape else {
                    continue;
                };
                let row = &t.galley.rows[0];
                let v = &row.visuals;
                let down = t.pos.y + row.pos.y;
                // What is drawn beside the letters.
                let drawn = v.mesh.vertices[v.glyph_vertex_range.end..].iter();
                let feet: Vec<_> = drawn.map(|v| v.pos.y + down).collect();
                assert!(feet.iter().all(|y| *y <= s.clip_rect.bottom()), "{feet:?}");
                seen += feet.len() / 4;
            }
            assert_eq!(seen, lines, "{high}");
        }
    }

    /// The color behind a tab reaches from the text before it to the text
    /// after it, whether the gap is wider or narrower than four spaces.
    #[test]
    fn a_tabs_gap_is_colored() {
        use fmstore::styled::{attr, mask};
        for text in ["ab\tcd", "1234567\te"] {
            let tab = text.find('\t').unwrap() as u32;
            let mut value = engine::Styled::plain(text);
            let mut plain = fmstore::styled::CharStyle::plain(12, [0, 0, 0, 255]);
            plain.set_mask(0);
            let mut marked = fmstore::styled::CharStyle::plain(12, [0, 0, 0, 255]);
            marked.set_mask(mask::HIGHLIGHT);
            marked.set_attr(attr::HIGHLIGHT, true);
            value.chars = vec![(0, plain), (tab, marked), (tab + 1, plain)];
            let lk = Look::default();
            let r = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(200.0, 40.0));
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                lk.paint_value(ui.painter(), r, &value);
            });
            out.textures_delta.clear();
            let seen = |s: &egui::text::LayoutSection| s.format.color != Color32::TRANSPARENT;
            let galley = |s: &egui::epaint::ClippedShape| match &s.shape {
                egui::Shape::Text(t) if t.galley.job.sections.iter().any(seen) => {
                    Some(t.galley.clone())
                }
                _ => None,
            };
            let galley = out.shapes.iter().find_map(galley).unwrap();
            let row = &galley.rows[0].row;
            let v = &row.visuals;
            let colored = (v.mesh.vertices.iter())
                .filter(|p| p.color != lk.color)
                .map(|p| p.pos.x);
            let left = colored.clone().fold(f32::INFINITY, f32::min);
            let right = colored.fold(f32::NEG_INFINITY, f32::max);
            let gap = &row.glyphs[tab as usize];
            let after = row.glyphs[tab as usize + 1].pos.x;
            assert!((left - gap.pos.x).abs() < 2.0, "{text}: {left}");
            assert!((right - after).abs() < 2.0, "{text}: {right}");
            // (The letters are drawn over it.)
            let first = v.mesh.indices[v.glyph_index_start] as usize;
            assert!(v.glyph_vertex_range.contains(&first), "{text}");
        }
    }

    /// Condensed and extended words of a styled text are 90 % and 110 % as
    /// wide as others, as in a text that has one style.
    #[test]
    fn styled_words_are_condensed_and_extended() {
        use fmstore::styled::{CharStyle as Stored, mask};
        let text = "Spring flowers and summer fruit";
        let wide = |attr: Option<fmstore::styled::Attr>| {
            let mut value = engine::Styled::plain(text);
            let mut style = Stored::plain(24, [0, 0, 0, 255]);
            style.set_mask(mask::SIZE);
            if let Some(attr) = attr {
                style.set_attr(attr, true);
            }
            value.chars = vec![(0, style)];
            let lk = Look::default();
            let r = Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(900.0, 40.0));
            let ctx = egui::Context::default();
            let mut out = ctx.run_ui(Default::default(), |ui| {
                lk.paint_value(ui.painter(), r, &value);
            });
            out.textures_delta.clear();
            let width = |s: &egui::epaint::ClippedShape| match &s.shape {
                egui::Shape::Text(t) => Some(words_width(&t.galley)),
                _ => None,
            };
            out.shapes.iter().find_map(width).unwrap()
        };
        let own = wide(None);
        for (attr, part) in [
            (fmstore::styled::attr::CONDENSE, 0.9),
            (fmstore::styled::attr::EXTEND, 1.1),
        ] {
            let drawn = wide(Some(attr));
            // (Letters stand on whole pixels, and the last has no space.)
            assert!((drawn - part * own).abs() < 3.0, "{drawn}, {own}");
        }
    }

    /// LAY-04 v1.2 §2.6: the object's hover fill and text colour apply
    /// in that state only; its placeholder rule gives
    /// [`Look::placeholder`].
    #[test]
    fn states_and_placeholder() {
        let c = |r, g, b| Value::Color(Rgba { r, g, b, a: 1.0 });
        let mut style = ObjectStyle::default();
        let hover = style.local.entry((SELF, HOVER)).or_default();
        hover.insert(prop::BACKGROUND_COLOR, c(1.0, 0.0, 0.0));
        let text = style.local.entry((TEXT, HOVER)).or_default();
        text.insert(prop::COLOR, c(0.0, 0.0, 1.0));
        let ph = style.local.entry((SELF, PLACEHOLDER)).or_default();
        ph.insert(prop::COLOR, c(0.0, 1.0, 0.0));
        let th = Theme::default();
        let normal = resolve(Some(&th), &style);
        assert_eq!(normal.background, None);
        assert_eq!(normal.color, Color32::BLACK);
        assert_eq!(normal.placeholder, Some(Color32::GREEN));
        let over = resolve_in(Some(&th), &style, HOVER);
        assert_eq!(over.background, Some(Color32::RED));
        assert_eq!(over.color, Color32::BLUE);
        assert!(has_state(&style, HOVER) && !has_state(&style, FOCUS));
    }

    fn a_shadow(inset: bool) -> Value {
        let pt = |value| Length {
            value,
            unit: Unit::Pt,
        };
        Value::Shadow {
            inset,
            color: Rgba {
                r: 0.0,
                g: 0.0,
                b: 0.0,
                a: 0.5,
            },
            x: pt(0.0),
            y: pt(2.0),
            blur: pt(4.0),
            spread: pt(0.0),
        }
    }

    /// A theme's inset shadow on `.self` goes with the Inspector's « none »
    /// on `.inner_border`.
    #[test]
    fn theme_inner_shadow_switched_off() {
        let mut theme = Theme::default();
        let own = std::collections::BTreeMap::from([(prop::BOX_SHADOW, a_shadow(true))]);
        let rules = fmp12::theme::Rules::from([((SELF, NORMAL), own)]);
        theme.styles.insert((0, String::new()), rules);
        let mut style = ObjectStyle::default();
        assert!(resolve(Some(&theme), &style).fx.shadows[1].is_some());
        let inner = style.local.entry((INNER_BORDER, NORMAL)).or_default();
        inner.insert(prop::BOX_SHADOW, Value::None);
        assert_eq!(resolve(Some(&theme), &style).fx.shadows, [None; 2]);
    }

    /// A box growing a point a frame: its gradient is one texture, its
    /// shadows' textures stay within the limit.
    #[test]
    fn growing_box_keeps_few_textures() {
        let ctx = egui::Context::default();
        let stop = |g: f32| (g, [g, g, g, 1.0]);
        let mut lk = Look::default();
        lk.fx.gradient = Some(print::look::Gradient {
            start: (0.0, 0.0),
            end: (0.0, 1.0),
            stops: vec![stop(0.0), stop(1.0)],
        });
        let grow = |lk: &Look, from: u32, frames: u32| -> Vec<usize> {
            for i in from..from + frames {
                let input = egui::RawInput {
                    time: Some(f64::from(i) / 60.0),
                    ..Default::default()
                };
                let mut out = ctx.run_ui(input, |ui| {
                    let r =
                        Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(1200.0, 1400.0 + i as f32));
                    lk.paint_under(ui.painter(), r, false);
                });
                out.textures_delta.clear();
            }
            let tex = ctx.tex_manager();
            let tex = tex.read();
            tex.allocated()
                .filter(|(_, m)| m.name == "raster")
                .map(|(_, m)| m.size[0] * m.size[1])
                .collect()
        };
        assert_eq!(grow(&lk, 0, 20).len(), 1);
        lk.fx.shadows[0] = Some(print::look::Shadow {
            inset: false,
            color: [0.0, 0.0, 0.0, 0.5],
            x: 0.0,
            y: 2.0,
            blur: 4.0,
            spread: 0.0,
        });
        let kept = grow(&lk, 20, 14);
        assert!(kept.len() > 2, "{kept:?}");
        assert!(kept.iter().sum::<usize>() <= 16 << 20, "{kept:?}");
    }

    /// A shadow set on a field goes into a style saved from it.
    #[test]
    fn shadow_saved_in_a_style() {
        use fmstore::layouts::{Block, Value as V};
        let raw = fmstore::themes::ObjectStyle::default_for(fmstore::themes::CLASS_FIELD)
            .encode()
            .encode();
        let raw = fmp12::theme::with_local_prop(
            &raw,
            SELF,
            NORMAL,
            prop::BOX_SHADOW,
            Some(&a_shadow(false)),
        );
        let red = fmstore::themes::ObjectStyle::of(&Block(vec![(5, V::Bytes(raw))])).unwrap();
        let looks = saved_style(&red);
        let shadow = |l: &Look| l.fx.shadows[0].map(|s| (s.y, s.blur));
        assert_eq!(shadow(&looks[0]), Some((2.0, 4.0)));
        assert_eq!(shadow(&looks[1]), Some((2.0, 4.0)));
        assert_eq!(shadow(&looks[2]), None);
    }

    /// The looks of three fields: one with `red`, saved as style « St1 »;
    /// one given that style; one as the theme has it.
    fn saved_style(red: &fmstore::themes::ObjectStyle) -> [Look; 3] {
        use fmstore::layouts::{self as fl, Bounds};
        use fmstore::themes::{self as th, ObjectStyle as Store};
        let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
        let mut f = fmp12::schema_edit::new_file("T").unwrap();
        let file = fmp12::File::from_bytes(f.clone()).unwrap();
        let occ = fmp12::layouts::layouts(&file).unwrap()[0].table_occurrence as u32;
        let l =
            fl::create_layout(&mut f, "P", occ, fl::NewKind::Form, true, None, who, st).unwrap();
        let t = th::add_theme(&mut f, &th::basecraft_theme(), who, st).unwrap();
        fl::set_layout_theme(&mut f, l, t, who, st).unwrap();
        let fr = fmstore::scripts::FieldRef {
            occurrence: occ,
            field: 1,
        };
        let ids: Vec<u32> = (0..3)
            .map(|i| {
                let top = 20.0 + 30.0 * f64::from(i);
                let b = Bounds {
                    top,
                    left: 20.0,
                    bottom: top + 20.0,
                    right: 200.0,
                };
                let rec = fl::field_record(b, fr, fl::DISPLAY_EDIT, None);
                fl::add_object(&mut f, l, rec, fl::Place::Auto, who, st).unwrap()
            })
            .collect();
        th::set_object_style(&mut f, l, ids[0], red, who, st).unwrap();
        let sid = th::save_style_to_theme(&mut f, l, ids[0], "St1", who, st).unwrap();
        let other = Store {
            custom: Some(sid),
            name: Some("St1".into()),
            ..Store::default_for(th::CLASS_FIELD)
        };
        th::set_object_style(&mut f, l, ids[1], &other, who, st).unwrap();
        let file = fmp12::File::from_bytes(f).unwrap();
        let themes = fmp12::theme::themes(&file).unwrap();
        let lay = fmp12::layouts::layouts(&file).unwrap();
        let lay = lay.iter().find(|x| x.id == l).unwrap();
        let theme = themes.iter().find(|x| x.number == lay.theme);
        assert!(theme.is_some());
        let look = |id: u32| {
            let o = lay.objects.iter().find(|o| o.id == u64::from(id)).unwrap();
            resolve(theme, &ObjectStyle::parse(&o.style_raw))
        };
        [look(ids[0]), look(ids[1]), look(ids[2])]
    }
    /// LAY-04: a field's local fill saved as style « St1 » into
    /// BaseCraft's theme (`save_style_to_theme`) colours another field
    /// given that style; a third field keeps the theme's white.
    #[test]
    fn saved_style_reaches_other_objects() {
        use fmstore::layouts::{PROP_FILL, Prop};
        use fmstore::themes as th;
        let mut red = th::ObjectStyle::default_for(th::CLASS_FIELD);
        red.local
            .insert(PROP_FILL, Prop::Color([1.0, 0.0, 0.0, 1.0]));
        let looks = saved_style(&red);
        assert_eq!(looks[0].background, Some(Color32::RED));
        assert_eq!(looks[1].background, Some(Color32::RED));
        assert_eq!(looks[2].background, Some(Color32::WHITE));
        assert_eq!(looks[2].borders, [(1.0, Color32::from_gray(153)); 4]);
    }
}
