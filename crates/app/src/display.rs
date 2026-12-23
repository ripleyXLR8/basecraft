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

use crate::look::Look;

const OVAL: u64 = 7;
const LINE: u64 = 4;
const PORTAL: u64 = 9;
const BUTTON: u64 = 10;

/// A font as both egui and the display list see it: the same face.
pub struct Font {
    /// The standalone TrueType file ([`render_layout`]'s metrics).
    data: Vec<u8>,
    family: FontFamily,
    fake_bold: bool,
    fake_italic: bool,
    /// Ascent, em.
    ascent: f64,
}

/// The face of `lk`'s font (family list, bold, italic), loaded once: the
/// installed face egui draws ([`crate::fonts::family`]), else egui's own
/// proportional font (no family, the web build, a CFF face).
fn font(lk: &Look) -> Arc<Font> {
    type Key = (Option<String>, bool, bool);
    static CACHE: OnceLock<Mutex<HashMap<Key, Arc<Font>>>> = OnceLock::new();
    let key = (lk.family.clone(), lk.bold, lk.italic);
    let cache = CACHE.get_or_init(Default::default);
    if let Some(f) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return f;
    }
    let (bold, italic) = (lk.bold, lk.italic);
    let installed = lk.family.as_deref().and_then(|list| {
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
    let ascent = TrueType::parse(&data).map_or(0.8, |t| f64::from(t.ascent) / f64::from(t.units));
    let f = Arc::new(Font {
        data,
        family,
        fake_bold,
        fake_italic,
        ascent,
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
/// ponytail: one border for all sides (the first drawn side, outer
/// before inner); per-side widths need a per-side stroke in `pdf::Shape`.
pub fn style(lk: &Look, kind: u64) -> RenderStyle {
    let side = lk
        .borders
        .iter()
        .chain(&lk.inner_borders)
        .find(|(w, c)| *w > 0.0 && c.a() > 0)
        .map(|(w, c)| pdf::Stroke {
            width: f64::from(*w),
            rgb: rgb(*c),
        });
    let [top, right, bottom, left] = lk.padding.map(f64::from);
    RenderStyle {
        // A gradient is painted under the box instead ([`draw`]).
        fill: lk.background.filter(|_| lk.gradient.is_none()).map(rgb),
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
        leading: pdf::LEADING,
        // ponytail: the theme's alternate row state is not decoded: not
        // drawn. The portal's scroll bar is set by [`render`].
        alt_fill: None,
        scroll_bar: false,
        one_line: false,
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

fn rect(b: &Bounds) -> Rect {
    Rect::from_min_max(
        egui::pos2(b.left as f32, b.top as f32),
        egui::pos2(b.right as f32, b.bottom as f32),
    )
}

/// LAY-08's display list of object `o` at `r` (screen points) showing
/// `text`, and the font its text items use (index 0).
pub fn render(
    o: &LayoutObject,
    lk: &Look,
    r: Rect,
    text: Option<&str>,
) -> (Vec<DisplayItem>, Arc<Font>) {
    let f = font(lk);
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
    let fonts: Vec<TrueType> = TrueType::parse(&f.data).into_iter().collect();
    let mut st = style(lk, o.kind);
    // LAY-09 v1.7 §2.5 (P09): without bit 02 a text read from a file
    // stays on one line; BaseCraft's own (no 7.1) wraps as before.
    st.one_line = o.wraps() == Some(false);
    // A button's one-word label too wide for its text box runs into the
    // padding, centred on it (CSS: a word is not broken), as long as it
    // fits inside the border; LAY-08 would cut it ("Id" drawn "I").
    if let (BUTTON, Some(t), Some(tt)) = (o.kind, text, fonts.first())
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
        &|_, _| text.map(str::to_string),
        0,
        &|_| vec![],
        &fonts,
        &|_| st,
    );
    // The display list draws boxes; an oval is its box's ellipse; LAY-14
    // §2.2: corners of their own.
    let round = lk.radii.iter().any(|r| *r != lk.radius);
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
    (items, f)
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
    if boxed && let Some(g) = &lk.gradient {
        g.fill(painter, r, lk.radius);
    }
    let (items, f) = render(o, lk, r, text);
    for it in items
        .iter()
        .filter(|it| boxed || matches!(it.shape, Shape::Block(_)))
    {
        paint(painter, it, std::slice::from_ref(&f));
    }
}

/// A graphic object's picture, as a display list image.
pub fn image(painter: &egui::Painter, o: &LayoutObject, r: Rect, data: &[u8]) {
    let it = DisplayItem {
        object: o.id as u32,
        clip: bounds(r),
        shape: Shape::Image {
            bounds: bounds(r),
            data: data.to_vec(),
        },
    };
    paint(painter, &it, &[]);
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

/// Where a one-line editor for `o` goes: across the text box, on the line
/// box of the first line LAY-08 draws for `text` (an empty text as one
/// line), so that the editor's text sits where the painted text was.
pub fn edit_rect(o: &LayoutObject, lk: &Look, r: Rect, text: &str) -> Rect {
    let tb = text_box(lk, o.kind, r);
    let shown = if text.is_empty() { "X" } else { text };
    let (items, f) = render(o, lk, r, Some(shown));
    let Some(b) = items.iter().find_map(|it| match &it.shape {
        Shape::Block(b) => Some(b),
        _ => None,
    }) else {
        return tb;
    };
    // The block's top is the line box's top + its half-leading.
    let size = f64::from(lk.font_size.max(4.0));
    let pitch = pdf::LEADING * size;
    let (asc, desc) = TrueType::parse(&f.data).map_or((0.8 * size, -0.2 * size), |t| {
        let k = size / f64::from(t.units);
        (f64::from(t.ascent) * k, f64::from(t.descent) * k)
    });
    let top = b.bounds.top - (pitch - (asc - desc)) / 2.0;
    Rect::from_min_max(
        egui::pos2(tb.left(), top as f32),
        egui::pos2(tb.right(), (top + pitch) as f32),
    )
}

/// Puts `ed` at exactly `at`: egui's theme otherwise makes a text edit at
/// least `interact_size.y` (20 pt) high, taller than a 12 pt line box.
pub fn put_editor(ui: &mut egui::Ui, at: Rect, ed: egui::TextEdit<'_>) -> egui::Response {
    let h = ui.spacing().interact_size.y;
    ui.spacing_mut().interact_size.y = 0.0;
    let resp = ui.put(at, ed);
    ui.spacing_mut().interact_size.y = h;
    resp
}

/// Paints one display item, clipped to its clip.
pub fn paint(painter: &egui::Painter, it: &DisplayItem, fonts: &[Arc<Font>]) {
    let mut clip = rect(&it.clip);
    // A horizontal or vertical line's clip has no area: its stroke's.
    if let Shape::Path {
        geometry: Geometry::Line,
        stroke: Some(s),
        ..
    } = &it.shape
    {
        clip = clip.expand(s.width as f32);
    }
    let p = painter.with_clip_rect(clip.intersect(painter.clip_rect()));
    match &it.shape {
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
            crate::container::picture(p.ctx(), &p, rect(bounds), data);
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
            for ip in paths {
                // Subpaths, curves flattened.
                let mut subs: Vec<(Vec<Pos2>, bool)> = vec![];
                for s in &ip.segs {
                    match *s {
                        Seg::Move(x, y) => subs.push((vec![pt(x, y)], false)),
                        Seg::Line(x, y) => {
                            if let Some(s) = subs.last_mut() {
                                s.0.push(pt(x, y));
                            }
                        }
                        Seg::Curve(x1, y1, x2, y2, x, y) => {
                            if let Some(s) = subs.last_mut()
                                && let Some(&from) = s.0.last()
                            {
                                let c = egui::epaint::CubicBezierShape::from_points_stroke(
                                    [from, pt(x1, y1), pt(x2, y2), pt(x, y)],
                                    false,
                                    Color32::TRANSPARENT,
                                    Stroke::NONE,
                                );
                                s.0.extend(c.flatten(Some(0.1)).into_iter().skip(1));
                            }
                        }
                        Seg::Close => {
                            if let Some(s) = subs.last_mut() {
                                s.1 = true;
                            }
                        }
                    }
                }
                for (pts, closed) in subs {
                    // ponytail: fills are convex polygons; a concave
                    // icon shape fills approximately.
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
        Shape::Rotated {
            bounds,
            tenths,
            shapes,
        } => {
            let (_, _turn) = Turn::by(painter, *tenths, rect(bounds));
            for sh in shapes {
                let it = DisplayItem {
                    object: it.object,
                    clip: *sh.bounds(),
                    shape: sh.clone(),
                };
                paint(painter, &it, fonts);
            }
        }
    }
}

/// LAY-06 v1.7 §2.5: an object drawn rotated. While the guard lives, the
/// object is painted in its unrotated rectangle; when it is dropped,
/// every shape painted since (text included) is turned about the centre,
/// by quarter turns (🔸 other angles are drawn unrotated).
pub struct Turn {
    painter: egui::Painter,
    from: usize,
    frame: Rect,
    quarters: u8,
}

impl Turn {
    /// For object `o` whose stored (rotated) rectangle is at `r`: the
    /// rectangle to paint it in, and the guard (`None` when unrotated).
    pub fn start(painter: &egui::Painter, o: &LayoutObject, r: Rect) -> (Rect, Option<Turn>) {
        Self::by(painter, fmstore::themes::style_rotation(&o.style_raw), r)
    }

    /// [`Turn::start`] for a rotation of `tenths` of a degree.
    pub fn by(painter: &egui::Painter, tenths: u64, r: Rect) -> (Rect, Option<Turn>) {
        let quarters = fmstore::layouts::clockwise_quarters(tenths).unwrap_or(0);
        if quarters == 0 {
            return (r, None);
        }
        let frame = rect(&bounds(r).unrotated(tenths));
        let layer = painter.layer_id();
        let from = painter
            .ctx()
            .graphics(|g| g.get(layer).map_or(0, |l| l.next_idx().0));
        let t = Turn {
            painter: painter.clone(),
            from,
            frame,
            quarters,
        };
        (frame, Some(t))
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        use egui::epaint::Shape as S;
        let (c, q) = (self.frame.center(), self.quarters);
        // y is down: a clockwise quarter turn takes (dx, dy) to (−dy, dx).
        let pt = |p: Pos2| {
            let mut d = p - c;
            for _ in 0..q {
                d = Vec2::new(-d.y, d.x);
            }
            c + d
        };
        let rc = |r: Rect| Rect::from_two_pos(pt(r.min), pt(r.max));
        fn turn(s: &mut S, pt: &dyn Fn(Pos2) -> Pos2, rc: &dyn Fn(Rect) -> Rect, q: u8) {
            match s {
                S::Vec(v) => v.iter_mut().for_each(|s| turn(s, pt, rc, q)),
                S::Circle(c) => c.center = pt(c.center),
                S::Ellipse(e) => {
                    e.center = pt(e.center);
                    if q % 2 == 1 {
                        e.radius = Vec2::new(e.radius.y, e.radius.x);
                    }
                }
                S::LineSegment { points, .. } => points.iter_mut().for_each(|p| *p = pt(*p)),
                S::Path(p) => p.points.iter_mut().for_each(|p| *p = pt(*p)),
                S::Rect(r) => r.rect = rc(r.rect),
                S::Text(t) => {
                    t.pos = pt(t.pos);
                    t.angle += f32::from(q) * std::f32::consts::FRAC_PI_2;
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
        let (layer, outer) = (self.painter.layer_id(), self.painter.clip_rect());
        // A clip inside the object turns with it; the panel's stays.
        let frame = self.frame.expand(1.0);
        self.painter.ctx().graphics_mut(|g| {
            let list = g.entry(layer);
            for i in self.from..list.next_idx().0 {
                list.mutate_shape(egui::layers::ShapeIdx(i), |cs| {
                    cs.clip_rect = rc(cs.clip_rect.intersect(frame)).intersect(outer);
                    turn(&mut cs.shape, &pt, &rc, q);
                });
            }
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
            _ => (w, 2.0 * w),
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
/// run's baseline at the top + its ascent, aligned across the block.
fn block(p: &egui::Painter, b: &pdf::TextBlock, fonts: &[Arc<Font>]) {
    use egui::text::{LayoutJob, TextFormat};
    let mut job = LayoutJob::default();
    let mut fake_bold = false;
    for run in &b.runs {
        let f = fonts.get(run.font);
        fake_bold |= f.is_some_and(|f| f.fake_bold);
        let on = |bit: u16| run.face & bit != 0;
        let c = color(run.rgb);
        let size = run.size as f32;
        let line = Stroke::new((size / 14.0).max(1.0), c);
        let script = on(pdf::FACE_SUPERSCRIPT | pdf::FACE_SUBSCRIPT);
        let fmt = TextFormat {
            font_id: egui::FontId::new(
                if script { size * 0.6 } else { size },
                f.map_or(FontFamily::Proportional, |f| f.family.clone()),
            ),
            color: c,
            italics: f.is_some_and(|f| f.fake_italic),
            underline: if on(pdf::FACE_UNDERLINE
                | pdf::FACE_WORD_UNDERLINE
                | pdf::FACE_DOUBLE_UNDERLINE)
            {
                line
            } else {
                Stroke::NONE
            },
            strikethrough: if on(pdf::FACE_STRIKE) {
                line
            } else {
                Stroke::NONE
            },
            background: if on(pdf::FACE_HIGHLIGHT) {
                color(run.highlight)
            } else {
                Color32::TRANSPARENT
            },
            valign: if on(pdf::FACE_SUPERSCRIPT) {
                egui::Align::Min
            } else {
                egui::Align::BOTTOM
            },
            ..Default::default()
        };
        job.append(&run.text.replace('\r', "\n"), 0.0, fmt);
    }
    let r = rect(&b.bounds);
    let halign = match b.align {
        Align::Left => egui::Align::LEFT,
        Align::Center => egui::Align::Center,
        Align::Right => egui::Align::RIGHT,
    };
    if b.wrap {
        job.wrap.max_width = r.width();
        job.halign = halign;
    }
    let galley = p.layout_job(job);
    let first_base = galley
        .rows
        .first()
        .and_then(|row| row.row.glyphs.first().map(|g| row.pos.y + g.pos.y))
        .unwrap_or(0.0);
    let asc = b.runs.first().map_or(0.0, |run| {
        fonts.get(run.font).map_or(0.8, |f| f.ascent) * run.size
    });
    let x = match halign {
        egui::Align::Min => r.left() - galley.rect.min.x,
        egui::Align::Center => r.center().x - galley.rect.center().x,
        egui::Align::Max => r.right() - galley.rect.max.x,
    };
    let pos = egui::pos2(x, r.top() + asc as f32 - first_base);
    if fake_bold {
        p.galley(pos + Vec2::new(0.6, 0.0), galley.clone(), Color32::BLACK);
    }
    p.galley(pos, galley, Color32::BLACK);
}

#[cfg(test)]
mod tests {
    use super::*;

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
    /// Within a point for our metrics (top keeps the half-leading model,
    /// + 22.5); another face where Arial is missing is within a point too.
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
            let (items, f) = render(&o, &lk, r, Some(s));
            let tt = TrueType::parse(&f.data).unwrap();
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
        for (valign, want) in [(0, 22.0), (1, 36.0), (2, 50.0)] {
            let (value, ink) = place(valign, "PHX", Color32::from_gray(0x28));
            let (ph, _) = place(valign, "PB", Color32::from_gray(0xCC));
            assert!((value - want).abs() < 1.0, "F35 valign {valign}: {value}");
            assert_eq!(value, ph, "F35: placeholder on the value's rows");
            assert!((9.5..=11.5).contains(&ink), "F35 ink left {ink}");
        }
    }
}
