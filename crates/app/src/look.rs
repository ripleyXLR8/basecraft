//! Resolves FileMaker theme styles into what egui needs to paint an object.

use eframe::egui::text::LayoutJob;
use eframe::egui::{self, Color32, CornerRadius, Rect, Stroke, StrokeKind, Vec2};
use fmp12::layouts::CharStyle;
use fmp12::theme::{INNER_BORDER, NORMAL, ObjectStyle, PropsExt, SELF, TEXT, Theme, Value, prop};

/// LAY-08 §2.6: the default padding, top, right, bottom, left.
pub const PADDING: [f32; 4] = [3.0, 6.0, 2.0, 6.0];

/// Paint attributes of one layout object (or part, or layout background).
#[derive(Debug, Clone)]
pub struct Look {
    pub background: Option<Color32>,
    /// Linear gradient over the background: start and end as fractions of
    /// the box, and the colour stops.
    pub gradient: Option<Gradient>,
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
    /// Bold text (`font-weight: bold`).
    pub bold: bool,
    /// `font-style: italic`.
    pub italic: bool,
    /// Font family list from the font catalog, e.g. "arial,sans-serif"
    /// (`None`: egui's font).
    pub family: Option<String>,
    /// The file's font catalog, for the fonts of styled-text runs.
    pub fonts: std::sync::Arc<std::collections::BTreeMap<u32, String>>,
    /// `-fm-icon-color` of the `.icon` element (buttons' icons); `None`:
    /// the text colour.
    pub icon_color: Option<Color32>,
    /// Navigation dot size of a slide control (`.dot` width, points).
    pub dot: f32,
    /// LAY-04 v1.2 §2.6: the text colour of the placeholder state (18),
    /// when a style rule sets one.
    pub placeholder: Option<Color32>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Gradient {
    pub start: Vec2,
    pub end: Vec2,
    pub stops: Vec<(f32, Color32)>,
}

impl Gradient {
    fn from_theme(g: &fmp12::theme::Gradient) -> Self {
        // Points are percentages of the box (lengths in points kept as is).
        let f = |(x, y): (fmp12::theme::Length, fmp12::theme::Length)| {
            Vec2::new(x.pt(0.0, 1.0) as f32, y.pt(0.0, 1.0) as f32)
        };
        Gradient {
            start: f(g.start),
            end: f(g.end),
            stops: g.stops.iter().map(|(p, c)| (*p, color(*c))).collect(),
        }
    }

    /// Colour at `p` (fractions of the box).
    fn at(&self, p: Vec2) -> Color32 {
        let d = self.end - self.start;
        let t = if d.length_sq() > 0.0 {
            ((p - self.start).dot(d) / d.length_sq()).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut prev = self.stops[0];
        for &s in &self.stops {
            if t <= s.0 {
                let span = s.0 - prev.0;
                let k = if span > 0.0 { (t - prev.0) / span } else { 1.0 };
                return prev.1.lerp_to_gamma(s.1, k);
            }
            prev = s;
        }
        prev.1
    }

    /// Fills `r` (corners rounded by `radius`) as a triangle fan whose
    /// vertex colours follow the gradient. ponytail: colours interpolate
    /// linearly between vertices, exact for two stops only.
    pub(crate) fn fill(&self, painter: &egui::Painter, r: Rect, radius: f32) {
        let rad = radius.min(r.width() / 2.0).min(r.height() / 2.0);
        let mut pts = Vec::new();
        let corners = [
            (r.right_top() + Vec2::new(-rad, rad), -90.0f32),
            (r.right_bottom() + Vec2::new(-rad, -rad), 0.0),
            (r.left_bottom() + Vec2::new(rad, -rad), 90.0),
            (r.left_top() + Vec2::new(rad, rad), 180.0),
        ];
        for (c, a0) in corners {
            for i in 0..=8 {
                let a = (a0 + i as f32 * 11.25).to_radians();
                pts.push(c + rad * Vec2::new(a.cos(), a.sin()));
            }
        }
        let frac =
            |p: egui::Pos2| Vec2::new((p.x - r.left()) / r.width(), (p.y - r.top()) / r.height());
        let mut mesh = egui::Mesh::default();
        mesh.colored_vertex(r.center(), self.at(frac(r.center())));
        for p in &pts {
            mesh.colored_vertex(*p, self.at(frac(*p)));
        }
        let n = pts.len() as u32;
        for i in 0..n {
            mesh.add_triangle(0, 1 + i, 1 + (i + 1) % n);
        }
        painter.add(egui::Shape::mesh(mesh));
    }
}

impl Default for Look {
    fn default() -> Self {
        Look {
            background: None,
            gradient: None,
            borders: [(0.0, Color32::TRANSPARENT); 4],
            inner_borders: [(0.0, Color32::TRANSPARENT); 4],
            radius: 0.0,
            radii: [0.0; 4],
            color: Color32::BLACK,
            font_size: 12.0,
            align: 0,
            valign: 1,
            // LAY-08 §2.6: the inspector's default.
            padding: PADDING,
            bold: false,
            italic: false,
            family: None,
            fonts: Default::default(),
            icon_color: None,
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
/// any layer (the theme's default, the named style, the object's own):
/// buttons' hover and pressed looks ([`has_state`] for other objects).
pub fn state_differs(theme: Option<&Theme>, style: &ObjectStyle, state: u32) -> bool {
    theme.is_some_and(|th| {
        [SELF, TEXT, INNER_BORDER, fmp12::theme::ICON]
            .into_iter()
            .any(|e| th.resolve(style, e, state) != th.resolve(style, e, NORMAL))
    })
}

/// Whether the object's own overrides have a rule for `state`.
// ponytail: other than buttons ([`state_differs`]), only an object's own
// state rules switch its look, so Claris themes' field hover rules stay
// undrawn; widen when they are wanted.
pub fn has_state(style: &ObjectStyle, state: u32) -> bool {
    style
        .local
        .iter()
        .any(|((_, s), p)| *s == state && !p.is_empty())
}

/// [`resolve`] in `state` (each layer's normal rule, then its `state`
/// rule).
pub fn resolve_in(theme: Option<&Theme>, style: &ObjectStyle, state: u32) -> Look {
    let Some(th) = theme else {
        return Look::default();
    };
    let p = th.resolve(style, SELF, state);
    let inner = th.resolve(style, INNER_BORDER, state);
    let mut l = Look {
        icon_color: th
            .resolve(style, fmp12::theme::ICON, state)
            .color(prop::ICON_COLOR)
            .map(color),
        ..Look::default()
    };
    if let Some(d) = th
        .resolve(style, fmp12::theme::DOT, NORMAL)
        .length(prop::WIDTH)
    {
        l.dot = d.pt(12.0, 0.0) as f32;
    }
    let font_size = p.length(prop::FONT_SIZE).map_or(12.0, |x| x.pt(12.0, 12.0));
    l.font_size = font_size as f32;
    l.background = p
        .color(prop::BACKGROUND_COLOR)
        .map(color)
        .filter(|c| c.a() > 0);
    l.gradient = p
        .get(&prop::BACKGROUND_IMAGE)
        .and_then(Value::gradient)
        .map(|g| Gradient::from_theme(&g));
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
        l.padding[i as usize] = inner
            .length(prop::PADDING + i)
            .map_or(PADDING[i as usize], |x| x.pt(font_size, 0.0) as f32);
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
    let text = th.resolve(style, TEXT, state);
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
    l.family = text
        .enum_value(prop::FONT_FAMILY)
        .or_else(|| p.enum_value(prop::FONT_FAMILY))
        .and_then(|i| print::look::family(&th.fonts, i + 128));
    l.fonts = th.fonts.clone();
    l.valign = p
        .enum_value(prop::VERTICAL_ALIGN)
        .map_or(1, |v| v.clamp(0, 2) as u8);
    if state == NORMAL && has_state(style, PLACEHOLDER) {
        l.placeholder = Some(resolve_in(theme, style, PLACEHOLDER).color);
    }
    l
}

impl Look {
    /// [`Look::radii`] as egui's corners.
    pub fn corners(&self) -> CornerRadius {
        let c = |v: f32| v.clamp(0.0, 255.0) as u8;
        let [tr, br, bl, tl] = self.radii;
        CornerRadius {
            nw: c(tl),
            ne: c(tr),
            sw: c(bl),
            se: c(br),
        }
    }

    pub fn font(&self) -> egui::FontId {
        egui::FontId::new(self.font_size.max(6.0), self.face().0)
    }

    /// The egui family of the object's font, and whether its bold and
    /// italic are faked ([`crate::fonts::family`]).
    fn face(&self) -> (egui::FontFamily, bool, bool) {
        crate::fonts::family(self.family.as_deref(), self.bold, self.italic)
    }

    /// Paints background and borders.
    pub fn paint_box(&self, painter: &egui::Painter, r: Rect) {
        let rad = self.corners();
        if let Some(bg) = self.background {
            painter.rect_filled(r, rad, bg);
        }
        if let Some(g) = &self.gradient {
            g.fill(painter, r, self.radius);
        }
        stroke_sides(painter, r, rad, self.borders);
        let [t, ri, b, le] = self.borders.map(|s| s.0);
        let inner = Rect::from_min_max(r.min + Vec2::new(le, t), r.max - Vec2::new(ri, b));
        stroke_sides(painter, inner, rad, self.inner_borders);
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

    /// Area inside the padding.
    pub fn content_rect(&self, r: Rect) -> Rect {
        let [t, ri, b, le] = self.padding;
        Rect::from_min_max(r.min + Vec2::new(le, t), r.max - Vec2::new(ri, b))
    }

    /// Paints text aligned inside the content area.
    pub fn paint_text(&self, painter: &egui::Painter, r: Rect, text: &str) {
        self.paint_text_ink(painter, r, text);
    }

    /// [`Self::paint_text`], returning where its glyphs' ink is (in `r`).
    pub fn paint_text_ink(&self, painter: &egui::Painter, r: Rect, text: &str) -> Rect {
        self.paint_text_in(painter, r, r, text, false)
    }

    /// [`Self::paint_text_ink`] clipped to `clip`; with `wrap` (LAY-09
    /// v1.7 §2.5, P09) broken between words to the content width, the
    /// lines after the first that pass the content's bottom not drawn.
    fn paint_text_in(
        &self,
        painter: &egui::Painter,
        r: Rect,
        clip: Rect,
        text: &str,
        wrap: bool,
    ) -> Rect {
        let c = self.content_rect(r);
        let x = [c.left(), c.center().x, c.right()][self.align as usize];
        let y = [c.top(), c.center().y, c.bottom()][self.valign as usize];
        let anchor = egui::Align2([
            [egui::Align::Min, egui::Align::Center, egui::Align::Max][self.align as usize],
            [egui::Align::Min, egui::Align::Center, egui::Align::Max][self.valign as usize],
        ]);
        let (_, fake_bold, fake_italic) = self.face();
        let mut job = egui::text::LayoutJob::simple(
            text.replace('\r', "\n"),
            self.font(),
            self.color,
            if wrap { c.width() } else { f32::INFINITY },
        );
        if let Some(s) = job.sections.first_mut() {
            s.format.italics = fake_italic;
        }
        job.halign = anchor.x();
        let galley = painter.layout_job(job);
        let mut at = anchor.anchor_size(egui::pos2(x, y), galley.size());
        // Wrapped text that does not fit starts at the top (P09).
        if wrap && galley.size().y > c.height() {
            at = at.translate(Vec2::new(0.0, c.top() - at.top()));
        }
        let pos = at.min - galley.rect.min.to_vec2();
        let clip = if wrap {
            let rows = galley.rows.iter().map(|row| pos.y + row.rect().bottom());
            fitting(clip, rows, c.bottom())
        } else {
            clip
        };
        let p = painter.with_clip_rect(clip);
        // A font without a bold face: bold text is drawn twice.
        if fake_bold {
            p.galley(pos + Vec2::new(0.6, 0.0), galley.clone(), self.color);
        }
        let mut ink = Rect::NOTHING;
        for row in &galley.rows {
            for gl in row.row.glyphs.iter().filter(|g| !g.uv_rect.is_nothing()) {
                let m = pos + row.pos.to_vec2() + gl.pos.to_vec2() + gl.uv_rect.offset;
                ink = ink.union(Rect::from_min_size(m.round(), gl.uv_rect.size));
            }
        }
        p.galley(pos, galley, self.color);
        ink.intersect(clip)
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
        // text read from a file runs out of the box across.
        let clip = if o.wraps() == Some(false) {
            r.expand2(Vec2::new(r.width() + 1e4, 0.0))
        } else {
            r
        };
        self.paint_styled_in(painter, r, clip, o, f);
    }

    /// [`Self::paint_styled`], returning its ink for plain text (styled
    /// runs: nothing).
    // ponytail: styled runs report no ink; add when a sheet measures one.
    pub fn paint_styled_ink(
        &self,
        painter: &egui::Painter,
        r: Rect,
        o: &fmp12::layouts::LayoutObject,
        f: impl Fn(&str) -> String,
    ) -> Rect {
        self.paint_styled_in(painter, r, r, o, f)
    }

    /// [`Self::paint_styled_ink`] clipped to `clip`. LAY-09 v1.7 §2.5
    /// (P09): a text read with bit `02` wraps inside the content width;
    /// without a stored 7.1, one line per paragraph as before.
    fn paint_styled_in(
        &self,
        painter: &egui::Painter,
        r: Rect,
        clip: Rect,
        o: &fmp12::layouts::LayoutObject,
        f: impl Fn(&str) -> String,
    ) -> Rect {
        let text = o.text.as_deref().unwrap_or("");
        let runs = (o.char_runs(), o.paragraph_aligns());
        let wrap = o.wraps() == Some(true);
        self.paint_runs_in(painter, (r, clip), text, (&runs.0, &runs.1), wrap, f)
    }

    /// APP-11: a styled field value drawn with its runs (only the
    /// attributes its masks set; [`fmp12::layouts::value_char_runs`]).
    pub fn paint_value(&self, painter: &egui::Painter, r: Rect, s: &engine::Styled) {
        let runs = fmp12::layouts::value_char_runs(s);
        let aligns = fmp12::layouts::value_paragraph_aligns(s);
        self.paint_runs_in(
            painter,
            (r, r),
            &s.text,
            (&runs, &aligns),
            false,
            str::to_string,
        );
    }

    /// APP-11: the field editor's layouter for a styled value: its runs
    /// fitted to the text being typed, with no case change (the cursor
    /// counts the characters typed).
    pub fn value_layouter(
        &self,
        st: engine::Styled,
    ) -> impl FnMut(&egui::Ui, &dyn egui::TextBuffer, f32) -> std::sync::Arc<egui::Galley> + '_
    {
        let h = [egui::Align::Min, egui::Align::Center, egui::Align::Max][self.align as usize];
        move |ui, buf, _| {
            let text = buf.as_str();
            let st = st.fit(text).unwrap_or_else(|| engine::Styled::plain(text));
            let runs: Vec<(usize, CharStyle)> = fmp12::layouts::value_char_runs(&st)
                .into_iter()
                .map(|(p, mut c)| {
                    c.face = c.face.map(|f| f & !fmp12::layouts::face::UPPERCASE);
                    (p, c)
                })
                .collect();
            let pieces: Vec<(String, CharStyle)> = fmp12::layouts::styled_pieces(text, &runs)
                .into_iter()
                .map(|(p, c)| (p.to_string(), c))
                .collect();
            let (mut job, _) = self.styled_job(&pieces);
            job.halign = h;
            job.keep_trailing_whitespace = true;
            ui.fonts_mut(|f| f.layout_job(job))
        }
    }

    /// [`Self::paint_styled_in`] for `text` with character runs and
    /// paragraph alignments (a text object's or a field value's).
    fn paint_runs_in(
        &self,
        painter: &egui::Painter,
        (r, clip): (Rect, Rect),
        text: &str,
        (runs, aligns): (&[(usize, CharStyle)], &[u8]),
        wrap: bool,
        f: impl Fn(&str) -> String,
    ) -> Rect {
        if runs.is_empty() && aligns.iter().all(|a| *a == 0) {
            return self.paint_text_in(painter, r, clip, &f(text), wrap);
        }
        let c = self.content_rect(r);
        // Paragraphs of (text, style) pieces.
        let mut paras: Vec<Vec<(String, CharStyle)>> = vec![Vec::new()];
        for (piece, style) in fmp12::layouts::styled_pieces(text, runs) {
            for (i, line) in f(piece).split(['\r', '\n']).enumerate() {
                if i > 0 {
                    paras.push(Vec::new());
                }
                if let Some(p) = paras.last_mut() {
                    p.push((line.to_string(), style));
                }
            }
        }
        let jobs: Vec<(LayoutJob, LayoutJob, u8)> = paras
            .iter()
            .enumerate()
            .map(|(i, p)| {
                // FileMaker: 1 left, 2 centre, 3 right, 4 full (drawn left).
                let align = match aligns.get(i).copied().unwrap_or(0) {
                    0 => self.align,
                    2 => 1,
                    3 => 2,
                    _ => 0,
                };
                let (mut job, mut bold) = self.styled_job(p);
                if wrap {
                    let h = [egui::Align::Min, egui::Align::Center, egui::Align::Max];
                    for j in [&mut job, &mut bold] {
                        j.wrap.max_width = c.width();
                        j.halign = h[align as usize];
                    }
                }
                (job, bold, align)
            })
            .collect();
        let galleys: Vec<_> = jobs
            .into_iter()
            .map(|(j, b, a)| (painter.layout_job(j), painter.layout_job(b), a))
            .collect();
        let height: f32 = galleys.iter().map(|g| g.0.size().y).sum();
        let mut y = match self.valign {
            0 => c.top(),
            _ if wrap && height > c.height() => c.top(),
            1 => c.center().y - height / 2.0,
            _ => c.bottom() - height,
        };
        let mut clip = clip;
        if wrap {
            let mut top = y;
            let mut bottoms = vec![];
            for (g, _, _) in &galleys {
                let dy = top - g.rect.min.y;
                bottoms.extend(g.rows.iter().map(|row| dy + row.rect().bottom()));
                top += g.size().y;
            }
            clip = fitting(clip, bottoms, c.bottom());
        }
        let p = painter.with_clip_rect(clip);
        for (g, bold, align) in galleys {
            let w = g.size().x;
            let x = [c.left(), c.center().x - w / 2.0, c.right() - w][align as usize];
            let pos = egui::pos2(x, y) - g.rect.min.to_vec2();
            // Fonts without a bold face: bold pieces are drawn twice.
            p.galley(pos + Vec2::new(0.6, 0.0), bold, self.color);
            y += g.size().y;
            p.galley(pos, g, self.color);
        }
        Rect::NOTHING
    }

    /// The layout job of one paragraph, and a copy where only its pieces
    /// in a font without a bold face are visible.
    fn styled_job(&self, pieces: &[(String, CharStyle)]) -> (LayoutJob, LayoutJob) {
        use fmp12::layouts::face;
        let mut job = LayoutJob::default();
        let mut bold = LayoutJob::default();
        for (s, st) in pieces {
            let f = st.face.unwrap_or(
                if self.bold { face::BOLD } else { 0 } | if self.italic { face::ITALIC } else { 0 },
            );
            let on = |bit: u16| f & bit != 0;
            let family = st
                .font
                .and_then(|id| print::look::family(&self.fonts, id as i64))
                .or_else(|| self.family.clone());
            let (family, fake_bold, fake_italic) =
                crate::fonts::family(family.as_deref(), on(face::BOLD), on(face::ITALIC));
            let size = st.size.map_or(self.font_size, f32::from).max(4.0);
            let color = st.color.map_or(self.color, |[r, g, b, a]| {
                Color32::from_rgba_unmultiplied(r, g, b, a)
            });
            let line = Stroke::new((size / 14.0).max(1.0), color);
            let script = on(face::SUPERSCRIPT) || on(face::SUBSCRIPT);
            let mut fmt = egui::TextFormat {
                font_id: egui::FontId::new(if script { size * 0.6 } else { size }, family),
                color,
                italics: fake_italic,
                underline: if on(face::UNDERLINE | face::WORD_UNDERLINE | face::DOUBLE_UNDERLINE) {
                    line
                } else {
                    Stroke::NONE
                },
                strikethrough: if on(face::STRIKETHROUGH) {
                    line
                } else {
                    Stroke::NONE
                },
                background: if on(face::HIGHLIGHT) {
                    Color32::YELLOW
                } else {
                    Color32::TRANSPARENT
                },
                line_height: Some(size * 1.2),
                ..Default::default()
            };
            // Small text on the row's top reads as superscript (egui
            // aligns pieces on their bottom otherwise).
            if on(face::SUPERSCRIPT) {
                fmt.valign = egui::Align::Min;
            }
            // Condense and Extend: CAL-11's CSS (∓2 px letter spacing).
            if on(face::CONDENSE) {
                fmt.extra_letter_spacing = -2.0;
            } else if on(face::EXTEND) {
                fmt.extra_letter_spacing = 2.0;
            }
            let title = face::UPPERCASE | face::LOWERCASE;
            let s = if f & title == title {
                title_case(s)
            } else if on(face::UPPERCASE) || on(face::SMALL_CAPS) {
                s.to_uppercase()
            } else if on(face::LOWERCASE) {
                s.to_lowercase()
            } else {
                s.clone()
            };
            job.append(&s, 0.0, fmt.clone());
            if !fake_bold {
                fmt.color = Color32::TRANSPARENT;
                fmt.underline = Stroke::NONE;
                fmt.strikethrough = Stroke::NONE;
                fmt.background = Color32::TRANSPARENT;
            }
            bold.append(&s, 0.0, fmt);
        }
        job.wrap.max_width = f32::INFINITY;
        bold.wrap.max_width = f32::INFINITY;
        (job, bold)
    }
}

/// `clip` cut below the last row (row bottoms in order) that ends above
/// `bottom`, the first row always kept (LAY-09 v1.7 §2.5, P09: wrapped
/// lines past the bottom are not drawn).
fn fitting(clip: Rect, rows: impl IntoIterator<Item = f32>, bottom: f32) -> Rect {
    let end = rows
        .into_iter()
        .enumerate()
        .take_while(|&(i, b)| i == 0 || b <= bottom + 0.5)
        .last()
        .map_or(clip.bottom(), |(_, b)| b);
    Rect::from_min_max(clip.min, egui::pos2(clip.max.x, clip.max.y.min(end)))
}

/// Strokes the sides of `r` inside it: top, right, bottom, left.
fn stroke_sides(painter: &egui::Painter, r: Rect, rad: CornerRadius, sides: [(f32, Color32); 4]) {
    let [t, ri, b, le] = sides;
    if sides.iter().all(|s| s == &t) && t.0 > 0.0 {
        painter.rect_stroke(r, rad, Stroke::new(t.0, t.1), StrokeKind::Inside);
        return;
    }
    let side = |w: (f32, Color32), a: egui::Pos2, z: egui::Pos2| {
        if w.0 > 0.0 {
            painter.line_segment([a, z], Stroke::new(w.0, w.1));
        }
    };
    side(t, r.left_top(), r.right_top());
    side(ri, r.right_top(), r.right_bottom());
    side(b, r.left_bottom(), r.right_bottom());
    side(le, r.left_top(), r.left_bottom());
}

/// *Nom propre*: each word's first letter upper case, the rest lower.
fn title_case(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut start = true;
    for c in s.chars() {
        if start {
            out.extend(c.to_uppercase());
        } else {
            out.extend(c.to_lowercase());
        }
        start = !c.is_alphanumeric();
    }
    out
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

    /// LAY-04: a field's local fill saved as style « St1 » into
    /// BaseCraft's theme (`save_style_to_theme`) colours another field
    /// given that style; a third field keeps the theme's white.
    #[test]
    fn saved_style_reaches_other_objects() {
        use fmstore::layouts::{self as fl, Bounds, Prop};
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
        let mut red = Store::default_for(th::CLASS_FIELD);
        red.local
            .insert(fl::PROP_FILL, Prop::Color([1.0, 0.0, 0.0, 1.0]));
        th::set_object_style(&mut f, l, ids[0], &red, who, st).unwrap();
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
        assert_eq!(look(ids[0]).background, Some(Color32::RED));
        assert_eq!(look(ids[1]).background, Some(Color32::RED));
        assert_eq!(look(ids[2]).background, Some(Color32::WHITE));
        assert_eq!(look(ids[2]).borders, [(1.0, Color32::from_gray(153)); 4]);
    }
}
