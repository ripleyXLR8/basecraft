//! Charts: their values from the database ([`data`]) and their drawing as
//! a list of shapes ([`shapes`]) that the app (egui) and the PDF writer
//! both paint (`crate::pdf_page`), so Browse, Preview and PDF look the same
//! (but the PDF draws a partly transparent colour opaque).
//!
//! The base look follows FileMaker Pro 26's Browse mode (measured with
//! "Solid - Flat", colour scheme Earth, transparent background): title on
//! top, legend under it, value labels on both sides of the plot, a single
//! series coloured per category, several series one colour each. The block's
//! options (CHT-02 §2.2, §2.5) are drawn as they are stored; the specs do
//! not give their exact geometry: 🔸 marks BaseCraft's plainest reading
//! (docs/GAPS.md, B13).

use engine::Database;
use fmstore::charts::{
    Background, Chart, ChartKind as Kind, LegendFrame, LegendPosition, SUB_0004, Settings, Source,
    TITLE, X_TITLE, Y_TITLE, series_name, series_related,
};
use fmstore::scripts::{Calc, SortEntry};

use crate::look::Color;

/// Helvetica advance widths (1/1000 em) for ' ' to '~', from the standard
/// font metrics.
const HELVETICA: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];

/// Width of `s` in points at `size`, for laying charts out.
/// ponytail: Helvetica's widths whatever font draws the text; bold uses
/// the regular widths plus 5 %; non-ASCII letters use an average width.
pub fn text_width(s: &str, size: f32, bold: bool) -> f32 {
    let w: u32 = s.chars().map(advance).sum();
    w as f32 * size / 1000.0 * if bold { 1.05 } else { 1.0 }
}

/// Width of `c` in 1/1000 em.
fn advance(c: char) -> u32 {
    match c as u32 {
        32..=126 => HELVETICA[c as usize - 32] as u32,
        _ => 556,
    }
}

/// A chart's values.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Data {
    pub title: String,
    pub x_title: String,
    pub y_title: String,
    /// X values as text (one per point).
    pub categories: Vec<String>,
    /// (name, values) per Y series.
    pub series: Vec<(String, Vec<f64>)>,
    /// *Bulles*: each series' own data.
    pub bubbles: Vec<Bubbles>,
}

/// One *Bulles* series' own data (CHT-01 v1.1 §2.4).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bubbles {
    /// Its X values; empty: the chart's X data (🔸).
    pub x: Vec<f64>,
    pub radius: Vec<f64>,
    pub labels: Vec<String>,
}

/// Larger magnitudes are drawn as this, so that sums and spans stay finite.
const BIGGEST: f64 = 1e150;

fn number(s: &str) -> f64 {
    calc::Value::text(s)
        .to_num()
        .map(|n| n.to_f64())
        .filter(|f| f.is_finite())
        .unwrap_or(0.0)
        .clamp(-BIGGEST, BIGGEST)
}

/// The chart's type (Column when unreadable).
pub fn kind(c: &Chart) -> Kind {
    c.settings
        .as_ref()
        .and_then(Settings::kind)
        .unwrap_or(Kind::Column)
}

fn horizontal(k: Kind) -> bool {
    matches!(k, Kind::Bar | Kind::StackedBar)
}

fn stacked(k: Kind) -> bool {
    matches!(k, Kind::StackedColumn | Kind::StackedBar)
}

/// A record for [`fmstore::charts::series_related`]: (table, occurrence,
/// row).
type Row = (u32, u32, usize);

/// The chart's values from `fmstore::charts::series` /
/// [`fmstore::charts::series_related`]: per record of `found` (found
/// set), per return-separated value of `record` (current record), or per
/// related record of `record`. `to` is the layout's occurrence. Bubbles
/// without radius data take sub-node `0004`, where BaseCraft wrote their
/// size before CHT-01 v1.1.
pub fn data(db: &Database, c: &Chart, to: u32, found: &[usize], record: Option<usize>) -> Data {
    let table = db.table_of(to).map_or(0, |t| t.id);
    let one = |sub: u16| {
        c.calc(sub)
            .map(|k| db.eval_tokens(&k.source, table, to, record).to_text())
            .unwrap_or_default()
    };
    let mut d = Data {
        title: one(TITLE),
        x_title: one(X_TITLE),
        y_title: one(Y_TITLE),
        ..Data::default()
    };
    let source = c.settings.as_ref().and_then(Settings::source);
    let (rows, current): (Vec<Row>, Option<usize>) = match source {
        Some(Source::FoundSet) => (
            found.iter().map(|&r| (table, to, r)).collect(),
            record.and_then(|r| found.iter().position(|&x| x == r)),
        ),
        _ => (
            record.map(|r| (table, to, r)).into_iter().collect(),
            Some(0),
        ),
    };
    let eval = |k: &Calc, r: &Row| db.eval_tokens(&k.source, r.0, r.1, Some(r.2)).to_text();
    // The block stores an occurrence reference (`0x104000 | id`).
    let related = |occ: u32, r: &Row| {
        let occ = occ & 0xFFF;
        let t = db.table_of(occ).map_or(0, |t| t.id);
        Some(
            db.related(r.1, r.2, occ)
                .into_iter()
                .map(|x| (t, occ, x))
                .collect(),
        )
    };
    let cmp = |e: &SortEntry, a: &Row, b: &Row| {
        calc::eval::compare(&db.value(a.0, a.2, e.field), &db.value(b.0, b.2, e.field))
    };
    let Ok(s) = series_related(c, &rows, current, related, cmp, eval) else {
        return d;
    };
    if kind(c) == Kind::Bubble {
        let numbers = |v: &[String]| v.iter().map(|s| number(s)).collect::<Vec<_>>();
        let old: Vec<f64> = match (c.calc(SUB_0004), source) {
            (Some(k), Some(Source::FoundSet)) => rows.iter().map(|r| number(&eval(k, r))).collect(),
            (Some(k), _) => rows
                .first()
                .map(|r| eval(k, r).split(['\r', '\n']).map(number).collect())
                .unwrap_or_default(),
            _ => vec![],
        };
        let own = |y: &fmstore::charts::YSeries| Bubbles {
            x: numbers(&y.x),
            radius: match y.radius.is_empty() {
                true => old.clone(),
                false => numbers(&y.radius),
            },
            labels: y.labels.clone(),
        };
        d.bubbles = s.ys.iter().map(own).collect();
    }
    let n = s.ys.iter().map(|y| y.values.len()).max().unwrap_or(0);
    d.categories = s.categories;
    d.categories
        .resize(n.max(d.categories.len()), String::new());
    d.series =
        s.ys.into_iter()
            .map(|y| {
                let v = y.values.iter().map(|v| number(v)).collect();
                (y.name.unwrap_or_default(), v)
            })
            .collect();
    d
}

/// Layout mode's sample data (CHT-01 §2.1: columns `A`…`E`; the values are
/// BaseCraft's own), with the chart's titles and series names as they
/// evaluate without a record.
pub fn sample(db: &Database, c: &Chart, to: u32) -> Data {
    let mut d = data(db, c, to, &[], None);
    let table = db.table_of(to).map_or(0, |t| t.id);
    let names = match kind(c) {
        Kind::Scatter => ["1", "2", "3", "4", "5"],
        _ => ["A", "B", "C", "D", "E"],
    };
    d.categories = names.map(String::from).to_vec();
    d.series = (1..=c.series_count())
        .map(|k| {
            let name = c
                .calc(series_name(k))
                .map(|n| db.eval_tokens(&n.source, table, to, None).to_text())
                .unwrap_or_default();
            let v = [3.0, 5.0, 2.0, 4.0, 6.0].map(|v| v + f64::from(k - 1));
            (name, v.to_vec())
        })
        .collect();
    let b = Bubbles {
        x: vec![1.0, 2.0, 3.0, 4.0, 5.0],
        radius: vec![2.0, 4.0, 1.0, 3.0, 5.0],
        labels: vec![],
    };
    d.bubbles = vec![b; d.series.len()];
    d
}

/// What to paint, in points from the page (or screen) origin.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Rect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        fill: Color,
        stroke: Option<Color>,
    },
    Line {
        a: (f64, f64),
        b: (f64, f64),
        width: f64,
        color: Color,
    },
    /// A filled polygon (areas, pie slices), star-shaped from its first
    /// point (it can be filled as a triangle fan from there).
    Polygon {
        points: Vec<(f64, f64)>,
        fill: Color,
    },
    Circle {
        c: (f64, f64),
        r: f64,
        fill: Color,
        stroke: Color,
    },
    /// Text whose left edge is at `x` and baseline at `y`, turned `angle`
    /// degrees counter-clockwise about that point.
    Text {
        x: f64,
        y: f64,
        angle: f32,
        size: f32,
        color: Color,
        text: String,
    },
}

fn rgba(c: [u8; 4]) -> Color {
    c.map(|b| f32::from(b) / 255.0)
}

fn rgb(c: u32) -> Color {
    [
        ((c >> 16) & 0xFF) as f32 / 255.0,
        ((c >> 8) & 0xFF) as f32 / 255.0,
        (c & 0xFF) as f32 / 255.0,
        1.0,
    ]
}

/// The scheme's colours, sampled from FileMaker's Browse mode. Other
/// schemes fall back to Earth (🔸 CHT-02 does not give their colours).
pub fn palette(scheme: u32) -> Vec<Color> {
    let earth: [u32; 12] = [
        0x909A3F, 0xBD9D7D, 0x4E7E99, 0xCAA465, 0x8E8E8E, 0x7A7841, 0xDAC582, 0x4D7D98, 0x646567,
        0x60ABB3, 0x6F7349, 0x847566,
    ];
    let bright: [u32; 12] = [
        0x3E769B, 0xBBD0DF, 0xA5AC74, 0xD49147, 0x797BAA, 0xE4C881, 0xC35B25, 0x95B9C4, 0xC5B281,
        0xF7D775, 0x496374, 0x838C93,
    ];
    let p: &[u32] = if scheme == 0 { &bright } else { &earth };
    p.iter().map(|c| rgb(*c)).collect()
}

const TEXT: u32 = 0x333333;
const FRAME: u32 = 0xE6E6E6;

/// Darker edge of a mark, as FileMaker draws it.
fn edge(c: Color) -> Color {
    [c[0] * 0.75, c[1] * 0.75, c[2] * 0.75, 1.0]
}

/// A "nice" axis: (min, max, step) covering `lo..=hi` in about `n` steps.
pub fn axis(lo: f64, hi: f64, n: usize) -> (f64, f64, f64) {
    let (lo, hi) = (lo.min(0.0), hi.max(0.0));
    let flat = hi - lo <= 1e-300;
    let span = if flat { 1.0 } else { hi - lo };
    let raw = span / n.max(1) as f64;
    let mag = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|m| m * mag)
        .find(|s| *s >= raw)
        .unwrap_or(10.0 * mag);
    if flat {
        return (0.0, (1.0 / step).ceil() * step, step);
    }
    ((lo / step).floor() * step, (hi / step).ceil() * step, step)
}

/// The values and labels of an axis' ticks.
fn ticks((min, max, step): (f64, f64, f64)) -> Vec<(f64, String)> {
    (0..=((max - min) / step).round() as usize)
        .map(|i| {
            let v = min + i as f64 * step;
            // Rounding left over at zero.
            let v = if v.abs() < step / 1e6 { 0.0 } else { v };
            (v, decimals(v, step))
        })
        .collect()
}

/// `v` without trailing zeros, with the decimals a number of the size of
/// `unit` needs (two at least).
fn decimals(v: f64, unit: f64) -> String {
    if v.abs() >= 1e15 || (v != 0.0 && v.abs() < 1e-12) {
        return format!("{v:.2e}");
    }
    let n = match unit.abs() {
        u if u > 0.0 && u < 1.0 => (1.0 - u.log10().floor()).clamp(2.0, 15.0) as usize,
        _ => 2,
    };
    let s = format!("{v:.n$}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// Number as a chart label: no trailing zeros.
pub fn label(v: f64) -> String {
    decimals(v, v)
}

/// `s` on one line, cut with « … » to `max` points. Reads no further than
/// the cut: the text can be a whole notes field, drawn at every frame.
fn fit(s: &str, size: f32, max: f64) -> String {
    let line = |s: &str| s.replace(['\r', '\n'], " ");
    let (mut units, mut keep) = (0, 0);
    for (i, c) in s.char_indices() {
        units += advance(if matches!(c, '\r' | '\n') { ' ' } else { c });
        let wide = f64::from(units as f32 * size / 1000.0);
        if wide > max {
            let mut cut = line(&s[..keep]);
            if keep > 0 {
                cut.push('…');
            }
            return cut;
        }
        if wide + f64::from(size) <= max {
            keep = i + c.len_utf8();
        }
    }
    line(s)
}

struct Out(Vec<Shape>);

impl Out {
    fn text(&mut self, x: f64, base: f64, size: f32, s: &str, align: f64) {
        self.turned((x, base), 0.0, size, s, align);
    }
    /// Text turned `angle` degrees counter-clockwise about (x, base), its
    /// point at `align` (0 the start, 1 the end).
    fn turned(&mut self, (x, base): (f64, f64), angle: f32, size: f32, s: &str, align: f64) {
        let w = text_width(s, size, false) as f64 * align;
        let (sin, cos) = f64::from(angle).to_radians().sin_cos();
        self.0.push(Shape::Text {
            x: x - w * cos,
            y: base + w * sin,
            angle,
            size,
            color: rgb(TEXT),
            text: s.to_string(),
        });
    }
    fn rect(&mut self, x: f64, y: f64, w: f64, h: f64, fill: Color, stroke: Option<Color>) {
        self.0.push(Shape::Rect {
            x,
            y,
            w,
            h,
            fill,
            // The PDF knows no opacity: nothing where there is none.
            stroke: stroke.filter(|c| c[3] > 0.0),
        });
    }
    fn line(&mut self, a: (f64, f64), b: (f64, f64), width: f64, color: Color) {
        if color[3] > 0.0 {
            self.0.push(Shape::Line { a, b, width, color });
        }
    }
    /// The chart's marks in its style (bytes 15 and 19). 🔸 The look is
    /// BaseCraft's: *3D* a darker side 5 pt deep behind every mark, *Ombré*
    /// a lighter zone on each.
    fn marks(&mut self, marks: Vec<Shape>, k: Kind, shaded: bool, three_d: bool) {
        if three_d {
            let (dx, dy) = if k == Kind::Pie {
                (0.0, 1.0)
            } else {
                (1.0, -1.0)
            };
            for i in (1..=5).rev() {
                let (dx, dy) = (dx * f64::from(i), dy * f64::from(i));
                for m in &marks {
                    match m {
                        Shape::Rect {
                            x, y, w, h, fill, ..
                        } => self.rect(x + dx, y + dy, *w, *h, edge(*fill), None),
                        Shape::Polygon { points, fill } => self.0.push(Shape::Polygon {
                            points: points.iter().map(|p| (p.0 + dx, p.1 + dy)).collect(),
                            fill: edge(*fill),
                        }),
                        _ => {}
                    }
                }
            }
        }
        for m in marks {
            let light = if shaded { lit(&m, k) } else { None };
            self.0.push(m);
            self.0.extend(light);
        }
    }
}

/// The lighter zone of a shaded mark.
fn lit(m: &Shape, k: Kind) -> Option<Shape> {
    let up = |c: &Color| {
        let f = |x: f32| x + (1.0 - x) * 0.35;
        [f(c[0]), f(c[1]), f(c[2]), c[3]]
    };
    Some(match m {
        Shape::Rect {
            x, y, w, h, fill, ..
        } => {
            let (w, h) = match horizontal(k) {
                true => (*w, h / 2.0),
                false => (w / 2.0, *h),
            };
            Shape::Rect {
                x: *x,
                y: *y,
                w,
                h,
                fill: up(fill),
                stroke: None,
            }
        }
        Shape::Circle { c, r, fill, .. } => Shape::Circle {
            c: (c.0 - r / 4.0, c.1 - r / 4.0),
            r: r / 2.0,
            fill: up(fill),
            stroke: up(fill),
        },
        Shape::Polygon { points, fill } if k == Kind::Pie => {
            let o = *points.first()?;
            let near = |p: &(f64, f64)| (o.0 + (p.0 - o.0) * 0.6, o.1 + (p.1 - o.1) * 0.6);
            Shape::Polygon {
                points: points.iter().map(near).collect(),
                fill: up(fill),
            }
        }
        // An area's segment: the half away from zero.
        Shape::Polygon { points, fill } => {
            let [a, b, b0, a0] = points[..] else {
                return None;
            };
            Shape::Polygon {
                points: vec![a, b, (b.0, (b.1 + b0.1) / 2.0), (a.0, (a.1 + a0.1) / 2.0)],
                fill: up(fill),
            }
        }
        _ => return None,
    })
}

const TITLE_SIZE: f32 = 19.0;
const LABEL_SIZE: f32 = 12.0;
const AXIS_SIZE: f32 = 15.0;
const LEGEND_SIZE: f32 = 11.0;
const LEGEND_ROW: f64 = 14.0;

/// A legend entry: (series, name, width).
type Entry = (usize, String, f64);

/// The legend's rows, wrapped to `w`.
fn legend_rows(series: &[(String, Vec<f64>)], w: f64) -> Vec<Vec<Entry>> {
    let mut rows: Vec<Vec<Entry>> = vec![];
    let mut used = 0.0;
    for (i, (name, _)) in series.iter().enumerate() {
        let name = fit(name, LEGEND_SIZE, w - 24.0);
        let iw = text_width(&name, LEGEND_SIZE, false) as f64 + 12.0;
        match rows.last_mut() {
            Some(r) if used + 14.0 + iw <= w - 12.0 => {
                used += 14.0 + iw;
                r.push((i, name, iw));
            }
            _ => {
                used = iw;
                rows.push(vec![(i, name, iw)]);
            }
        }
    }
    rows
}

/// The chart drawn in the rectangle (x, y, w, h), from its settings block.
pub fn shapes(c: &Chart, d: &Data, (x, y, w, h): (f64, f64, f64, f64)) -> Vec<Shape> {
    let mut o = Out(Vec::new());
    if !(w > 0.0 && h > 0.0) {
        return o.0;
    }
    let st = c.settings.as_ref();
    let on = |f: fn(&Settings) -> Option<bool>| st.and_then(f).unwrap_or(false);
    let k = kind(c);
    let data_points = on(Settings::data_labels);
    let colors = palette(st.and_then(Settings::colour_theme).map_or(3, u32::from));
    let color = |i: usize| colors[i % colors.len()];
    // Byte 27 = 2 is transparent whatever byte 35 (charts pasted in
    // FileMaker hold 2, 1); 🔸 a gradient is its flat colour.
    let solid = !matches!(
        st.and_then(Settings::background),
        None | Some(Background::Transparent | Background::Other(2, _))
    );
    if let Some(bg) = st.and_then(Settings::background_colour).filter(|_| solid) {
        o.rect(x, y, w, h, rgba(bg), None);
    }
    let (mut top, mut bottom) = (y + 4.0, y + h - 4.0);
    if !d.title.is_empty() && top + 26.0 <= bottom {
        let t = fit(&d.title, TITLE_SIZE, w - 4.0);
        o.text(x + w / 2.0, top + 17.0, TITLE_SIZE, &t, 0.5);
        top += 26.0;
    }
    // Positive/negative charts show their first series only.
    let series: &[(String, Vec<f64>)] = if k == Kind::PositiveNegativeColumn {
        &d.series[..d.series.len().min(1)]
    } else {
        &d.series
    };
    let per_category = series.len() == 1;
    let rows = match on(Settings::legend) {
        true => legend_rows(series, w),
        false => vec![],
    };
    let lh = rows.len() as f64 * LEGEND_ROW + 4.0;
    if !rows.is_empty() && top + lh + 2.0 <= bottom {
        // 🔸 Left and right (codes 2 and 3 expected) stay on top.
        let ly = if st.and_then(Settings::legend_position) == Some(LegendPosition::Bottom) {
            bottom -= lh + 2.0;
            bottom + 2.0
        } else {
            top += lh + 2.0;
            top - lh - 2.0
        };
        let width = |r: &[Entry]| r.iter().map(|i| i.2 + 14.0).sum::<f64>() - 14.0;
        let lw = rows.iter().map(|r| width(r)).fold(0.0, f64::max) + 12.0;
        // 🔸 A rounded frame (code 2 expected) is a rectangle.
        let frame = st
            .filter(|s| s.legend_frame().is_some_and(|f| f != LegendFrame::None))
            .and_then(Settings::legend_frame_colour);
        let back = st.and_then(Settings::legend_background).map(rgba);
        o.rect(
            x + (w - lw) / 2.0,
            ly,
            lw,
            lh,
            back.unwrap_or([0.0; 4]),
            frame.map(rgba),
        );
        for (n, row) in rows.iter().enumerate() {
            let mut lx = x + (w - width(row)) / 2.0;
            let base = ly + n as f64 * LEGEND_ROW + 13.0;
            for (i, name, iw) in row {
                let col = color(*i);
                o.rect(lx, base - 8.0, 8.0, 8.0, col, Some(edge(col)));
                o.text(lx + 12.0, base, LEGEND_SIZE, name, 0.0);
                lx += iw + 14.0;
            }
        }
    }
    if !d.x_title.is_empty() && top + 18.0 <= bottom {
        let t = fit(&d.x_title, AXIS_SIZE, w - 4.0);
        o.text(x + w / 2.0, bottom - 2.0, AXIS_SIZE, &t, 0.5);
        bottom -= 18.0;
    }
    if k == Kind::Pie {
        pie(&mut o, c, d, series, &colors, (x, top, w, bottom - top));
        return o.0;
    }
    let horizontal = horizontal(k);
    let stacked = stacked(k);
    let n = d.categories.len();
    // Value range.
    let (mut lo, mut hi) = (0.0f64, 0.0f64);
    for i in 0..n {
        let (mut pos, mut neg) = (0.0, 0.0);
        for (_, v) in series {
            let v = v.get(i).copied().unwrap_or(0.0);
            if stacked {
                if v >= 0.0 { pos += v } else { neg += v }
            } else {
                hi = hi.max(v);
                lo = lo.min(v);
            }
        }
        hi = hi.max(pos);
        lo = lo.min(neg);
    }
    let numeric_x = matches!(k, Kind::Scatter | Kind::Bubble);
    let shared: Vec<f64> = d.categories.iter().map(|s| number(s)).collect();
    let xs = |si: usize| {
        d.bubbles
            .get(si)
            .map(|b| &b.x)
            .filter(|v| k == Kind::Bubble && !v.is_empty())
            .unwrap_or(&shared)
    };
    let steps = |len: f64| ((len / 40.0) as usize).clamp(2, 10);
    let value_axis = axis(lo, hi, steps(if horizontal { w } else { bottom - top }));
    let (amin, amax, _) = value_axis;
    let values = ticks(value_axis);
    // Numeric X axis (scatter, bubble).
    let (mut xlo, mut xhi) = (0.0f64, 0.0f64);
    for v in (0..series.len()).flat_map(xs) {
        (xlo, xhi) = (xlo.min(*v), xhi.max(*v));
    }
    let x_axis = axis(xlo, xhi, steps(w));
    // Byte 161: the X labels' angle, up to upright, rising to the right
    // (🔸 the direction).
    let angle = f32::from(st.and_then(Settings::x_label_angle).unwrap_or(0).min(90));
    let (sin, cos) = f64::from(angle).to_radians().sin_cos();
    let size = f64::from(LABEL_SIZE);
    // The X labels (place, text, width), cut to 40 % of the chart.
    let room = match horizontal {
        true => (w * 0.4 - size * sin) / cos.max(0.01),
        false if angle > 0.0 => ((bottom - top) * 0.4 - size * cos) / sin,
        false => w,
    };
    let names: Vec<(f64, String)> = match numeric_x {
        true => ticks(x_axis),
        false => (0..n)
            .map(|i| (i as f64 + 0.5, d.categories[i].clone()))
            .collect(),
    };
    let names: Vec<(f64, String, f64)> = names
        .into_iter()
        .map(|(at, s)| {
            let s = fit(&s, LABEL_SIZE, room);
            let w = text_width(&s, LABEL_SIZE, false) as f64;
            (at, s, w)
        })
        .collect();
    let nw = names.iter().map(|n| n.2).fold(0.0, f64::max);
    // Plot rectangle: value labels on both sides (top and bottom for bars).
    let left_title = if d.y_title.is_empty() { 0.0 } else { 18.0 };
    let vw = values
        .iter()
        .map(|v| text_width(&v.1, LABEL_SIZE, false) as f64)
        .fold(0.0, f64::max);
    let (px0, py0, px1, py1);
    if horizontal {
        px0 = x + left_title + nw * cos + size * sin + 6.0;
        px1 = x + w - vw / 2.0 - 2.0;
        py0 = top + 16.0;
        py1 = bottom - 16.0;
    } else {
        let below = if angle > 0.0 {
            nw * sin + size * cos + 4.0
        } else {
            16.0
        };
        px0 = x + left_title + vw + 6.0;
        px1 = x + w - vw - 6.0;
        py0 = top + 6.0;
        py1 = bottom - below;
    }
    if px1 <= px0 || py1 <= py0 {
        return o.0;
    }
    if left_title > 0.0 {
        let t = fit(&d.y_title, AXIS_SIZE, bottom - top);
        o.turned((x + 14.0, (top + bottom) / 2.0), 90.0, AXIS_SIZE, &t, 0.5);
    }
    // Value scale: maps a value to a coordinate along the value axis.
    let vpos = |v: f64| {
        let f = (v - amin) / (amax - amin);
        if horizontal {
            px0 + f * (px1 - px0)
        } else {
            py1 - f * (py1 - py0)
        }
    };
    if k == Kind::PositiveNegativeColumn {
        let zy = vpos(0.0).clamp(py0, py1);
        o.rect(px0, py0, px1 - px0, zy - py0, rgb(0xCCCCFF), None);
        o.rect(px0, zy, px1 - px0, py1 - zy, rgb(0xFFCCCC), None);
    }
    // Byte 398: a line at each value label, in the first grid colour (🔸).
    if on(Settings::major_grid)
        && let Some([major, _]) = st.and_then(Settings::grid_colours)
    {
        for (v, _) in &values {
            let p = vpos(*v);
            let (a, b) = match horizontal {
                true => ((p, py0), (p, py1)),
                false => ((px0, p), (px1, p)),
            };
            o.line(a, b, 0.75, rgba(major));
        }
    }
    o.rect(px0, py0, px1 - px0, py1 - py0, [0.0; 4], Some(rgb(FRAME)));
    for (v, s) in &values {
        let p = vpos(*v);
        if horizontal {
            o.text(p, py0 - 4.0, LABEL_SIZE, s, 0.5);
            o.text(p, py1 + 13.0, LABEL_SIZE, s, 0.5);
        } else {
            o.text(px0 - 4.0, p + 4.0, LABEL_SIZE, s, 1.0);
            o.text(px1 + 4.0, p + 4.0, LABEL_SIZE, s, 0.0);
        }
    }
    let xpos = |v: f64| px0 + (v - x_axis.0) / (x_axis.1 - x_axis.0) * (px1 - px0);
    let band = if horizontal { py1 - py0 } else { px1 - px0 } / n.max(1) as f64;
    // Labels that would run over the one before are left out (🔸).
    let mut free = f64::NEG_INFINITY;
    for (at, s, tw) in &names {
        let p = match (numeric_x, horizontal) {
            (true, _) => xpos(*at),
            (_, true) => py0 + band * at,
            _ => px0 + band * at,
        };
        let half = match (horizontal, angle > 0.0) {
            (true, false) => size / 2.0,
            (true, true) => (size / cos.max(0.01)).min(tw * sin + size) / 2.0,
            (false, false) => tw / 2.0 + 1.0,
            (false, true) => (size / sin).min(tw * cos + size) / 2.0,
        };
        if p - half < free {
            continue;
        }
        free = p + half;
        if horizontal {
            o.turned((px0 - 4.0, p + 4.0 * cos), angle, LABEL_SIZE, s, 1.0);
        } else if angle > 0.0 {
            let end = (p + 4.0 * sin, py1 + 4.0 + 9.0 * cos);
            o.turned(end, angle, LABEL_SIZE, s, 1.0);
        } else {
            o.text(p, py1 + 13.0, LABEL_SIZE, s, 0.5);
        }
    }
    if n == 0 {
        return o.0;
    }
    let center = |i: usize| if horizontal { py0 } else { px0 } + band * (i as f64 + 0.5);
    let zero = vpos(0.0f64.clamp(amin, amax));
    // The values go over every mark.
    let (mut marks, mut texts) = (Out(vec![]), Out(vec![]));
    match k {
        Kind::Line | Kind::Area => {
            for (si, (_, v)) in series.iter().enumerate().rev() {
                let col = color(si);
                let pts: Vec<(f64, f64)> = v
                    .iter()
                    .enumerate()
                    .map(|(i, v)| (center(i), vpos(*v)))
                    .collect();
                if k == Kind::Area {
                    // One trapezoid per segment, two triangles where it
                    // crosses zero: convex, so every painter can fill it
                    // as a triangle fan.
                    for p in pts.windows(2) {
                        let (a, b) = (p[0], p[1]);
                        let mut fill = |points| marks.0.push(Shape::Polygon { points, fill: col });
                        if (a.1 - zero) * (b.1 - zero) < 0.0 {
                            let f = (zero - a.1) / (b.1 - a.1);
                            let m = (a.0 + f * (b.0 - a.0), zero);
                            fill(vec![a, m, (a.0, zero)]);
                            fill(vec![b, m, (b.0, zero)]);
                        } else {
                            fill(vec![a, b, (b.0, zero), (a.0, zero)]);
                        }
                    }
                }
                for p in pts.windows(2) {
                    marks.line(p[0], p[1], 1.5, edge(col));
                }
                // An area of one point has no segment: its point shows.
                if k == Kind::Line || pts.len() == 1 {
                    for p in &pts {
                        marks.0.push(Shape::Circle {
                            c: *p,
                            r: 4.0,
                            fill: col,
                            stroke: edge(col),
                        });
                    }
                }
                if data_points {
                    for (p, v) in pts.iter().zip(v) {
                        texts.text(p.0, p.1 - 6.0, LABEL_SIZE, &label(*v), 0.5);
                    }
                }
            }
        }
        Kind::Scatter | Kind::Bubble => {
            let radii = |si: usize| d.bubbles.get(si).map_or(&[][..], |b| &b.radius);
            let smax = (0..series.len())
                .flat_map(radii)
                .fold(0.0f64, |m, s| m.max(s.abs()));
            for (si, (_, v)) in series.iter().enumerate() {
                let col = color(si);
                for (i, v) in v.iter().enumerate() {
                    let r = match radii(si).get(i) {
                        Some(s) if k == Kind::Bubble && smax > 0.0 => {
                            (s.abs() / smax).sqrt() * band.min(py1 - py0) / 3.0 + 2.0
                        }
                        _ => 4.0,
                    };
                    let p = (xpos(xs(si).get(i).copied().unwrap_or(0.0)), vpos(*v));
                    marks.0.push(Shape::Circle {
                        c: p,
                        r,
                        fill: col,
                        stroke: edge(col),
                    });
                    if data_points {
                        // A bubble's own label, else its value (🔸).
                        let own = d.bubbles.get(si).and_then(|b| b.labels.get(i));
                        let own = own.filter(|s| k == Kind::Bubble && !s.is_empty());
                        let t = own.map_or_else(|| label(*v), |s| fit(s, LABEL_SIZE, w));
                        texts.text(p.0, p.1 - r - 2.0, LABEL_SIZE, &t, 0.5);
                    }
                }
            }
        }
        _ => {
            // Columns and bars: side by side, or stacked.
            let groups = if stacked { 1 } else { series.len().max(1) };
            let gap = band * 0.25;
            let bw = (band - gap) / groups as f64;
            for i in 0..n {
                let (mut pos, mut neg) = (0.0, 0.0);
                for (si, (_, v)) in series.iter().enumerate() {
                    let val = v.get(i).copied().unwrap_or(0.0);
                    let col = if per_category { color(i) } else { color(si) };
                    let (from, to) = if stacked {
                        let base = if val >= 0.0 { &mut pos } else { &mut neg };
                        let f = *base;
                        *base += val;
                        (f, *base)
                    } else {
                        (0.0, val)
                    };
                    let slot = if stacked { 0 } else { si };
                    let a = center(i) - band / 2.0 + gap / 2.0 + bw * slot as f64;
                    let (v0, v1) = (vpos(from), vpos(to));
                    let (at, len) = (v0.min(v1), (v1 - v0).abs());
                    if horizontal {
                        marks.rect(at, a, len, bw, col, Some(edge(col)));
                    } else {
                        marks.rect(a, at, bw, len, col, Some(edge(col)));
                    }
                    if data_points {
                        let t = label(val);
                        if horizontal {
                            texts.text(v1 + 3.0, a + bw / 2.0 + 4.0, LABEL_SIZE, &t, 0.0);
                        } else {
                            let ty = if val >= 0.0 { v1 - 3.0 } else { v1 + 12.0 };
                            texts.text(a + bw / 2.0, ty, LABEL_SIZE, &t, 0.5);
                        }
                    }
                }
            }
        }
    }
    o.marks(marks.0, k, on(Settings::shaded), on(Settings::three_d));
    o.0.extend(texts.0);
    o.0
}

/// A pie slice's text: its category, then with the values shown (CHT-02
/// §2.5, byte 7) the real value, the percentage with its fixed decimals,
/// or both; 🔸 with neither ticked, the value.
fn slice_text(st: Option<&Settings>, category: &str, v: f64, total: f64) -> String {
    let on = |f: fn(&Settings) -> Option<bool>| st.and_then(f).unwrap_or(false);
    let mut parts = vec![category.to_string()];
    if on(Settings::data_labels) {
        let percent = on(Settings::percentages);
        if on(Settings::real_values) || !percent {
            parts.push(label(v));
        }
        if percent {
            let n = usize::from(st.and_then(Settings::decimals).unwrap_or(2).min(15));
            parts.push(format!("{:.n$}%", v.abs() / total * 100.0));
        }
    }
    parts.retain(|p| !p.is_empty());
    parts.join(" ")
}

fn pie(
    o: &mut Out,
    c: &Chart,
    d: &Data,
    series: &[(String, Vec<f64>)],
    colors: &[Color],
    r: (f64, f64, f64, f64),
) {
    let st = c.settings.as_ref();
    let Some((_, v)) = series.first() else { return };
    let total: f64 = v.iter().map(|x| x.abs()).sum();
    let rad = r.2.min(r.3) / 2.0 - 4.0;
    if total <= 0.0 || rad <= 0.0 {
        return;
    }
    let mid = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
    let (mut slices, mut texts) = (vec![], Out(vec![]));
    // From 12 o'clock, clockwise.
    let mut a = -std::f64::consts::FRAC_PI_2;
    for (i, x) in v.iter().enumerate() {
        let sweep = x.abs() / total * std::f64::consts::TAU;
        let steps = ((sweep * 20.0) as usize).max(2);
        let mut points = vec![mid];
        for s in 0..=steps {
            let t = a + sweep * s as f64 / steps as f64;
            points.push((mid.0 + rad * t.cos(), mid.1 + rad * t.sin()));
        }
        slices.push(Shape::Polygon {
            points,
            fill: colors[i % colors.len()],
        });
        let half = a + sweep / 2.0;
        let name = d.categories.get(i).map_or("", String::as_str);
        let t = fit(&slice_text(st, name, *x, total), 11.0, r.2);
        texts.text(
            mid.0 + rad * 0.65 * half.cos(),
            mid.1 + rad * 0.65 * half.sin() + 4.0,
            11.0,
            &t,
            0.5,
        );
        a += sweep;
    }
    let on = |f: fn(&Settings) -> Option<bool>| st.and_then(f).unwrap_or(false);
    let (shaded, three_d) = (on(Settings::shaded), on(Settings::three_d));
    o.marks(slices, Kind::Pie, shaded, three_d);
    o.0.extend(texts.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_axes() {
        assert_eq!(axis(0.0, 180.0, 4), (0.0, 200.0, 50.0));
        assert_eq!(axis(-20.0, 80.0, 4), (-25.0, 100.0, 25.0));
        assert_eq!(label(2.50), "2.5");
    }

    fn chart(set: impl FnOnce(&mut Settings)) -> Chart {
        let mut s = Settings::default_block(&fmstore::charts::ChartTheme::basecraft_default());
        s.set_colour_theme(3).unwrap();
        s.set_background(Background::Transparent).unwrap();
        set(&mut s);
        let b = fmstore::layouts::Bounds {
            top: 0.0,
            left: 0.0,
            bottom: 200.0,
            right: 400.0,
        };
        Chart::new(b, s).unwrap()
    }

    fn values(v: &[f64]) -> Data {
        Data {
            categories: (0..v.len()).map(|i| format!("Cat{i}")).collect(),
            series: vec![("S".into(), v.to_vec())],
            ..Data::default()
        }
    }

    const AT: (f64, f64, f64, f64) = (0.0, 0.0, 400.0, 200.0);

    fn fills(s: &[Shape]) -> Vec<Color> {
        s.iter()
            .filter_map(|s| match s {
                Shape::Rect { fill, .. } if fill[3] > 0.0 => Some(*fill),
                _ => None,
            })
            .collect()
    }

    /// (text, baseline, angle)
    fn texts(s: &[Shape]) -> Vec<(String, f64, f32)> {
        s.iter()
            .filter_map(|s| match s {
                Shape::Text { text, y, angle, .. } => Some((text.clone(), *y, *angle)),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn columns_one_colour_per_category() {
        let s = shapes(&chart(|_| {}), &values(&[120.0, 90.0]), AT);
        assert_eq!(fills(&s), [palette(3)[0], palette(3)[1]]);
    }

    /// CHT-02 §2.2: background, legend position, frame and colours, grid,
    /// label angle, shading and 3D change the drawing.
    #[test]
    fn block_options_are_drawn() {
        let d = values(&[120.0, 90.0]);
        let c = chart(|s| {
            s.set_background(Background::Solid).unwrap();
            s.set_background_colour([255, 0, 0, 255]).unwrap();
        });
        assert_eq!(fills(&shapes(&c, &d, AT))[0], rgba([255, 0, 0, 255]));
        // Charts pasted in FileMaker hold 2, 1: transparent.
        let c = chart(|s| s.set_background(Background::Other(2, 1)).unwrap());
        assert_eq!(fills(&shapes(&c, &d, AT)).len(), 2);

        let legend = |p, f| {
            let c = chart(|s| {
                s.set_legend(true).unwrap();
                s.set_legend_position(p).unwrap();
                s.set_legend_frame(f).unwrap();
                s.set_legend_background([0, 255, 0, 255]).unwrap();
                s.set_legend_frame_colour([0, 0, 255, 255]).unwrap();
            });
            let green = rgba([0, 255, 0, 255]);
            shapes(&c, &d, AT)
                .into_iter()
                .find_map(|s| match s {
                    Shape::Rect {
                        y, fill, stroke, ..
                    } if fill == green => Some((y, stroke)),
                    _ => None,
                })
                .unwrap()
        };
        let (y, frame) = legend(LegendPosition::Top, LegendFrame::Rectangle);
        assert!(y < 40.0 && frame == Some(rgba([0, 0, 255, 255])), "{y}");
        let (y, frame) = legend(LegendPosition::Bottom, LegendFrame::None);
        assert!(y > 160.0 && frame.is_none(), "{y}");

        let grid = |on| {
            let c = chart(|s| s.set_major_grid(on).unwrap());
            let aa = rgba([0xAA, 0xAA, 0xAA, 255]);
            shapes(&c, &d, AT)
                .iter()
                .filter(|s| matches!(s, Shape::Line { color, .. } if *color == aa))
                .count()
        };
        // Fully transparent lines and frames are not drawn (the PDF would
        // draw them opaque).
        let c = chart(|s| {
            s.set_major_grid(true).unwrap();
            s.set_grid_colours([[1, 2, 3, 0]; 2]).unwrap();
            s.set_legend(true).unwrap();
            s.set_legend_frame(LegendFrame::Rectangle).unwrap();
            s.set_legend_frame_colour([1, 2, 3, 0]).unwrap();
        });
        assert!(shapes(&c, &d, AT).iter().all(|s| match s {
            Shape::Line { color, .. } => color[3] > 0.0,
            Shape::Rect { stroke, .. } => stroke.is_none_or(|c| c[3] > 0.0),
            _ => true,
        }));
        assert_eq!(grid(false), 0);
        assert!(grid(true) >= 3);

        let c = chart(|s| s.set_x_label_angle(45).unwrap());
        let t = texts(&shapes(&c, &d, AT));
        assert!(
            t.iter()
                .any(|t| t.0 == "Cat1" && t.2 == 45.0 && t.1 < 200.0)
        );

        let count = |set: fn(&mut Settings)| shapes(&chart(set), &d, AT).len();
        let flat = count(|_| {});
        assert_eq!(count(|s| s.set_shaded(true).unwrap()), flat + 2);
        assert_eq!(count(|s| s.set_three_d(true).unwrap()), flat + 10);
    }

    /// CHT-02 §2.5: byte 7 and the decimals of a pie; §2.2: the data points
    /// of a scatter.
    #[test]
    fn pie_and_scatter_values() {
        let pie = |bits: u8| {
            let c = chart(|s| {
                s.set_kind(Kind::Pie).unwrap();
                s.set_data_labels(bits & 1 != 0).unwrap();
                s.set_real_values(bits & 2 != 0).unwrap();
                s.set_percentages(bits & 4 != 0).unwrap();
                s.set_decimals(1).unwrap();
            });
            texts(&shapes(&c, &values(&[1.0, 2.0]), AT))[1].0.clone()
        };
        assert_eq!(pie(0), "Cat1");
        assert_eq!(pie(1), "Cat1 2");
        assert_eq!(pie(5), "Cat1 66.7%");
        assert_eq!(pie(7), "Cat1 2 66.7%");
        assert_eq!(pie(6), "Cat1");
        let c = chart(|s| {
            s.set_kind(Kind::Scatter).unwrap();
            s.set_data_labels(true).unwrap();
        });
        let t = texts(&shapes(&c, &values(&[7.25]), AT));
        assert!(t.iter().any(|t| t.0 == "7.25"));
    }

    /// Every type and style with no data, one point, negative, zero, huge,
    /// tiny and many values, in ordinary and very small rectangles: finite
    /// coordinates, sizes never negative.
    #[test]
    fn edge_cases_stay_finite() {
        let many: Vec<f64> = (0..500).map(|i| f64::from(i % 7) - 3.0).collect();
        let sets: [&[f64]; 9] = [
            &[],
            &[5.0],
            &[-5.0],
            &[0.0, 0.0],
            &[-1.0, -2.0],
            &[-1.0, 3.0],
            &[1e150, -1e150],
            &[1e-310, 0.004],
            &many,
        ];
        for code in 0..=10 {
            for v in sets {
                for (w, h) in [(400.0, 200.0), (30.0, 12.0), (1.0, 1.0), (0.0, 0.0)] {
                    let c = chart(|s| {
                        s.set_kind(Kind::from_code(code)).unwrap();
                        s.set_legend(true).unwrap();
                        s.set_data_labels(true).unwrap();
                        s.set_major_grid(true).unwrap();
                        s.set_shaded(true).unwrap();
                        s.set_three_d(true).unwrap();
                        let angle = if v.len() == 2 { 30 } else { 200 };
                        s.set_x_label_angle(angle).unwrap();
                    });
                    let mut d = values(v);
                    d.title = "A long title over\rtwo lines".into();
                    (d.x_title, d.y_title) = ("X".into(), "Y".into());
                    d.bubbles = vec![Bubbles {
                        radius: v.to_vec(),
                        ..Bubbles::default()
                    }];
                    for s in shapes(&c, &d, (0.0, 0.0, w, h)) {
                        let n = match s {
                            Shape::Rect { x, y, w, h, .. } => {
                                assert!(w >= 0.0 && h >= 0.0, "{code} {w} {h}");
                                vec![x, y]
                            }
                            Shape::Line { a, b, .. } => vec![a.0, a.1, b.0, b.1],
                            Shape::Polygon { points, .. } => {
                                points.iter().flat_map(|p| [p.0, p.1]).collect()
                            }
                            Shape::Circle { c, r, .. } => vec![c.0, c.1, r],
                            Shape::Text { x, y, .. } => vec![x, y],
                        };
                        assert!(n.iter().all(|n| n.is_finite()), "{code} {n:?}");
                    }
                }
            }
        }
        // A whole notes field as category, title and series name: cut in one
        // pass (measured again per character removed, this never ends).
        let long = "Long notes,\r".repeat(200_000);
        let mut d = values(&[5.0, 3.0]);
        d.categories[0] = long.clone();
        d.title = long.clone();
        d.series[0].0 = long;
        for code in 0..=10 {
            let c = chart(|s| {
                s.set_kind(Kind::from_code(code)).unwrap();
                s.set_legend(true).unwrap();
            });
            for (t, ..) in texts(&shapes(&c, &d, AT)) {
                assert!(text_width(&t, 8.0, false) <= 400.0 && !t.contains('\r'));
            }
        }
        // 10 pt: « a » is 5.56 wide, a space 2.78, « … » counts for 10.
        assert_eq!(fit("a\ra", 10.0, 13.91), "a a");
        assert_eq!(fit("aaaaa", 10.0, 22.0), "aa…");
        assert_eq!(fit("é\naaaa", 10.0, 19.0), "é …");
        assert_eq!(fit("aaaaa", 10.0, 12.0), "");
        assert_eq!(number("abc"), 0.0);
        assert_eq!(number(""), 0.0);
        // Labels that would overlap are left out.
        let s = shapes(&chart(|_| {}), &values(&many), AT);
        let cats = texts(&s).iter().filter(|t| t.0.starts_with("Cat")).count();
        assert!((2..=12).contains(&cats), "{cats}");
        // Small steps keep their digits.
        assert_eq!(ticks(axis(0.0, 0.004, 4))[1].1, "0.001");
    }
}
