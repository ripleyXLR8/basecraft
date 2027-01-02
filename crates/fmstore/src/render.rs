//! LAY-08 v1.1 (partial): drawing a layout in Browse mode, as a display
//! list independent of any UI.
//!
//! [`render_layout`] turns a layout's objects and the values they show
//! into [`DisplayItem`]s: [`crate::pdf::Shape`]s in layout points (= pixels
//! at 100 %, §2.1), in drawing order, each with its clip. The app
//! rasterises them; the same shapes can go to [`crate::pdf`].
//!
//! Rules (§2.2–2.6):
//! - **Box.** A [`Shape::Path`] `Rect` filling the object's bounds, with
//!   PDF's semantics (PRN-02 §2.8.3): the border lies *inside* the bounds
//!   (pixels `left` … `right − 1`), the fill inside the border. Rounded
//!   corners are the arc of [`RoundRect`] inscribed in the bounds; the
//!   border is the ring between [`ring`]'s two outlines. Coverage
//!   (antialiasing) is the rasteriser's job.
//! - **Text box** (§2.6) = the bounds minus the border width minus the
//!   padding ([`RenderStyle::pad_left`] … `pad_bottom`, points; the
//!   inspector's default is left 6, top 3, right 6, bottom 2). Text wraps
//!   between words to its width; a word longer than the line is cut
//!   between two letters, no hyphen ([`pdf::wrap_runs_split`]). One
//!   [`Shape::Block`] per shown line, `wrap` off, clipped to the text box
//!   across (a box narrower than a glyph shows a slice of it) and at its
//!   bottom. Every line that begins in the text box is shown (FileMaker
//!   Pro 26.0.1): a one-line field shows its first wrapped line, with no
//!   ellipsis.
//! - **Vertical alignment** ([`VAlign`]): the lines' block (`n × p`)
//!   starts at the text box's top, is centred in it, or ends at its
//!   bottom. 🔸 When it does not fit, every alignment starts at the top.
//! - 🔸 **Baseline** (fitted from font metrics; §5 leaves it open): line
//!   pitch `p = leading × size` (1.25, PRN-02); the line box is `p` high,
//!   the font's ascent + descent centred in it (half-leading), so
//!   `baseline = line top + (p − (asc − desc)) / 2 + asc`. Arial 12 (asc
//!   0.905, desc 0.212 em) puts the caps (0.716 em) at line top + 3.07
//!   and the descenders (0.21 em) at + 14.2: ink y = border + top
//!   padding plus ≈ 3, as measured (§2.6: 7, 8, 10, 14 for border 1, 2,
//!   4 and top padding 10). A block's baseline is its top + the first run's ascent
//!   (PRN-02).
//! - **Ink.** The first glyph's ink is at the text box's left + the
//!   glyph's left side bearing (glyf xMin, [`text_ink`]): border + left
//!   padding + ≈ 0.6 (Arial `C`) → `L + 8` for border 1, padding 6.
//! - **Order.** List order; a later object covers an earlier one.
//! - **Portal.** Its box, then `rows` row bands of `(height − 2 border) /
//!   rows` inside the border, [`RenderStyle::alt_fill`] on rows 1, 3, 5…
//!   (every row, with or without a related record), then its inner
//!   objects (flag `IN_PORTAL`, within its bounds) once per related
//!   record, moved down by the row height. With
//!   [`RenderStyle::scroll_bar`] (§2.6), inside the border at the right:
//!   a 1 pt rule in the border colour and a 16 pt track, drawn even when
//!   every record fits; the rows stop at the rule. 🔸 The thumb is not
//!   drawn (track only), nor the arrows.
//!
//! Style values are inputs ([`RenderStyle`]); [`RenderStyle::basecraft`]
//! gives BaseCraft's own defaults (colours from
//! [`crate::themes::neutral_styles`]).
//!
//! 🔸 Not drawn: scroll bar thumbs and arrows, containers, charts, tab /
//! slide controls' panels (drawn as boxes), repetitions.

use fmfind::RecordId;

use crate::layouts::{Bounds, OBJ_LINE, OBJ_PORTAL, Object, PROP_FILL, PROP_TEXT_COLOR, Prop};
use crate::pdf::{
    self, Align, Dash, Geometry, LEADING, Run, Shape, Stroke, TextBlock, TrueType, run_advance,
};
use crate::themes::{neutral_styles, style_class};

/// One drawn shape, in layout points, clipped to `clip`.
#[derive(Debug, Clone, PartialEq)]
pub struct DisplayItem {
    /// The object it comes from.
    pub object: u32,
    pub clip: Bounds,
    pub shape: Shape,
}

/// The style an object is drawn with.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RenderStyle {
    /// Opaque fill inside the border.
    pub fill: Option<[f64; 3]>,
    /// Border (lines: the line itself).
    pub border: Option<Stroke>,
    /// Corner radius of the outer edge, points.
    pub radius: f64,
    /// Index in the fonts given to [`render_layout`].
    pub font: usize,
    pub size: f64,
    pub text_rgb: [f64; 3],
    pub align: Align,
    pub valign: VAlign,
    /// Padding (the inspector's *Espacement*) inside the border, points.
    pub pad_left: f64,
    pub pad_top: f64,
    pub pad_right: f64,
    pub pad_bottom: f64,
    /// Line pitch, × size.
    pub leading: f64,
    /// The line FileMaker makes of the text's font ([`pdf::line`]), which
    /// says where each baseline is.
    pub line: Option<pdf::Line>,
    /// A portal's alternate row fill (rows 1, 3, 5…).
    pub alt_fill: Option<[f64; 3]>,
    /// A portal's vertical scroll bar (portal setup; its flag bit is not
    /// specified, LAY-02 🔸, so the caller says).
    pub scroll_bar: bool,
    /// LAY-09 v1.7 §2.5 (P09): a text object read without bits `02` and
    /// `08` of 7.1: its text is not wrapped, one line per paragraph, and
    /// runs out of the box across (Browse mode).
    pub one_line: bool,
}

/// Vertical alignment of the text in its text box (§2.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum VAlign {
    #[default]
    Top,
    Middle,
    Bottom,
}

/// §2.6: a portal scroll bar's width inside the border: a 1 pt rule and
/// a 16 pt track.
pub const PORTAL_SCROLL_BAR: f64 = 17.0;
/// The scroll bar's track colour (BaseCraft's own; not measured).
pub const SCROLL_TRACK: [f64; 3] = [0.94, 0.94, 0.94];

/// BaseCraft's own field border: 1 pt mid grey, radius 2.
pub const BASECRAFT_BORDER: Stroke = Stroke {
    width: 1.0,
    rgb: [0.6, 0.6, 0.6],
};
pub const BASECRAFT_RADIUS: f64 = 2.0;
/// BaseCraft's own padding, points: left/right, top/bottom.
pub const BASECRAFT_PAD_X: f64 = 3.0;
pub const BASECRAFT_PAD_Y: f64 = 1.5;

impl RenderStyle {
    /// BaseCraft's default for an object of `kind`: fill and text colour
    /// from [`neutral_styles`]; a border on fields and portals, a 1 pt
    /// line in the text colour on lines; 12 pt, font 0.
    pub fn basecraft(kind: u64) -> Self {
        let class = style_class(kind);
        let styles = neutral_styles();
        let st = styles.iter().find(|s| Some(s.class) == class);
        let color = |p| match st.and_then(|s| s.props.get(&p)) {
            Some(Prop::Color([r, g, b, a])) if *a > 0.0 => Some([*r, *g, *b]),
            _ => None,
        };
        let text_rgb = color(PROP_TEXT_COLOR).unwrap_or([0.0; 3]);
        let boxed = matches!(class, Some(c) if (crate::themes::CLASS_FIELD..=crate::themes::CLASS_RADIO).contains(&c))
            || kind == OBJ_PORTAL;
        Self {
            fill: color(PROP_FILL),
            border: if kind == OBJ_LINE {
                Some(Stroke {
                    width: 1.0,
                    rgb: text_rgb,
                })
            } else {
                boxed.then_some(BASECRAFT_BORDER)
            },
            radius: if kind == OBJ_PORTAL || !boxed {
                0.0
            } else {
                BASECRAFT_RADIUS
            },
            font: 0,
            size: 12.0,
            text_rgb,
            align: Align::Left,
            valign: VAlign::Top,
            pad_left: BASECRAFT_PAD_X,
            pad_top: BASECRAFT_PAD_Y,
            pad_right: BASECRAFT_PAD_X,
            pad_bottom: BASECRAFT_PAD_Y,
            leading: LEADING,
            line: None,
            alt_fill: None,
            scroll_bar: false,
            one_line: false,
        }
    }

    fn border_width(&self) -> f64 {
        self.border.map_or(0.0, |b| b.width)
    }
}

/// A rectangle with rounded corners: the arcs of `radius` inscribed in
/// `bounds` (the corner itself stays outside).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RoundRect {
    pub bounds: Bounds,
    pub radius: f64,
}

impl RoundRect {
    /// Whether point (`x`, `y`) is inside (edges included).
    pub fn contains(&self, x: f64, y: f64) -> bool {
        let b = &self.bounds;
        if x < b.left || x > b.right || y < b.top || y > b.bottom {
            return false;
        }
        let (w, h) = (b.right - b.left, b.bottom - b.top);
        let [r, ..] = pdf::reduced_radii(w, h, [self.radius; 4]);
        let cx = x.clamp(b.left + r, b.right - r);
        let cy = y.clamp(b.top + r, b.bottom - r);
        (x - cx).powi(2) + (y - cy).powi(2) <= r * r + 1e-9
    }
}

/// A box's border ring: outer outline (the bounds) and inner outline
/// (inset by the border width, radius reduced by it), as PRN-02 §2.8.3.
/// The fill covers the inner outline.
pub fn ring(bounds: Bounds, radius: f64, width: f64) -> (RoundRect, RoundRect) {
    let (w, h) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
    let [radius, ..] = pdf::reduced_radii(w, h, [radius; 4]);
    let inner = Bounds {
        top: bounds.top + width,
        left: bounds.left + width,
        bottom: bounds.bottom - width,
        right: bounds.right - width,
    };
    (
        RoundRect { bounds, radius },
        RoundRect {
            bounds: inner,
            radius: (radius - width).max(0.0),
        },
    )
}

/// The ink box of `run` drawn from `x` on `baseline` (union of its glyph
/// boxes), `None` for no ink.
pub fn text_ink(tt: &TrueType, run: &Run, x: f64, baseline: f64) -> Option<Bounds> {
    let k = run.size / f64::from(tt.units);
    let mut pen = x;
    let mut ink: Option<Bounds> = None;
    for c in run.text.chars() {
        if let Some([x0, y0, x1, y1]) = tt.glyph_box(tt.glyph(c)) {
            let g = Bounds {
                left: pen + f64::from(x0) * k,
                right: pen + f64::from(x1) * k,
                top: baseline - f64::from(y1) * k,
                bottom: baseline - f64::from(y0) * k,
            };
            ink = Some(match ink {
                None => g,
                Some(i) => Bounds {
                    left: i.left.min(g.left),
                    right: i.right.max(g.right),
                    top: i.top.min(g.top),
                    bottom: i.bottom.max(g.bottom),
                },
            });
        }
        pen += run_advance(tt, run, c);
    }
    ink
}

/// A line block's baseline (its top + the largest ascent of its runs).
pub fn baseline(b: &TextBlock, fonts: &[TrueType]) -> f64 {
    let asc = |r: &Run| {
        fonts
            .get(r.font)
            .map_or(0.0, |f| f64::from(f.ascent) * r.size / f64::from(f.units))
    };
    b.bounds.top + b.runs.iter().map(asc).fold(0.0, f64::max)
}

/// `run` cut where its font lacks a character and another of `fonts` has
/// it: one run per font, in order.
fn by_font(run: &Run, text: impl Iterator<Item = char>, fonts: &[TrueType]) -> Vec<Run> {
    let mut out: Vec<Run> = vec![];
    for c in text {
        let has = |i: &usize| fonts.get(*i).is_some_and(|f| f.glyph(c) != 0);
        let last = out.last().map(|r| r.font);
        let font = match last {
            Some(f) if pdf::ignorable(c) => f,
            _ if has(&run.font) => run.font,
            _ => (0..fonts.len()).find(has).unwrap_or(run.font),
        };
        match out.last_mut() {
            Some(r) if r.font == font => r.text.push(c),
            _ => out.push(Run {
                text: c.into(),
                font,
                ..run.clone()
            }),
        }
    }
    out
}

/// §2: the display list of one record.
/// - `values(record, object)`: what an object shows (a field's value, a
///   text object's or button's text), `None` for nothing;
/// - `portal_rows(portal)`: the related records it shows, in order, from
///   its first visible row;
/// - `style(object)`: its resolved style (theme, local, conditional).
pub fn render_layout(
    objects: &[Object],
    values: &dyn Fn(RecordId, &Object) -> Option<String>,
    record: RecordId,
    portal_rows: &dyn Fn(&Object) -> Vec<RecordId>,
    fonts: &[TrueType],
    style: &dyn Fn(&Object) -> RenderStyle,
) -> Vec<DisplayItem> {
    let mut out = vec![];
    for o in objects.iter().filter(|o| !o.in_portal()) {
        let Some(b) = o.bounds else { continue };
        let st = style(o);
        if o.kind == OBJ_LINE {
            out.push(DisplayItem {
                object: o.id,
                clip: b,
                shape: Shape::Path {
                    bounds: b,
                    geometry: Geometry::Line,
                    fill: None,
                    stroke: st.border,
                    dash: Dash::Solid,
                },
            });
            continue;
        }
        draw_object(&mut out, o, b, &st, values(record, o), fonts);
        let Some(p) = o.portal.filter(|_| o.kind == OBJ_PORTAL) else {
            continue;
        };
        let rows = p.rows.unwrap_or(1.0).max(1.0).floor();
        let bw = st.border_width();
        let row_h = (b.bottom - b.top - 2.0 * bw) / rows;
        let rows_right = b.right
            - bw
            - if st.scroll_bar {
                PORTAL_SCROLL_BAR
            } else {
                0.0
            };
        let band = |k: f64| Bounds {
            top: b.top + bw + k * row_h,
            bottom: b.top + bw + (k + 1.0) * row_h,
            left: b.left + bw,
            right: rows_right,
        };
        if st.scroll_bar {
            // §2.6: rule, then track, always drawn. 🔸 Thumb: not drawn
            // (track only); arrows not drawn.
            let rule = st.border.map_or([0.6; 3], |s| s.rgb);
            for (left, right, rgb) in [
                (rows_right, rows_right + 1.0, rule),
                (rows_right + 1.0, b.right - bw, SCROLL_TRACK),
            ] {
                let r = Bounds {
                    top: b.top + bw,
                    bottom: b.bottom - bw,
                    left,
                    right,
                };
                out.push(DisplayItem {
                    object: o.id,
                    clip: r,
                    shape: Shape::Path {
                        bounds: r,
                        geometry: Geometry::Rect { radius: 0.0 },
                        fill: Some(rgb),
                        stroke: None,
                        dash: Dash::Solid,
                    },
                });
            }
        }
        if let Some(c) = st.alt_fill {
            for k in (0..rows as usize).step_by(2) {
                let r = band(k as f64);
                out.push(DisplayItem {
                    object: o.id,
                    clip: r,
                    shape: Shape::Path {
                        bounds: r,
                        geometry: Geometry::Rect { radius: 0.0 },
                        fill: Some(c),
                        stroke: None,
                        dash: Dash::Solid,
                    },
                });
            }
        }
        let inner: Vec<&Object> = objects
            .iter()
            .filter(|i| i.in_portal() && i.bounds.is_some_and(|ib| inside(&ib, &b)))
            .collect();
        for (k, rec) in portal_rows(o).into_iter().take(rows as usize).enumerate() {
            let dy = k as f64 * row_h;
            for i in &inner {
                let Some(ib) = i.bounds else { continue };
                let moved = Bounds {
                    top: ib.top + dy,
                    bottom: ib.bottom + dy,
                    ..ib
                };
                draw_object(&mut out, i, moved, &style(i), values(rec, i), fonts);
            }
        }
    }
    out
}

fn inside(a: &Bounds, b: &Bounds) -> bool {
    a.left >= b.left && a.right <= b.right && a.top >= b.top && a.bottom <= b.bottom
}

/// A box, then its text lines.
fn draw_object(
    out: &mut Vec<DisplayItem>,
    o: &Object,
    b: Bounds,
    st: &RenderStyle,
    text: Option<String>,
    fonts: &[TrueType],
) {
    if st.fill.is_some() || st.border.is_some() {
        out.push(DisplayItem {
            object: o.id,
            clip: b,
            shape: Shape::Path {
                bounds: b,
                geometry: Geometry::Rect { radius: st.radius },
                fill: st.fill,
                stroke: st.border,
                dash: Dash::Solid,
            },
        });
    }
    let Some(text) = text.filter(|t| !t.is_empty()) else {
        return;
    };
    let Some(tt) = fonts.get(st.font) else { return };
    let bw = st.border_width();
    let em = st.size;
    // §2.6: the text box = bounds − border − padding.
    let area = Bounds {
        left: b.left + bw + st.pad_left,
        right: b.right - bw - st.pad_right,
        top: b.top + bw + st.pad_top,
        bottom: b.bottom - bw - st.pad_bottom,
    };
    let mut run = Run::new(&text, st.font, st.size);
    run.rgb = st.text_rgb;
    let block = TextBlock {
        bounds: area,
        runs: by_font(&run, text.chars(), fonts),
        align: st.align,
        wrap: !st.one_line,
    };
    let units = f64::from(tt.units);
    let (asc, desc) = (
        f64::from(tt.ascent) * em / units,
        f64::from(tt.descent) * em / units,
    );
    let pitch = st.leading * em;
    let adv = |r: &Run, c: char| fonts.get(r.font).map_or(0.0, |f| run_advance(f, r, c));
    let lines = pdf::wrap_runs_split(&block, adv, !st.one_line);
    // Vertical alignment; 🔸 overflowing text shows from the top.
    // FileMaker's last line is at least as high as it is single-spaced.
    let more = st.line.map_or(0.0, |line| (line.height() - pitch).max(0.0));
    let free = area.bottom - area.top - lines.len() as f64 * pitch - more;
    let top = area.top
        + match st.valign {
            _ if free < 0.0 => 0.0,
            VAlign::Top => 0.0,
            VAlign::Middle => free / 2.0,
            VAlign::Bottom => free,
        };
    // PRN-02 v1.9 §2.1a (F35): one centred line sits in the PDF's line
    // box ([`pdf::line_box`]). Top, bottom and several lines keep the 🔸
    // half-leading model (module notes): the line box at the bottom puts
    // a 12-point descender one row below LAY-08 G11; at 16 points the
    // half-leading bottom baseline is 0.46 above F35's.
    let first = match (st.line, st.valign) {
        (Some(line), _) => top + line.ascent,
        (None, VAlign::Middle) if lines.len() == 1 && free >= 0.0 => {
            let (lbox, base) = pdf::line_box(asc, -desc);
            area.top + (area.bottom - area.top - lbox) / 2.0 + base
        }
        _ => top + (pitch - (asc - desc)) / 2.0 + asc,
    };
    // Glyphs are clipped to the text box; a one-line text runs out of the
    // box across (P09).
    let out_of_box = if st.one_line {
        b.right - b.left + 1e4
    } else {
        0.0
    };
    let clip = Bounds {
        top: b.top + bw,
        bottom: area.bottom,
        left: area.left - out_of_box,
        right: area.right + out_of_box,
    };
    for (i, line) in lines.iter().enumerate() {
        let fi = i as f64;
        if i > 0 && top + fi * pitch >= area.bottom {
            break;
        }
        let base = first + fi * pitch;
        // In a text object that does not wrap, FileMaker Pro 26.0.1 counts
        // the spaces at the end of a line.
        let end = line.iter().rev().take_while(|x| st.one_line && x.1 == ' ');
        let spaces = end.filter_map(|x| block.runs.get(x.0)).map(|r| adv(r, ' '));
        let mut b = TextBlock {
            bounds: Bounds {
                top: 0.0,
                right: area.right - spaces.sum::<f64>(),
                ..area
            },
            runs: by_font(&run, line.iter().map(|x| x.1), fonts),
            align: st.align,
            wrap: false,
        };
        if b.runs.is_empty() {
            // An empty line keeps its place.
            b.runs.push(Run {
                text: String::new(),
                ..run.clone()
            });
        }
        // The other fonts' characters sit on the object's own baseline.
        b.bounds.top = base - baseline(&b, fonts);
        b.bounds.bottom = b.bounds.top + pitch;
        out.push(DisplayItem {
            object: o.id,
            clip,
            shape: Shape::Block(b),
        });
    }
}
