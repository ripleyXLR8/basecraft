//! PRN-02 v1.1: the PDF written by *Sauvegarder en PDF*.
//!
//! - [`records_pages`]: which records are saved (§2.6);
//! - [`draw_pages`]: PRN-01 pages + layout objects + values → [`PdfPage`];
//! - [`write_pdf`]: a new file (§2.2–2.5); [`append_pdf`]: an
//!   incremental update after an existing file (§2.7);
//! - [`save_records_as_pdf`]: the three above in one call;
//!   [`save_drawn_pdf`]: its writing half, for pages drawn by the caller;
//! - [`PdfReader`]: a minimal reader (xref, trailer, objects by number);
//! - [`TrueType`]: a minimal TrueType reader and subsetter (cmap format 4,
//!   glyf / loca, hmtx). The font bytes always come from the caller.
//!
//! File form: CR LF line ends; top-level dictionary entries on their own
//! line, indented by a TAB; every stream Flate-encoded with an indirect
//! `/Length` written right after it; a classic xref, no object streams.
//! Object numbers are given at first reference (the first page's content
//! 1, its length 2, its font 3, the page 4, `/Pages` 5), objects are
//! written per page (stream, length, page), then fonts, `/Pages`,
//! `/Catalog`, `/Info`.
//!
//! v1.1 (§2.8) adds to the drawing model: shapes with borders and dashes
//! ([`Shape::Path`]), styled text runs with alignment and wrapping
//! ([`Shape::Block`]), container images ([`Shape::Image`], JPEG kept as
//! is, PNG decoded by [`image`]), chart rasters ([`Shape::ChartImage`])
//! and vector button icons ([`Shape::Icon`]). Images go through a Form
//! XObject and make the page's `/Contents` an array of two streams.
//!
//! Conditional formatting (§2.8.7) leaves no trace of its own: the
//! caller resolves the conditions (LAY-05) and draws the resulting style
//! (font face, size, colour) like any other text.
//!
//! 🔸 `/ID` is BaseCraft's own: the MD5 of the bytes before the xref
//! (both values equal; on append, the first is kept and the second is the
//! MD5 of the whole new file before its xref).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;
use std::ops::Range;
use std::sync::Arc;

use fmfind::sort::FoundSet;
use fmfind::{RecordId, Table};

use crate::layouts::{Bounds, OBJ_LINE, Object, Part};
use crate::paginate::{
    Page, PageSetup, PartKind, Placed, PlacedPart, ReportPart, paginate, print_objects,
};
use crate::xlsx::{deflate, inflate};

pub mod image;
pub mod text;

use image::{decode_png, jpeg_info};

/// §2.4: the subset tag of the first font of a file (or appended
/// section); further fonts follow [`subset_tag`].
pub const SUBSET_TAG: &str = "AAAAAB+";
/// `/Creator`: BaseCraft's own name and version.
pub const CREATOR: &str = concat!("BaseCraft ", env!("CARGO_PKG_VERSION"));
/// §2.3 + §2.8: the only operators in a content stream (`f*` is used by
/// §2.8's fills though §2.3's list leaves it out), and `gs` for
/// [`Shape::Faded`] (🔸 how FileMaker writes one is not known).
pub const OPERATORS: [&str; 26] = [
    "q", "Q", "cm", "m", "l", "h", "W", "n", "f", "re", "rg", "w", "BT", "ET", "Tf", "Tm", "Tz",
    "Tj", "c", "RG", "S", "d", "B", "Do", "f*", "gs",
];

/// §2.8.4: the `n`-th subset tag of a file (0 → `AAAAAB+`, 1 →
/// `AAAAAC+`…), one per font in order of first use (🔸 FileMaker's order
/// only partly follows first use).
pub fn subset_tag(n: usize) -> String {
    let mut v = n + 1;
    let mut t = [b'A'; 6];
    for c in t.iter_mut().rev() {
        *c = b'A' + (v % 26) as u8;
        v /= 26;
    }
    format!("{}+", String::from_utf8_lossy(&t))
}

/// §2.8.4: text `Face` bits drawn here. Bold and italic are separate
/// fonts (the caller picks the face's [`Font`]), never synthesised.
pub const FACE_STRIKE: u16 = 1;
pub const FACE_SUPERSCRIPT: u16 = 4;
pub const FACE_SUBSCRIPT: u16 = 8;
pub const FACE_WORD_UNDERLINE: u16 = 64;
pub const FACE_DOUBLE_UNDERLINE: u16 = 128;
pub const FACE_UNDERLINE: u16 = 1024;
pub const FACE_HIGHLIGHT: u16 = 4096;
pub const FACE_CONDENSED: u16 = 8192;
pub const FACE_EXTENDED: u16 = 16384;

/// §2.8.3: Bézier control-point ratio for quarter circles (the value
/// that reproduces the spec's `13.431456` / `26.862912`).
pub const KAPPA: f64 = 0.552_284_8;
/// §2.8.5: line pitch / text size (15 pt for 12 pt text, 🔸 scaled).
pub const LEADING: f64 = 1.25;

/// PRN-02 v1.8–v1.9 §2.1a (F33–F35): the line box of one line of text
/// with ascent `asc` and descent `desc` (points, both positive), for
/// centre and bottom alignment in print and Browse mode alike: its
/// height, each rounded up (19 = 15 + 4 for Arial 16 pt), and the
/// baseline below its top (the rounded ascent).
// ponytail: rounding up fits Arial 16 pt; other fonts 🔸.
pub fn line_box(asc: f64, desc: f64) -> (f64, f64) {
    (asc.ceil() + desc.ceil(), asc.ceil())
}

/// A line of text as FileMaker makes it, in points: how far its letters
/// reach above and below the baseline, and the room left below them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Line {
    pub ascent: f64,
    pub descent: f64,
    pub gap: f64,
}

impl Line {
    /// How far the next line is, single-spaced.
    pub fn height(&self) -> f64 {
        self.ascent + self.descent + self.gap
    }

    /// The line of this text and `other` side by side: the larger ascent, the
    /// larger descent and the larger gap, each on its own.
    pub fn with(self, other: Line) -> Line {
        Line {
            ascent: self.ascent.max(other.ascent),
            descent: self.descent.max(other.descent),
            gap: self.gap.max(other.gap),
        }
    }
}

/// The line FileMaker makes of `texts`, each its font file and its size, on
/// the screen and on paper. `None` where its rule isn't known yet: there
/// [`LEADING`] and [`line_box`] stand in for it.
pub fn line<'a>(texts: impl IntoIterator<Item = (&'a [u8], f64)>) -> Option<Line> {
    if cfg!(windows) {
        let lines = texts.into_iter().filter_map(|(file, size)| {
            let t = TrueType::parse(file)?;
            Some(windows_line(&t, size))
        });
        return Some(lines.reduce(Line::with).unwrap_or_default());
    }
    // 🔸 Linux, where there is no FileMaker to compare with.
    cfg!(target_os = "macos").then(|| {
        hhea_line(
            (texts.into_iter())
                .filter_map(|(file, size)| Some((hhea(&TrueType::parse(file)?), size))),
        )
    })
}

/// FileMaker's rule on Windows (LAY-04 §2.6.2, in PDFs of FileMaker Pro
/// 26.0.1): the font's own whole heights at this size, from its `VDMX` table
/// (OpenType), and its line gap to the nearest point, less what the heights of
/// `OS/2` have more than those of `hhea`.
/// 🔸 A font without such a table: the heights of `OS/2`, to the nearest point.
fn windows_line(t: &TrueType, size: f64) -> Line {
    let em = |v: i32| f64::from(v) * size / f64::from(t.units);
    let [up, down] = t.win.map(i32::from);
    let (ascent, descent) = t
        .whole_heights(size.round() as u16)
        .unwrap_or_else(|| (em(up).round(), em(down).round()));
    let more = up + down - (i32::from(t.ascent) - i32::from(t.descent));
    Line {
        ascent,
        descent,
        gap: em(i32::from(t.line_gap) - more).round().max(0.0),
    }
}

/// The ascent, descent and line gap of `t`'s `hhea` table, per point of size.
pub fn hhea(t: &TrueType) -> [f64; 3] {
    let em = |v: i16| f64::from(v) / f64::from(t.units);
    [em(t.ascent), -em(t.descent), em(t.line_gap)]
}

/// FileMaker's rule on macOS, from Preview of FileMaker Pro 26.0.1: the
/// ascent, descent and line gap of [`hhea`] times the size, each rounded to
/// the nearest point.
pub fn hhea_line(texts: impl Iterator<Item = ([f64; 3], f64)>) -> Line {
    let lines = texts.map(|([ascent, descent, gap], size)| Line {
        ascent: (ascent * size).round(),
        descent: (descent * size).round(),
        gap: (gap * size).round(),
    });
    lines.reduce(Line::with).unwrap_or_default()
}

/// §2.8.6: chart raster pixels per point.
pub const CHART_PX_PER_PT: f64 = 4.0;
/// §2.8.6: an icon's coordinate space (`0 0 24 24`).
pub const ICON_VIEW: f64 = 24.0;
/// §2.6: the record id drawn for *Enregistrement vierge* (no values).
pub const BLANK_RECORD: RecordId = 0;

// ------------------------------------------------------------ options

/// *Modèle de page* (§2.5). 🔸 `OneColumn` (*Continu*) and `TwoPageRight`
/// (*Recto verso*) are expected, not observed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageLayout {
    #[default]
    SinglePage,
    OneColumn,
    TwoColumnRight,
    TwoPageRight,
}

/// *Afficher* (§2.5). 🔸 `UseOutlines` (bookmarks) is expected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PageMode {
    UseNone,
    #[default]
    UseThumbs,
    UseOutlines,
}

/// A local time with its offset from UTC, in minutes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PdfDate {
    pub year: i32,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    pub offset_minutes: i32,
}

impl Default for PdfDate {
    fn default() -> Self {
        Self {
            year: 1970,
            month: 1,
            day: 1,
            hour: 0,
            minute: 0,
            second: 0,
            offset_minutes: 0,
        }
    }
}

impl PdfDate {
    /// `D:20261201094924+01'00'`.
    pub fn pdf(&self) -> String {
        let sign = if self.offset_minutes < 0 { '-' } else { '+' };
        let o = self.offset_minutes.unsigned_abs();
        format!(
            "D:{:04}{:02}{:02}{:02}{:02}{:02}{sign}{:02}'{:02}'",
            self.year,
            self.month,
            self.day,
            self.hour,
            self.minute,
            self.second,
            o / 60,
            o % 60
        )
    }
}

/// The step's options (§2.1) and the drawing defaults.
#[derive(Debug, Clone, PartialEq)]
pub struct PdfOptions {
    /// Options are stored in the step: `%PDF-1.4`, else `%PDF-1.6` (🔸).
    pub stored: bool,
    pub title: String,
    pub author: String,
    pub subject: String,
    pub keywords: String,
    /// *Agrandissement*: 1 = 100 %. 🔸 the *Ajuster…* choices.
    pub zoom: f64,
    pub page_layout: PageLayout,
    pub page_mode: PageMode,
    /// `/CreationDate` = `/ModDate`.
    pub date: PdfDate,
    /// 🔸 text size and colours come from the theme (LAY-04), not wired.
    pub font_size: f64,
    pub text_rgb: [f64; 3],
    pub line_rgb: [f64; 3],
}

impl Default for PdfOptions {
    fn default() -> Self {
        let grey = 40.0 / 255.0;
        Self {
            stored: false,
            title: String::new(),
            author: String::new(),
            subject: String::new(),
            keywords: String::new(),
            zoom: 1.0,
            page_layout: PageLayout::default(),
            page_mode: PageMode::default(),
            date: PdfDate::default(),
            font_size: 12.0,
            text_rgb: [grey; 3],
            line_rgb: [grey; 3],
        }
    }
}

/// A font supplied by the caller: its PostScript name, family and bytes.
#[derive(Debug, Clone, Copy)]
pub struct Font<'a> {
    pub name: &'a str,
    pub family: &'a str,
    pub data: &'a [u8],
}

// ------------------------------------------------------------ drawing model

/// What a page draws, in page coordinates (y down, points).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct PdfPage {
    pub groups: Vec<Group>,
}

/// A placed part: clipped to `bounds` (page coordinates), its shapes
/// translated to its top-left corner. Text lines are drawn when their top
/// is inside the clip, above `cut` when given (PRN-01 v1.7 PR14: the
/// piece's raised cut, in page coordinates; the clip reaches past it so
/// that the lines above it are drawn whole).
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub bounds: Bounds,
    pub shapes: Vec<Shape>,
    pub cut: Option<f64>,
    /// It starts its part: a line that begins above the clip (one centred in
    /// a lower box) is on no page before it, and is drawn here.
    pub starts: bool,
}

impl Group {
    /// Where a text line's top may be for it to be drawn ([`shown`]), from
    /// the group's top. Its letters may begin up to half a point above the
    /// line itself: their baseline is in whole points ([`Line`]).
    pub fn lines(&self) -> Range<f64> {
        let top = if self.starts { f64::MIN } else { -0.5 };
        top..self.cut.unwrap_or(self.bounds.bottom) - self.bounds.top - 0.5
    }
}

/// One object, in its part's coordinates, clipped to `bounds`.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    Fill {
        bounds: Bounds,
        rgb: [f64; 3],
    },
    /// One line of text per `\n` / `\r`, from the top-left corner.
    Text {
        bounds: Bounds,
        text: String,
        /// Index in the fonts given to [`write_pdf`]: `/FN<font + 1>`.
        font: usize,
        size: f64,
        rgb: [f64; 3],
    },
    /// §2.8.3: a rectangle (rounded when `radius` > 0), an ellipse or a
    /// line filling `bounds`. `dash` applies to stroked borders and
    /// lines (🔸 not to the filled ring of rounded shapes).
    Path {
        bounds: Bounds,
        geometry: Geometry,
        fill: Option<[f64; 3]>,
        stroke: Option<Stroke>,
        dash: Dash,
    },
    /// §2.8.4–2.8.5: styled runs, aligned and wrapped here.
    Block(TextBlock),
    /// §2.8.2: a container's image file (JPEG or PNG), 1 pt per pixel,
    /// centred in `bounds`. Unreadable data draws nothing.
    Image {
        bounds: Bounds,
        data: Arc<[u8]>,
    },
    /// A layout's own picture (JPEG or PNG), as large as `bounds` allows in
    /// its proportions, centred. 🔸 LAY-13 §2.2: what 10.2 (3 or 7) says.
    Picture {
        bounds: Bounds,
        data: Arc<[u8]>,
    },
    /// §2.8.6: a chart's raster (`rgba`, 4 bytes per pixel, rendered by
    /// the caller at [`CHART_PX_PER_PT`]) from the top-left corner. The
    /// frame is drawn by the caller as [`Shape::Path`]s.
    ChartImage {
        bounds: Bounds,
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    /// §2.8.6: a button icon, `size` points square, centred; `paths` in
    /// [`ICON_VIEW`] coordinates (y down, as SVG).
    Icon {
        bounds: Bounds,
        size: f64,
        paths: Vec<IconPath>,
    },
    /// LAY-06 v1.7 §2.5: an object rotated by `tenths` (counter-clockwise):
    /// `shapes`, laid out in its unrotated rectangle
    /// ([`Bounds::unrotated`](crate::layouts::Bounds::unrotated)), turned
    /// about the centre of `bounds` (the stored, rotated rectangle) with a
    /// transform matrix, text included. 🔸 Only multiples of 90° turn.
    Rotated {
        bounds: Bounds,
        tenths: u64,
        shapes: Vec<Shape>,
    },
    /// `shape` drawn at opacity `alpha`, 0 to 1.
    Faded {
        alpha: f64,
        shape: Box<Shape>,
    },
}

impl Shape {
    pub fn bounds(&self) -> &Bounds {
        match self {
            Shape::Fill { bounds, .. }
            | Shape::Text { bounds, .. }
            | Shape::Path { bounds, .. }
            | Shape::Image { bounds, .. }
            | Shape::Picture { bounds, .. }
            | Shape::ChartImage { bounds, .. }
            | Shape::Icon { bounds, .. }
            | Shape::Rotated { bounds, .. } => bounds,
            Shape::Block(b) => &b.bounds,
            Shape::Faded { shape, .. } => shape.bounds(),
        }
    }
}

/// [`Shape::Path`]'s outline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Geometry {
    Rect {
        radius: f64,
    },
    /// LAY-14 §2.2: a rectangle whose corners have their own radii:
    /// top-right, bottom-right, bottom-left, top-left.
    Round([f64; 4]),
    Ellipse,
    /// From the top-left to the bottom-right corner.
    Line,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stroke {
    pub width: f64,
    pub rgb: [f64; 3],
}

/// `border-style` (§2.8.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Dash {
    #[default]
    Solid,
    /// `[ 3.027374·w 3.027374·w ] 0 d`.
    Dashed,
    /// `[ 0.9999925·w … ] 0 d`.
    Dotted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Align {
    #[default]
    Left,
    Center,
    Right,
}

/// A text object: runs drawn one after the other, broken into lines at
/// `\r` / `\n` and, when `wrap`, between words to fit the width. Text
/// past the bottom is still written and hidden by the clip.
#[derive(Debug, Clone, PartialEq)]
pub struct TextBlock {
    pub bounds: Bounds,
    pub runs: Vec<Run>,
    pub align: Align,
    pub wrap: bool,
}

/// One style run.
#[derive(Debug, Clone, PartialEq)]
pub struct Run {
    pub text: String,
    /// Index in the fonts given to [`write_pdf`]: one font per face.
    pub font: usize,
    pub size: f64,
    pub rgb: [f64; 3],
    /// `FACE_*` bits.
    pub face: u16,
    /// The colour of [`FACE_HIGHLIGHT`].
    pub highlight: [f64; 3],
}

impl Run {
    /// Black, plain, yellow highlight.
    pub fn new(text: &str, font: usize, size: f64) -> Self {
        Self {
            text: text.into(),
            font,
            size,
            rgb: [0.0; 3],
            face: 0,
            highlight: [1.0, 1.0, 0.0],
        }
    }
}

/// A path segment, in icon coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Seg {
    Move(f64, f64),
    Line(f64, f64),
    Curve(f64, f64, f64, f64, f64, f64),
    Close,
}

/// One icon element: filled `f*`, stroked `S`, or both `B`.
#[derive(Debug, Clone, PartialEq)]
pub struct IconPath {
    pub segs: Vec<Seg>,
    pub fill: Option<[f64; 3]>,
    pub stroke: Option<Stroke>,
}

/// *Enregistrer* (§2.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Save {
    /// *Enregistrements en cours d'utilisation*: PRN-01's pages.
    Browsed,
    /// *Enregistrement actif*: one page. 🔸 its parts: the report of the
    /// current record alone, first page.
    Current,
    /// *Enregistrement vierge*: one page, the body of [`BLANK_RECORD`] 🔸.
    Blank,
}

/// The pages saved for `save` (§2.6).
pub fn records_pages<T: Table + ?Sized>(
    save: Save,
    parts: &[ReportPart],
    table: &T,
    found: &FoundSet,
    setup: &PageSetup,
) -> Vec<Page> {
    let one = |r| {
        let mut p = paginate(parts, table, &FoundSet::new(vec![r]), setup);
        p.truncate(1);
        p
    };
    match save {
        Save::Browsed => paginate(parts, table, found, setup),
        Save::Current => one(found.current_record().unwrap_or(BLANK_RECORD)),
        Save::Blank => one(BLANK_RECORD),
    }
}

/// PRN-01 `pages` as drawings. `parts` are the layout's parts and
/// `report` their [`crate::paginate::report_parts`] (same order);
/// `objects` the layout's objects, back to front. `content` gives the text
/// an object shows on a page and placed part (a field's value, a text
/// with its merge fields resolved), `None` for nothing. Lines are filled
/// with `line_rgb`; 🔸 other shapes (theme fills) are not drawn.
/// « Masquer à l'impression » and sliding follow
/// [`print_objects`], measured with `font`.
#[allow(clippy::too_many_arguments)]
pub fn draw_pages(
    pages: &[Page],
    parts: &[Part],
    report: &[ReportPart],
    objects: &[Object],
    content: impl Fn(&Page, &PlacedPart, &Object) -> Option<String>,
    font: &TrueType,
    setup: &PageSetup,
    opts: &PdfOptions,
) -> Vec<PdfPage> {
    let measure = |t: &str| font.width(t, opts.font_size);
    pages
        .iter()
        .map(|page| PdfPage {
            groups: page
                .parts
                .iter()
                .filter_map(|placed| {
                    let i = part_index(report, &placed.placed)?;
                    let part = parts.get(i)?;
                    // A cut piece (PRN-01 v1.6 §2.7, PR13) draws the part
                    // moved up by where it starts, clipped to the piece
                    // (the group's bounds): objects reaching into it too.
                    let part_top = part.top().unwrap_or(0.0);
                    let top = part_top + placed.from;
                    let height = report.get(i).map_or(0.0, |r| r.height);
                    let objs: Vec<&Object> = objects
                        .iter()
                        .filter(|o| part.objects.contains(&o.id))
                        .filter(|o| {
                            o.bounds.is_none_or(|b| {
                                placed.meets(b.top - part_top, b.bottom - part_top, height)
                            })
                        })
                        .collect();
                    let text = |o: &Object| content(page, placed, o);
                    let drawn = print_objects(objs.iter().copied(), text, &measure);
                    let shapes = drawn
                        .iter()
                        .filter_map(|d| {
                            let o = objs.iter().find(|o| o.id == d.id)?;
                            let bounds = Bounds {
                                top: d.bounds.top - top,
                                bottom: d.bounds.bottom - top,
                                ..d.bounds
                            };
                            if o.kind == OBJ_LINE {
                                return Some(Shape::Fill {
                                    bounds,
                                    rgb: opts.line_rgb,
                                });
                            }
                            Some(Shape::Text {
                                bounds,
                                text: content(page, placed, o)?,
                                font: 0,
                                size: opts.font_size,
                                rgb: opts.text_rgb,
                            })
                        })
                        .collect();
                    Some(Group {
                        bounds: Bounds {
                            top: placed.y,
                            left: setup.margin,
                            bottom: placed.y + placed.clip,
                            right: setup.width - setup.margin,
                        },
                        shapes,
                        cut: (placed.clip > placed.height).then_some(placed.y + placed.height),
                        starts: placed.from == 0.0,
                    })
                })
                .collect(),
        })
        .collect()
}

/// The layout part a placed part comes from.
fn part_index(report: &[ReportPart], placed: &Placed) -> Option<usize> {
    report.iter().position(|r| match (placed, &r.kind) {
        (Placed::Header, PartKind::Header)
        | (Placed::Body(_), PartKind::Body)
        | (Placed::GrandSummary, PartKind::GrandSummary)
        | (Placed::Footer, PartKind::Footer) => true,
        (Placed::SubSummary { field, leading, .. }, PartKind::LeadingSubSummary(f)) => {
            *leading && f == field
        }
        (Placed::SubSummary { field, leading, .. }, PartKind::TrailingSubSummary(f)) => {
            !*leading && f == field
        }
        _ => false,
    })
}

/// *Sauvegarder en PDF* in one call: `pages` (PRN-01, see
/// [`records_pages`]) drawn from the layout and written with `font`;
/// appended to `existing` when given (*Ajouter au PDF existant*).
#[allow(clippy::too_many_arguments)]
pub fn save_records_as_pdf(
    pages: &[Page],
    parts: &[Part],
    report: &[ReportPart],
    objects: &[Object],
    content: impl Fn(&Page, &PlacedPart, &Object) -> Option<String>,
    font: Font,
    setup: &PageSetup,
    opts: &PdfOptions,
    existing: Option<&[u8]>,
) -> Result<Vec<u8>, &'static str> {
    let tt = TrueType::parse(font.data).ok_or("unreadable font")?;
    let drawn = draw_pages(pages, parts, report, objects, content, &tt, setup, opts);
    save_drawn_pdf(&drawn, setup, &[font], opts, existing)
}

/// The writing half of [`save_records_as_pdf`], for pages the caller has
/// drawn itself: a new file ([`write_pdf`]), or appended to `existing`
/// ([`append_pdf`], *Ajouter au PDF existant*).
pub fn save_drawn_pdf(
    pages: &[PdfPage],
    setup: &PageSetup,
    fonts: &[Font],
    opts: &PdfOptions,
    existing: Option<&[u8]>,
) -> Result<Vec<u8>, &'static str> {
    match existing {
        Some(old) => append_pdf(old, pages, setup, fonts, opts),
        None => write_pdf(pages, setup, fonts, opts),
    }
}

// ------------------------------------------------------------ writer

/// A number with at most 6 decimals, trailing zeros removed.
pub fn num(v: f64) -> String {
    let s = format!("{v:.6}");
    let s = s.trim_end_matches('0').trim_end_matches('.');
    if s == "-0" { "0".into() } else { s.into() }
}

/// A text string: literal when printable ASCII, else UTF-16BE hex.
fn text_string(s: &str) -> String {
    if s.chars().all(|c| (' '..='~').contains(&c)) {
        let mut o = String::from("(");
        for c in s.chars() {
            if matches!(c, '(' | ')' | '\\') {
                o.push('\\');
            }
            o.push(c);
        }
        o + ")"
    } else {
        let mut o = String::from("<FEFF");
        for u in s.encode_utf16() {
            let _ = write!(o, "{u:04X}");
        }
        o + ">"
    }
}

/// Upper-case hex digits.
pub fn hex(b: &[u8]) -> String {
    b.iter().fold(String::new(), |mut s, x| {
        let _ = write!(s, "{x:02X}");
        s
    })
}

/// A top-level dictionary: one entry per line, TAB-indented.
fn dict(entries: &[(&str, String)]) -> String {
    let mut s = String::from("<<\r\n");
    for (k, v) in entries {
        let _ = write!(s, "\t/{k} {v}\r\n");
    }
    s + ">>"
}

fn r(n: u32) -> String {
    format!("{n} 0 R")
}

/// A zlib (`FlateDecode`) stream: header, raw DEFLATE, Adler-32.
fn zlib(data: &[u8]) -> Vec<u8> {
    let mut o = vec![0x78, 0x01];
    o.extend(deflate(data));
    let (mut a, mut b) = (1u32, 0u32);
    for &x in data {
        a = (a + u32::from(x)) % 65_521;
        b = (b + a) % 65_521;
    }
    o.extend(((b << 16) | a).to_be_bytes());
    o
}

struct Writer {
    buf: Vec<u8>,
    /// Object number → offset, for the objects of this section.
    offsets: BTreeMap<u32, usize>,
    next: u32,
}

impl Writer {
    fn alloc(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }

    fn obj(&mut self, n: u32, body: &str) {
        self.offsets.insert(n, self.buf.len());
        let s = format!("{n} 0 obj\r\n{body}\r\nendobj\r\n");
        self.buf.extend(s.as_bytes());
    }

    /// Stream `n` (compressed), then its length as object `len`.
    fn stream(&mut self, n: u32, len: u32, extra: &[(&str, String)], data: &[u8]) {
        let z = zlib(data);
        let mut e = vec![("Filter", "/FlateDecode".to_string()), ("Length", r(len))];
        e.extend(extra.iter().cloned());
        self.offsets.insert(n, self.buf.len());
        let head = format!("{n} 0 obj\r\n{}\r\nstream\r\n", dict(&e));
        self.buf.extend(head.as_bytes());
        self.buf.extend(&z);
        self.buf.extend(b"\r\nendstream\r\nendobj\r\n");
        self.obj(len, &z.len().to_string());
    }

    /// The xref section (runs of consecutive numbers; `full` adds the
    /// free entry 0) and the trailer.
    fn finish(mut self, full: bool, trailer: &[(&str, String)]) -> Vec<u8> {
        let at = self.buf.len();
        let mut entries: Vec<(u32, String)> = self
            .offsets
            .iter()
            .map(|(&n, &o)| (n, format!("{o:010} 00000 n\r\n")))
            .collect();
        if full {
            entries.insert(0, (0, "0000000000 65535 f\r\n".into()));
        }
        let mut x = String::from("xref\r\n");
        let mut i = 0;
        while i < entries.len() {
            let mut j = i + 1;
            while j < entries.len() && entries[j].0 == entries[j - 1].0 + 1 {
                j += 1;
            }
            let _ = write!(x, "{} {}\r\n", entries[i].0, j - i);
            for e in &entries[i..j] {
                x.push_str(&e.1);
            }
            i = j;
        }
        let _ = write!(
            x,
            "trailer\r\n{}\r\nstartxref\r\n{at}\r\n%%EOF\r\n",
            dict(trailer)
        );
        self.buf.extend(x.as_bytes());
        self.buf
    }
}

/// A font as used in this file section.
struct FontUse<'a> {
    font: Font<'a>,
    tt: TrueType<'a>,
    /// Glyph → the first character drawn with it.
    glyphs: BTreeMap<u16, char>,
    num: Option<u32>,
}

fn fonts_of<'a>(fonts: &[Font<'a>]) -> Result<Vec<FontUse<'a>>, &'static str> {
    fonts
        .iter()
        .map(|&font| {
            Ok(FontUse {
                font,
                tt: TrueType::parse(font.data).ok_or("unreadable font")?,
                glyphs: BTreeMap::new(),
                num: None,
            })
        })
        .collect()
}

fn rect(b: &Bounds) -> String {
    let (l, t, r, bo) = (num(b.left), num(b.top), num(b.right), num(b.bottom));
    format!("{l} {t} m\r\n{r} {t} l\r\n{r} {bo} l\r\n{l} {bo} l\r\nh\r\nW\r\nn\r\n")
}

fn rgb(c: &[f64; 3]) -> String {
    format!("{} {} {} rg\r\n", num(c[0]), num(c[1]), num(c[2]))
}

fn stroke_rgb(c: &[f64; 3]) -> String {
    format!("{} {} {} RG\r\n", num(c[0]), num(c[1]), num(c[2]))
}

/// `x y`.
fn pt(x: f64, y: f64) -> String {
    format!("{} {}", num(x), num(y))
}

/// An image drawn through a Form XObject; also the key that shares one
/// XObject between pages.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Pic {
    /// A JPEG or PNG file.
    File(Arc<[u8]>),
    /// RGBA pixels, width, height.
    Raster(Vec<u8>, u32, u32),
}

/// One page's content as it is built.
#[derive(Default)]
struct Out {
    s: String,
    /// Where the second stream starts (§2.8.1): the first image.
    split: Option<usize>,
    /// Fonts in `/FN` order (§2.8.4: per page, first use).
    fonts: Vec<usize>,
    /// Images in `/Fm` order.
    pics: Vec<Pic>,
    /// Opacities in `/GS` order, as written.
    alphas: Vec<String>,
    text: bool,
    sizes: Sizes,
}

/// The size in pixels of each picture drawn so far, by where its bytes are
/// (the pages being written keep them there); `None`: unreadable.
type Sizes = HashMap<*const u8, Option<(u32, u32)>>;

impl Out {
    fn font(&mut self, f: usize) -> usize {
        self.text = true;
        match self.fonts.iter().position(|&x| x == f) {
            Some(i) => i + 1,
            None => {
                self.fonts.push(f);
                self.fonts.len()
            }
        }
    }

    /// `q <matrix> cm /Fmk Do Q`, opening the second stream at the first.
    fn pic(&mut self, p: Pic, matrix: &str) {
        let k = match self.pics.iter().position(|x| *x == p) {
            Some(i) => i + 1,
            None => {
                self.pics.push(p);
                self.pics.len()
            }
        };
        self.split.get_or_insert(self.s.len());
        let _ = write!(self.s, "q\r\n{matrix} cm\r\n/Fm{k} Do\r\nQ\r\n");
    }
}

/// A page's content stream (§2.3, §2.8).
fn content(page: &PdfPage, setup: &PageSetup, fonts: &mut [FontUse], sizes: Sizes) -> Out {
    let mut o = Out {
        s: format!("1 0 0 -1 0 {} cm\r\n", num(setup.height)),
        sizes,
        ..Out::default()
    };
    o.s += &rect(&setup.printable.unwrap_or(Bounds {
        top: setup.margin,
        left: setup.margin,
        bottom: setup.height - setup.margin,
        right: setup.width - setup.margin,
    }));
    for g in &page.groups {
        let b = &g.bounds;
        o.s += "q\r\n";
        o.s += &rect(b);
        let _ = write!(o.s, "1 0 0 1 {} {} cm\r\n", num(b.left), num(b.top));
        for shape in &g.shapes {
            put_shape(&mut o, shape, g, fonts);
        }
        o.s += "Q\r\n";
    }
    o
}

/// The cosine and sine of [`Shape::Rotated`]'s turn by `tenths`: y is down,
/// q clockwise quarter turns about the centre are (x, y) →
/// (x cos − y sin, x sin + y cos). Other angles (a chart's axis labels)
/// turn the same way.
pub fn turn(tenths: u64) -> (f64, f64) {
    match crate::layouts::clockwise_quarters(tenths) {
        Some(q) => [(1.0, 0.0), (0.0, 1.0), (-1.0, 0.0), (0.0, -1.0)][usize::from(q)],
        None => {
            let a = -((tenths % 3600) as f64 / 10.0).to_radians();
            (a.cos(), a.sin())
        }
    }
}

/// One shape of group `g`, clipped to its bounds; a rotated object's
/// shapes inside its turn.
fn put_shape(o: &mut Out, shape: &Shape, g: &Group, fonts: &mut [FontUse]) {
    if let Shape::Faded { alpha, shape } = shape {
        let a = num(*alpha);
        let k = o.alphas.iter().position(|x| *x == a).unwrap_or_else(|| {
            o.alphas.push(a);
            o.alphas.len() - 1
        });
        let _ = write!(o.s, "q\r\n/GS{} gs\r\n", k + 1);
        put_shape(o, shape, g, fonts);
        o.s += "Q\r\n";
        return;
    }
    if let Shape::Rotated {
        bounds,
        tenths,
        shapes,
    } = shape
    {
        let (cos, sin) = turn(*tenths);
        let (cx, cy) = (
            (bounds.left + bounds.right) / 2.0,
            (bounds.top + bounds.bottom) / 2.0,
        );
        let (e, f) = (cx - cos * cx + sin * cy, cy - sin * cx - cos * cy);
        o.s += "q\r\n";
        let m = [cos, sin, -sin, cos, e, f].map(num).join(" ");
        let _ = write!(o.s, "{m} cm\r\n");
        for s in shapes {
            put_shape(o, s, g, fonts);
        }
        o.s += "Q\r\n";
        return;
    }
    let bounds = shape.bounds();
    let (w, h) = (bounds.right - bounds.left, bounds.bottom - bounds.top);
    // A line's stroke reaches past its bounds.
    let pad = match shape {
        Shape::Path {
            geometry: Geometry::Line,
            stroke: Some(s),
            ..
        } => s.width,
        _ => 0.0,
    };
    o.s += "q\r\n";
    o.s += &rect(&Bounds {
        top: bounds.top - pad,
        left: bounds.left - pad,
        bottom: bounds.bottom + pad,
        right: bounds.right + pad,
    });
    let _ = write!(o.s, "1 0 0 1 {} cm\r\n", pt(bounds.left, bounds.top));
    // Where text lines may start, in the shape's coordinates: the
    // others are left out (PRN-01 v1.6–1.7, a cut part).
    let vis = g.lines();
    let vis = vis.start - bounds.top..vis.end - bounds.top;
    match shape {
        Shape::Fill { rgb: c, .. } => {
            o.s += &rgb(c);
            let _ = write!(o.s, "0 0 {} re\r\nf\r\n", pt(w, h));
        }
        Shape::Text {
            text,
            font,
            size,
            rgb: c,
            ..
        } => plain_text(o, text, *font, *size, c, fonts, &vis),
        Shape::Path {
            geometry,
            fill,
            stroke,
            dash,
            ..
        } => o.s += &path(*geometry, w, h, *fill, *stroke, *dash),
        Shape::Block(blk) => block(o, blk, fonts, &vis),
        Shape::Image { data, .. } | Shape::Picture { data, .. } => {
            let size = *o.sizes.entry(data.as_ptr()).or_insert_with(|| {
                jpeg_info(data)
                    .map(|(a, b, _)| (a, b))
                    .or_else(|| decode_png(data).map(|p| (p.width, p.height)))
            });
            if let Some((pw, ph)) = size {
                let (pw, ph) = (f64::from(pw), f64::from(ph));
                let k = match shape {
                    Shape::Picture { .. } => (w / pw).min(h / ph),
                    _ => 1.0,
                };
                let (pw, ph) = (pw * k, ph * k);
                let at = pt((w - pw) / 2.0, (h - ph) / 2.0 + ph);
                let m = format!("{} 0 0 {} {at}", num(k), num(-k));
                o.pic(Pic::File(data.clone()), &m);
            }
        }
        Shape::ChartImage {
            width,
            height,
            rgba,
            ..
        } => {
            let k = 1.0 / CHART_PX_PER_PT;
            let m = format!(
                "{} 0 0 {} 0 {}",
                num(k),
                num(-k),
                num(f64::from(*height) * k)
            );
            o.pic(Pic::Raster(rgba.clone(), *width, *height), &m);
        }
        Shape::Icon { size, paths, .. } => o.s += &icon(w, h, *size, paths),
        Shape::Rotated { .. } | Shape::Faded { .. } => {}
    }
    o.s += "Q\r\n";
}

/// Whether a text line whose top is `top` is drawn in `vis`: PRN-01 v1.7
/// (PR14, PR15), a line is drawn whole on the page holding its top, and
/// not written on the others.
pub fn shown(top: f64, vis: &Range<f64>) -> bool {
    top > vis.start - 1e-6 && top < vis.end - 1e-6
}

/// v1.0 text: one face, one line per `\n` / `\r`; lines outside `vis`
/// left out.
fn plain_text(
    o: &mut Out,
    text: &str,
    font: usize,
    size: f64,
    c: &[f64; 3],
    fonts: &mut [FontUse],
    vis: &Range<f64>,
) {
    let Some(f) = fonts.get_mut(font) else {
        return;
    };
    let units = f64::from(f.tt.units);
    let asc = f64::from(f.tt.ascent) * size / units;
    let line = (f64::from(f.tt.ascent) - f64::from(f.tt.descent) + f64::from(f.tt.line_gap)) * size
        / units;
    let mut base = asc;
    for l in text.split(['\r', '\n']) {
        let mut gids = String::new();
        for ch in l.chars().filter(|c| !c.is_control()) {
            let g = f.tt.glyph(ch);
            f.glyphs.entry(g).or_insert(ch);
            let _ = write!(gids, "{g:04X}");
        }
        if !gids.is_empty() && shown(base - asc, vis) {
            let n = o.font(font);
            o.s += "BT\r\n";
            o.s += &rgb(c);
            o.s += "100 Tz\r\n";
            let _ = write!(
                o.s,
                "1 0 0 -1 0 {} Tm\r\n/FN{n} {} Tf\r\n<{gids}> Tj\r\nET\r\n",
                num(base),
                num(size)
            );
        }
        base += line;
    }
}

/// `x0 y0 x1 y1` as a closed path `m l l l l h h` (§2.8.3).
fn box_path(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    format!(
        "{} m\r\n{} l\r\n{} l\r\n{} l\r\n{} l\r\nh\r\nh\r\n",
        pt(x0, y0),
        pt(x1, y0),
        pt(x1, y1),
        pt(x0, y1),
        pt(x0, y0)
    )
}

/// The corner radii (top-right, bottom-right, bottom-left, top-left) of a
/// box `w` × `h` as drawn: all reduced alike when two of one side are
/// longer than it together (CSS Backgrounds 3 §5.5).
pub fn reduced_radii(w: f64, h: f64, radii: [f64; 4]) -> [f64; 4] {
    let r = radii.map(|r| r.max(0.0));
    let k = (0..4).fold(1.0, |k: f64, i| {
        let (side, both) = (if i % 2 == 0 { h } else { w }, r[i] + r[(i + 1) % 4]);
        if both > side {
            k.min(side.max(0.0) / both)
        } else {
            k
        }
    });
    r.map(|r| r * k)
}

/// A rounded rectangle, from the top edge clockwise, one `c` per corner.
fn round_path(x0: f64, y0: f64, x1: f64, y1: f64, [a, b, c, d]: [f64; 4]) -> String {
    let k = |r: f64| r * KAPPA;
    format!(
        "{} m\r\n{} l\r\n{} {} {} c\r\n{} l\r\n{} {} {} c\r\n{} l\r\n{} {} {} c\r\n{} l\r\n{} {} {} c\r\nh\r\n",
        pt(x0 + d, y0),
        pt(x1 - a, y0),
        pt(x1 - a + k(a), y0),
        pt(x1, y0 + a - k(a)),
        pt(x1, y0 + a),
        pt(x1, y1 - b),
        pt(x1, y1 - b + k(b)),
        pt(x1 - b + k(b), y1),
        pt(x1 - b, y1),
        pt(x0 + c, y1),
        pt(x0 + c - k(c), y1),
        pt(x0, y1 - c + k(c)),
        pt(x0, y1 - c),
        pt(x0, y0 + d),
        pt(x0, y0 + d - k(d)),
        pt(x0 + d - k(d), y0),
        pt(x0 + d, y0),
    )
}

/// An ellipse: 4 `c`, starting at the left end.
fn ellipse_path(x0: f64, y0: f64, x1: f64, y1: f64) -> String {
    let (cx, cy) = ((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    let (kx, ky) = ((x1 - x0) / 2.0 * KAPPA, (y1 - y0) / 2.0 * KAPPA);
    format!(
        "{} m\r\n{} {} {} c\r\n{} {} {} c\r\n{} {} {} c\r\n{} {} {} c\r\nh\r\n",
        pt(x0, cy),
        pt(x0, cy - ky),
        pt(cx - kx, y0),
        pt(cx, y0),
        pt(cx + kx, y0),
        pt(x1, cy - ky),
        pt(x1, cy),
        pt(x1, cy + ky),
        pt(cx + kx, y1),
        pt(cx, y1),
        pt(cx - kx, y1),
        pt(x0, cy + ky),
        pt(x0, cy),
    )
}

fn dash_op(dash: Dash, width: f64) -> String {
    let k = match dash {
        Dash::Solid => return String::new(),
        Dash::Dashed => 3.027_374,
        Dash::Dotted => 0.999_992_5,
    };
    let v = num(k * width);
    format!("[ {v} {v} ] 0 d\r\n")
}

/// §2.8.3: a shape `w` × `h` from the origin.
fn path(
    g: Geometry,
    w: f64,
    h: f64,
    fill: Option<[f64; 3]>,
    stroke: Option<Stroke>,
    dash: Dash,
) -> String {
    let mut s = String::new();
    let b = stroke.map_or(0.0, |k| k.width);
    match g {
        Geometry::Line => {
            let Some(k) = stroke else { return s };
            // Extended by w/2 along the direction (|dx| + |dy| = w/2).
            let n = (w.abs() + h.abs()).max(f64::MIN_POSITIVE);
            let (ex, ey) = (b / 2.0 * w / n, b / 2.0 * h / n);
            let _ = write!(
                s,
                "{} w\r\n{}{}{} m\r\n{} l\r\nS\r\n",
                num(b),
                stroke_rgb(&k.rgb),
                dash_op(dash, b),
                pt(-ex, -ey),
                pt(w + ex, h + ey)
            );
        }
        Geometry::Rect { radius } if radius <= 0.0 => {
            if let Some(c) = fill {
                s += &rgb(&c);
                s += &box_path(b, b, w - b, h - b);
                s += "f*\r\n";
            }
            if let Some(k) = stroke {
                let d = b / 2.0;
                s += &dash_op(dash, b);
                for (a, z) in [
                    ((0.0, d), (w, d)),
                    ((0.0, h - d), (w, h - d)),
                    ((w - d, b), (w - d, h - b)),
                    ((d, b), (d, h - b)),
                ] {
                    let _ = write!(
                        s,
                        "{} w\r\n{}{} m\r\n{} l\r\nS\r\n",
                        num(b),
                        stroke_rgb(&k.rgb),
                        pt(a.0, a.1),
                        pt(z.0, z.1)
                    );
                }
            }
        }
        _ => {
            let rs = match g {
                Geometry::Rect { radius } => Some([radius; 4]),
                Geometry::Round(rs) => Some(rs),
                _ => None,
            }
            .map(|rs| reduced_radii(w, h, rs));
            let shape = |i: f64| match rs {
                Some(rs) => round_path(i, i, w - i, h - i, rs.map(|r| (r - i).max(0.0))),
                None => ellipse_path(i, i, w - i, h - i),
            };
            if let Some(c) = fill {
                s += &rgb(&c);
                s += &shape(b);
                s += "f*\r\n";
            }
            if let Some(k) = stroke {
                s += &rgb(&k.rgb);
                s += &shape(0.0);
                s += &shape(b);
                s += "f*\r\n";
            }
        }
    }
    s
}

/// §2.8.6: an icon centred in `w` × `h`, scaled from [`ICON_VIEW`].
fn icon(w: f64, h: f64, size: f64, paths: &[IconPath]) -> String {
    let k = size / ICON_VIEW;
    let v = num(ICON_VIEW);
    let mut s = format!(
        "q\r\n{} 0 0 {} {} cm\r\n0 0 m\r\n{v} 0 l\r\n{v} {v} l\r\n0 {v} l\r\nh\r\nW\r\nn\r\n",
        num(k),
        num(k),
        pt((w - size) / 2.0, (h - size) / 2.0)
    );
    for p in paths {
        if let Some(k) = p.stroke {
            let _ = write!(s, "{} w\r\n", num(k.width));
        }
        if let Some(c) = p.fill {
            s += &rgb(&c);
        }
        if let Some(k) = p.stroke {
            s += &stroke_rgb(&k.rgb);
        }
        for seg in &p.segs {
            let _ = match *seg {
                Seg::Move(x, y) => write!(s, "{} m\r\n", pt(x, y)),
                Seg::Line(x, y) => write!(s, "{} l\r\n", pt(x, y)),
                Seg::Curve(a, b, c, d, e, f) => {
                    write!(s, "{} {} {} c\r\n", pt(a, b), pt(c, d), pt(e, f))
                }
                Seg::Close => write!(s, "h\r\n"),
            };
        }
        s += match (p.fill.is_some(), p.stroke.is_some()) {
            (true, true) => "B\r\n",
            (false, true) => "S\r\n",
            (true, false) => "f*\r\n",
            (false, false) => "n\r\n",
        };
    }
    s + "Q\r\n"
}

/// A character with nothing to draw where the font has no glyph for it:
/// joiners, direction marks, variation selectors (an emoji's).
pub fn ignorable(c: char) -> bool {
    matches!(c, '\u{AD}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
        | '\u{2060}'..='\u{206F}' | '\u{FE00}'..='\u{FE0F}' | '\u{FEFF}')
}

/// Chinese, Japanese and Korean characters, full-width forms and emoji:
/// one em wide.
pub fn wide(c: char) -> bool {
    matches!(u32::from(c), 0x1100..=0x115F | 0x2E80..=0xA4CF | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF | 0xFE30..=0xFE4F | 0xFF00..=0xFF60 | 0xFFE0..=0xFFE6
        | 0x1F300..=0x1FAFF | 0x20000..=0x3FFFD)
}

/// What a character is to the place where a line may break ([`breaks`]).
#[derive(Clone, Copy, PartialEq)]
enum Sign {
    Space,
    Tab,
    /// `(`, `“`.
    Open,
    /// `)`, `”`, `、`.
    Close,
    /// `!`, `?`.
    Mark,
    /// `,`, `.`, `:`, `;`.
    Point,
    /// `"`, `'`, `’`, `«`, `»`.
    Quote,
    /// A no-break space or hyphen.
    Glue,
    /// `$`, `+`, a `-` with a digit after it.
    Before,
    /// `%`, `°`.
    After,
    /// Another `-`, `–`, `|`, a small kana.
    Hyphen,
    LongDash,
    Dots,
    Digit,
    Letter,
    /// An ideograph, a kana, a full-width form, an emoji.
    Wide,
}

/// What `c` is, with `next` after it.
fn sign(c: char, next: Option<char>) -> Sign {
    match c {
        ' ' => Sign::Space,
        '\t' => Sign::Tab,
        'a'..='z' | 'A'..='Z' => Sign::Letter,
        '0'..='9' => Sign::Digit,
        '-' if next.is_some_and(|n| n.is_ascii_digit()) => Sign::Before,
        '(' | '[' | '{' | '“' | '‘' | '‚' | '„' => Sign::Open,
        '（' | '［' | '｛' | '「' | '『' | '【' | '〈' | '《' | '〔' => Sign::Open,
        ')' | ']' | '}' | '”' => Sign::Close,
        '）' | '］' | '｝' | '」' | '』' | '】' | '〉' | '》' | '〕' => Sign::Close,
        '、' | '。' | '，' | '．' => Sign::Close,
        '!' | '?' | '！' | '？' => Sign::Mark,
        ',' | '.' | ':' | ';' => Sign::Point,
        '"' | '\'' | '’' | '«' | '»' => Sign::Quote,
        '\u{A0}' | '\u{202F}' | '\u{2011}' => Sign::Glue,
        '$' | '+' | '€' | '£' | '−' | '±' | '¥' | '¤' | '₩' | '№' | '´' | '＄' | '￥' => {
            Sign::Before
        }
        '%' | '°' | '¢' | '‰' | '′' | '″' | '％' => Sign::After,
        '-' | '|' | '‐' | '‒' | '–' | '⁄' | '\u{AD}' | '\u{200B}' => Sign::Hyphen,
        '\u{2002}' | '\u{2003}' | '\u{2009}' | '\u{200A}' => Sign::Hyphen,
        '・' | '：' | '；' | 'ー' | '々' | '〜' | '‼' | '゛' | '゜' | 'ゝ' | 'ゞ' | 'ヽ' | 'ヾ' => {
            Sign::Hyphen
        }
        'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'っ' | 'ゃ' | 'ゅ' | 'ょ' | 'ゎ' => {
            Sign::Hyphen
        }
        'ァ' | 'ィ' | 'ゥ' | 'ェ' | 'ォ' | 'ッ' | 'ャ' | 'ュ' | 'ョ' | 'ヮ' | 'ヵ' | 'ヶ' => {
            Sign::Hyphen
        }
        '—' => Sign::LongDash,
        '…' | '‥' => Sign::Dots,
        _ if wide(c) => Sign::Wide,
        _ => Sign::Letter,
    }
}

/// Whether a line may break between `a` and `b`, where `spaced` says that
/// spaces stand between them. As FileMaker Pro 26.0.1 breaks lines on a Mac
/// (its PDFs of 3,400 short texts with 186 signs): close to the Unicode rule
/// (UAX 14), but `“` and `”` are brackets, and `/` is a letter.
/// 🔸 Scripts that need a dictionary, such as Thai, break at spaces only.
fn breaks(a: Sign, spaced: bool, b: Sign) -> bool {
    use Sign::*;
    match (a, b) {
        (Tab, _) | (_, Tab) => true,
        (_, Space | Close | Mark | Point) | (Open, _) => false,
        (Quote, Open) | (LongDash, LongDash) => false,
        _ if spaced => true,
        (Quote | Glue, _) | (_, Quote | Glue | Hyphen) => false,
        (Before, Open | Letter | Digit | Wide) | (Close | Digit | Wide, After) => false,
        (Letter | Digit, Letter | Digit | Dots) | (Wide | Dots, Dots) | (Point, Digit) => false,
        _ => true,
    }
}

/// A run's drawn size and horizontal scale.
fn run_metrics(r: &Run) -> (f64, f64) {
    let size = if r.face & (FACE_SUPERSCRIPT | FACE_SUBSCRIPT) != 0 {
        r.size * 7.0 / 12.0
    } else {
        r.size
    };
    let tz = if r.face & FACE_CONDENSED != 0 {
        90.0
    } else if r.face & FACE_EXTENDED != 0 {
        110.0
    } else {
        100.0
    };
    (size, tz)
}

/// `c`'s advance in run `r`, in points.
fn advance(fonts: &[FontUse], r: &Run, c: char) -> f64 {
    fonts.get(r.font).map_or(0.0, |f| run_advance(&f.tt, r, c))
}

/// The tab stop after `w` points of a line: there is one every half inch,
/// whatever the size of the text (FileMaker Pro 26.0.1 on a Mac).
/// 🔸 A paragraph's own stops are not followed.
fn tab_stop(w: f64) -> f64 {
    const APART: f64 = 36.0;
    APART * ((w / APART).floor() + 1.0)
}

/// Where a line `w` points long ends after `c`, which is `cw` wide unless it
/// is a tab. What follows a tab stands as far after the stop as the line was
/// after a whole point.
pub fn line_end(w: f64, c: char, cw: f64) -> f64 {
    match c {
        '\t' => tab_stop(w) + w.fract(),
        _ => w + cw,
    }
}

/// `c`'s advance in run `r` drawn with `tt`, in points (size, super /
/// subscript and condensed / extended applied).
pub fn run_advance(tt: &TrueType, r: &Run, c: char) -> f64 {
    let (size, tz) = run_metrics(r);
    let g = tt.glyph(c);
    if g == 0 && ignorable(c) {
        return 0.0;
    }
    f64::from(tt.advance(g)) * size / f64::from(tt.units) * tz / 100.0
}

fn lines_of(b: &TextBlock, fonts: &[FontUse]) -> Vec<Vec<(usize, char)>> {
    wrap_runs(b, |r, c| advance(fonts, r, c))
}

/// §2.8.5: the lines of `b`, as (run, character), broken at `\r` / `\n`
/// and, when wrapping, at the last place ([`breaks`]: after a space or a
/// hyphen, beside a tab or an ideograph…) that keeps the line within the
/// width (a word longer than the line is not split). `adv` gives a
/// character's advance in a run ([`run_advance`]).
pub fn wrap_runs(b: &TextBlock, adv: impl Fn(&Run, char) -> f64) -> Vec<Vec<(usize, char)>> {
    wrap_runs_split(b, adv, false)
}

/// [`wrap_runs`]; with `split_words`, a word longer than the line is also
/// cut between two letters, after the last one that fits, with no hyphen
/// (LAY-08 §2.6, Browse mode; the PDF does not split).
pub fn wrap_runs_split(
    b: &TextBlock,
    adv: impl Fn(&Run, char) -> f64,
    split_words: bool,
) -> Vec<Vec<(usize, char)>> {
    let width = b.bounds.right - b.bounds.left;
    let mut lines: Vec<Vec<(usize, char)>> = vec![vec![]];
    let mut w = 0.0;
    // The last place inside the current line where it may break, after this
    // character: looked for once, however long a word is.
    let mut cut: Option<usize> = None;
    // The last sign other than a space, and whether spaces follow it.
    let (mut before, mut spaced) = (Sign::Letter, false);
    for (ri, r) in b.runs.iter().enumerate() {
        let after = (b.runs.get(ri + 1)).and_then(|r| r.text.chars().next());
        let mut signs = r.text.chars().peekable();
        while let Some(c) = signs.next() {
            if c == '\r' || c == '\n' {
                lines.push(vec![]);
                w = 0.0;
                cut = None;
                (before, spaced) = (Sign::Letter, false);
                continue;
            }
            if c.is_control() && c != '\t' {
                continue;
            }
            let cw = adv(r, c);
            // ponytail: half a point of play before an ideograph, or a label
            // in a box made to its width loses its last character to the
            // rounding of another version of the font.
            let play = if wide(c) { 0.5 } else { 1e-9 };
            let too_long = |w: f64| match c {
                ' ' => false,
                // A stop at the very end of the line is too far.
                '\t' => tab_stop(w) >= width,
                _ => w + cw > width + play,
            };
            // A variation selector and the like belong to the sign before.
            if !ignorable(c) || matches!(c, '\u{AD}' | '\u{200B}') {
                let here = sign(c, signs.peek().copied().or(after));
                if let Some(last) = lines.last().and_then(|l| l.len().checked_sub(1))
                    && breaks(before, spaced, here)
                {
                    cut = Some(last);
                }
                spaced = here == Sign::Space;
                if !spaced {
                    before = here;
                }
            }
            if b.wrap && too_long(w) {
                if let Some(line) = lines.last_mut()
                    && let Some(p) = cut.take()
                {
                    let rest = line.split_off(p + 1);
                    w = (rest.iter()).fold(0.0, |w, &(i, ch)| line_end(w, ch, adv(&b.runs[i], ch)));
                    lines.push(rest);
                }
                if split_words
                    && line_end(w, c, cw) > width + 1e-9
                    && lines.last().is_some_and(|l| !l.is_empty())
                {
                    lines.push(vec![]);
                    w = 0.0;
                }
            }
            if let Some(line) = lines.last_mut() {
                line.push((ri, c));
            }
            w = line_end(w, c, cw);
        }
    }
    lines
}

/// Whether the lines under and through a text and the color behind it are
/// drawn as FileMaker Pro 26.0.1 draws them in its PDFs on macOS. Elsewhere
/// they are where it puts them on Windows (F15, at 12 pt).
pub const MAC: bool = cfg!(target_os = "macos");

/// A line under or through a text.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mark {
    /// How far its middle is below the baseline of the text's line, in points.
    pub down: f64,
    pub thick: f64,
    /// Whether it is a word underline, which leaves the spaces out.
    pub words: bool,
}

/// The lines of a text with these style bits ([`FACE_UNDERLINE`] and the
/// others). It is given one size and `drawn` in another when it is raised or
/// lowered, its baseline then `low` below that of its line. `ascent`: its
/// font's, per point of size.
pub fn marks(face: u16, (size, drawn): (f64, f64), low: f64, ascent: f64) -> Vec<Mark> {
    // On macOS, a raised text has its line where the text beside it has.
    let under = if MAC { low.max(0.0) + 2.0 } else { low + 1.0 };
    let (up, thick) = if MAC {
        let thick = (drawn / 12.0).floor().max(1.0);
        ((ascent * drawn).round() / 2.0 - thick, thick)
    } else {
        // 🔸 5 pt above the baseline at 12 pt, scaled with the size.
        (5.0 * size / 12.0, 1.0)
    };
    let all = [
        (FACE_UNDERLINE, under, 1.0),
        (FACE_WORD_UNDERLINE, under, 1.0),
        (FACE_DOUBLE_UNDERLINE, under, 1.0),
        (FACE_DOUBLE_UNDERLINE, under + 2.0, 1.0),
        (FACE_STRIKE, low - up, thick),
    ];
    let own = all.into_iter().filter(|(bit, ..)| face & bit != 0);
    own.map(|(bit, down, thick)| Mark {
        down,
        thick,
        words: bit == FACE_WORD_UNDERLINE,
    })
    .collect()
}

/// How far the color behind a text of `size` goes above and below the baseline
/// of its `line`. On macOS it is as high as the line.
/// 🔸 Elsewhere from the font's ascent to its descent (`hhea`, [`hhea`]).
pub fn behind(size: f64, hhea: [f64; 3], line: &Line) -> (f64, f64) {
    if MAC {
        (line.ascent, line.descent + line.gap)
    } else {
        (hhea[0] * size, hhea[1] * size)
    }
}

/// §2.8.4–2.8.5: one `q q BT … ET Q Q` per run piece of each line.
fn block(o: &mut Out, b: &TextBlock, fonts: &mut [FontUse], vis: &Range<f64>) {
    let width = b.bounds.right - b.bounds.left;
    let lines = lines_of(b, fonts);
    let mut base = 0.0;
    let mut last_size = b.runs.first().map_or(0.0, |r| r.size);
    for (li, line) in lines.iter().enumerate() {
        let size = line
            .iter()
            .map(|&(i, _)| b.runs[i].size)
            .fold(0.0, f64::max);
        let size = if size > 0.0 { size } else { last_size };
        last_size = size;
        let asc = line
            .iter()
            .filter_map(|&(i, _)| {
                let r = &b.runs[i];
                let f = fonts.get(r.font)?;
                Some(f64::from(f.tt.ascent) * r.size / f64::from(f.tt.units))
            })
            .fold(0.0, f64::max);
        if li == 0 {
            base = asc;
        } else {
            base += LEADING * size;
        }
        // Wrapped lines too: a line outside the clip is left out.
        if !shown(base - asc, vis) {
            continue;
        }
        // Pieces: consecutive characters of one run, a tab on its own, and
        // where each ends. On macOS, a word underline has a line for each word.
        let word_ends = |i: usize, s: &str, c: char| {
            MAC && b.runs[i].face & FACE_WORD_UNDERLINE != 0 && s.ends_with(' ') && c != ' '
        };
        let mut pieces: Vec<(usize, String, f64)> = vec![];
        let mut full = 0.0;
        for &(i, c) in line {
            full = line_end(full, c, advance(fonts, &b.runs[i], c));
            match pieces.last_mut() {
                Some((j, s, end)) if *j == i && c != '\t' && s != "\t" && !word_ends(i, s, c) => {
                    s.push(c);
                    *end = full;
                }
                _ => pieces.push((i, c.to_string(), full)),
            }
        }
        let wid = |f: &[FontUse], i: usize, s: &str| -> f64 {
            s.chars().map(|c| advance(f, &b.runs[i], c)).sum()
        };
        let trail: f64 = line
            .iter()
            .rev()
            .take_while(|x| x.1 == ' ')
            .map(|&(i, c)| advance(fonts, &b.runs[i], c))
            .sum();
        let left = match b.align {
            Align::Left => 0.0,
            Align::Right => width - (full - trail),
            Align::Center => (width - (full - trail)) / 2.0,
        };
        let whole = hhea_line(pieces.iter().filter_map(|(i, ..)| {
            let r = &b.runs[*i];
            Some((hhea(&fonts.get(r.font)?.tt), r.size))
        }));
        // On macOS, the spaces at a line's end have no line and no color.
        let marked = if MAC { full - trail } else { full };
        let mut from = 0.0;
        for (i, s, end) in &pieces {
            let r = &b.runs[*i];
            let word = wid(fonts, *i, s.trim_end_matches(' '));
            // A tab shows its highlight, but no line.
            if s != "\t" {
                let wide = end.min(marked) - from;
                run(o, r, s, left + from, base, wide, word, &whole, fonts);
            } else if let Some(f) = fonts.get(r.font)
                && r.face & FACE_HIGHLIGHT != 0
            {
                let gap = highlight(r, f, &whole, left + from, base, end - from);
                let _ = write!(o.s, "q\r\n{gap}Q\r\n");
            }
            from = *end;
        }
    }
}

/// The highlight of run `r` of `line`, drawn with `f`, `w` wide from `x` on
/// ([`behind`]). On macOS it starts and ends at whole points.
fn highlight(r: &Run, f: &FontUse, line: &Line, x: f64, base: f64, w: f64) -> String {
    let (left, right) = if MAC {
        (x.round(), (x + w).round())
    } else {
        (x, x + w)
    };
    let (up, down) = behind(r.size, hhea(&f.tt), line);
    let (top, bottom) = (base - up, base + down);
    format!(
        "{}{} m\r\n{} l\r\n{} l\r\n{} l\r\nh\r\nf\r\n",
        rgb(&r.highlight),
        pt(left, top),
        pt(right, top),
        pt(right, bottom),
        pt(left, bottom)
    )
}

/// One run piece of `line` at `x` on baseline `base`, with its highlight
/// before and lines after, both `pw` wide (`word` without trailing spaces).
#[allow(clippy::too_many_arguments)]
fn run(
    o: &mut Out,
    r: &Run,
    s: &str,
    x: f64,
    base: f64,
    pw: f64,
    word: f64,
    line: &Line,
    fonts: &mut [FontUse],
) {
    let Some(f) = fonts.get_mut(r.font) else {
        return;
    };
    let (size, tz) = run_metrics(r);
    let low = if r.face & FACE_SUPERSCRIPT != 0 {
        -r.size / 2.0
    } else if r.face & FACE_SUBSCRIPT != 0 {
        r.size / 4.0
    } else {
        0.0
    };
    let mut gids = String::new();
    for ch in s.chars() {
        let g = f.tt.glyph(ch);
        if g == 0 && ignorable(ch) {
            continue;
        }
        f.glyphs.entry(g).or_insert(ch);
        let _ = write!(gids, "{g:04X}");
    }
    let n = o.font(r.font);
    o.s += "q\r\nq\r\n";
    if r.face & FACE_HIGHLIGHT != 0 && pw > 0.0 {
        o.s += &highlight(r, f, line, x, base, pw);
    }
    let ascent = hhea(&f.tt)[0];
    let _ = write!(
        o.s,
        "BT\r\n{}{} Tz\r\n1 0 0 -1 {} Tm\r\n/FN{n} {} Tf\r\n<{gids}> Tj\r\nET\r\n",
        rgb(&r.rgb),
        num(tz),
        pt(x, base + low),
        num(size)
    );
    for m in marks(r.face, (r.size, size), low, ascent) {
        let len = if m.words { word } else { pw };
        if len > 0.0 {
            let y = base + m.down;
            let _ = write!(
                o.s,
                "{} w\r\n{} m\r\n{} l\r\nS\r\n",
                num(m.thick),
                pt(x, y),
                pt(x + len, y)
            );
        }
    }
    o.s += "Q\r\nQ\r\n";
}

impl Writer {
    /// Stream `n` with `entries` (in order, `/Length` given as `len`),
    /// its data already encoded, then the length object.
    fn put(&mut self, n: u32, len: u32, entries: &[(&str, String)], encoded: &[u8]) {
        self.offsets.insert(n, self.buf.len());
        let head = format!("{n} 0 obj\r\n{}\r\nstream\r\n", dict(entries));
        self.buf.extend(head.as_bytes());
        self.buf.extend(encoded);
        self.buf.extend(b"\r\nendstream\r\nendobj\r\n");
        self.obj(len, &encoded.len().to_string());
    }

    /// An image XObject (§2.8.2).
    #[allow(clippy::too_many_arguments)]
    fn image(
        &mut self,
        n: u32,
        w: u32,
        h: u32,
        space: &str,
        smask: Option<u32>,
        filter: &str,
        encoded: &[u8],
    ) {
        let len = self.alloc();
        let mut e = vec![
            ("Type", "/XObject".to_string()),
            ("Subtype", "/Image".into()),
            ("Width", w.to_string()),
            ("Height", h.to_string()),
            ("BitsPerComponent", "8".into()),
            ("ColorSpace", space.into()),
        ];
        if let Some(m) = smask {
            e.push(("SMask", r(m)));
        }
        e.push(("Filter", filter.into()));
        e.push(("Length", r(len)));
        self.put(n, len, &e, encoded);
    }

    /// Form `n` drawing image `img` (`w` × `h` px) as `/Im1`.
    fn form(&mut self, n: u32, w: u32, h: u32, img: u32, grey: bool) {
        let res = self.alloc();
        let len = self.alloc();
        let proc = if grey { "/ImageB" } else { "/ImageC" };
        self.obj(
            res,
            &dict(&[
                ("ProcSet", format!("[ {proc} /PDF ]")),
                ("XObject", format!("<< /Im1 {} >>", r(img))),
            ]),
        );
        let body = format!("q\r\n{w} 0 0 {h} 0 0 cm\r\n/Im1 Do\r\nQ\r\n");
        let z = zlib(body.as_bytes());
        self.put(
            n,
            len,
            &[
                ("Type", "/XObject".into()),
                ("Subtype", "/Form".into()),
                ("FormType", "1".into()),
                ("BBox", format!("[ 0 0 {w} {h} ]")),
                ("Resources", r(res)),
                ("Filter", "/FlateDecode".into()),
                ("Length", r(len)),
            ],
            &z,
        );
    }
}

/// §2.8.2: the Form XObject `form` and the objects behind it: the image
/// (JPEG as is, else Flate pixels), and with alpha its `/SMask` plus the
/// unused Form around the mask.
fn emit_pic(w: &mut Writer, form: u32, p: &Pic) {
    let img = w.alloc();
    if let Pic::File(d) = p
        && let Some((pw, ph, comps)) = jpeg_info(d)
    {
        let space = match comps {
            1 => "/DeviceGray",
            4 => "/DeviceCMYK",
            _ => "/DeviceRGB",
        };
        w.image(img, pw, ph, space, None, "/DCTDecode", d);
        w.form(form, pw, ph, img, comps == 1);
        return;
    }
    let px = match p {
        Pic::File(d) => decode_png(d),
        Pic::Raster(rgba, pw, ph) => {
            let n = (*pw as usize) * (*ph as usize);
            (rgba.len() >= 4 * n).then(|| image::Pixels {
                width: *pw,
                height: *ph,
                channels: 3,
                color: rgba[..4 * n]
                    .chunks(4)
                    .flat_map(|c| c[..3].iter().copied())
                    .collect(),
                alpha: Some(rgba[..4 * n].chunks(4).map(|c| c[3]).collect()),
            })
        }
    };
    let Some(px) = px else {
        // Keep the reserved numbers valid objects.
        w.obj(img, "null");
        w.obj(form, "null");
        return;
    };
    let grey = px.channels == 1;
    let space = if grey { "/DeviceGray" } else { "/DeviceRGB" };
    let mask = px.alpha.as_ref().map(|_| w.alloc());
    w.image(
        img,
        px.width,
        px.height,
        space,
        mask,
        "/FlateDecode",
        &zlib(&px.color),
    );
    if let (Some(m), Some(a)) = (mask, &px.alpha) {
        w.image(
            m,
            px.width,
            px.height,
            "/DeviceGray",
            None,
            "/FlateDecode",
            &zlib(a),
        );
        let unused = w.alloc();
        w.form(unused, px.width, px.height, m, true);
    }
    w.form(form, px.width, px.height, img, grey);
}

/// Writes the pages (stream(s), length, page each), giving numbers at
/// first reference; returns the page numbers and the parent `/Pages`.
fn emit_pages(
    w: &mut Writer,
    pages: &[PdfPage],
    setup: &PageSetup,
    fonts: &mut [FontUse],
) -> (Vec<u32>, u32) {
    let mut parent = None;
    let mut kids = vec![];
    let mut forms: BTreeMap<Pic, u32> = BTreeMap::new();
    let mut sizes = Sizes::new();
    for p in pages {
        let mut out = content(p, setup, fonts, sizes);
        sizes = std::mem::take(&mut out.sizes);
        let c = w.alloc();
        let l = w.alloc();
        for &f in &out.fonts {
            if fonts[f].num.is_none() {
                fonts[f].num = Some(w.alloc());
            }
        }
        let mut new = vec![];
        let fm: Vec<u32> = out
            .pics
            .iter()
            .map(|pic| {
                *forms.entry(pic.clone()).or_insert_with(|| {
                    let n = w.alloc();
                    new.push((n, pic));
                    n
                })
            })
            .collect();
        let pg = w.alloc();
        let par = match parent {
            Some(x) => x,
            None => *parent.insert(w.alloc()),
        };
        let bytes = out.s.as_bytes();
        let at = out.split.unwrap_or(bytes.len());
        w.stream(c, l, &[], &bytes[..at]);
        for (n, pic) in new {
            emit_pic(w, n, pic);
        }
        let contents = match out.split {
            Some(_) => {
                let c2 = w.alloc();
                let l2 = w.alloc();
                w.stream(c2, l2, &[], &bytes[at..]);
                format!("[ {} {} ]", r(c), r(c2))
            }
            None => r(c),
        };
        let mut res = String::from(if out.text {
            "<< /ProcSet [ /PDF /Text ]"
        } else {
            "<< /ProcSet [ /PDF ]"
        });
        if !out.fonts.is_empty() {
            res += " /Font <<";
            for (i, &f) in out.fonts.iter().enumerate() {
                let n = fonts[f].num.unwrap_or(0);
                let _ = write!(res, " /FN{} {}", i + 1, r(n));
            }
            res += " >>";
        }
        if !fm.is_empty() {
            res += " /XObject <<";
            for (i, n) in fm.iter().enumerate() {
                let _ = write!(res, " /Fm{} {}", i + 1, r(*n));
            }
            res += " >>";
        }
        if !out.alphas.is_empty() {
            res += " /ExtGState <<";
            for (i, a) in out.alphas.iter().enumerate() {
                let _ = write!(res, " /GS{} << /ca {a} /CA {a} >>", i + 1);
            }
            res += " >>";
        }
        res += " >>";
        w.obj(
            pg,
            &dict(&[
                ("Type", "/Page".into()),
                ("Parent", r(par)),
                (
                    "MediaBox",
                    format!("[ 0 0 {} {} ]", num(setup.width), num(setup.height)),
                ),
                ("Resources", res),
                ("Contents", contents),
            ]),
        );
        kids.push(pg);
    }
    let par = parent.unwrap_or_else(|| w.alloc());
    (kids, par)
}

/// §2.4: each used font as Type0 + CIDFontType2 + descriptor + subset.
/// v1.1: in order of first use, tagged `AAAAAB+`, `AAAAAC+`…; weight,
/// italic angle and fixed pitch from the font (OS/2, post).
fn emit_fonts(w: &mut Writer, fonts: &[FontUse]) {
    let mut used: Vec<(u32, &FontUse)> = fonts.iter().filter_map(|f| Some((f.num?, f))).collect();
    used.sort_by_key(|u| u.0);
    for (i, (t0, f)) in used.into_iter().enumerate() {
        let [cid, info, desc, set, set_l, file, file_l, uni, uni_l] = [(); 9].map(|()| w.alloc());
        let name = format!("/{}{}", subset_tag(i), f.font.name);
        let units = f64::from(f.tt.units);
        let k = |v: i16| num((f64::from(v) * 1000.0 / units).round());
        let mut keep: BTreeSet<u16> = f.glyphs.keys().copied().collect();
        keep.insert(0);
        let keep = f.tt.closure(&keep);
        let mut wa = String::from("[");
        for &g in f.glyphs.keys() {
            let adv = f64::from(f.tt.advance(g)) * 1000.0 / units;
            let _ = write!(wa, " {g} [ {} ]", num(adv.round()));
        }
        wa += " ]";
        w.obj(
            t0,
            &dict(&[
                ("Type", "/Font".into()),
                ("Subtype", "/Type0".into()),
                ("BaseFont", name.clone()),
                ("Encoding", "/Identity-H".into()),
                ("DescendantFonts", format!("[ {} ]", r(cid))),
                ("ToUnicode", r(uni)),
            ]),
        );
        w.obj(
            cid,
            &dict(&[
                ("Type", "/Font".into()),
                ("Subtype", "/CIDFontType2".into()),
                ("BaseFont", name.clone()),
                ("DW", "750".into()),
                ("W", wa),
                ("CIDSystemInfo", r(info)),
                ("FontDescriptor", r(desc)),
                ("CIDToGIDMap", "/Identity".into()),
            ]),
        );
        w.obj(
            info,
            &dict(&[
                ("Registry", "(Adobe)".into()),
                ("Ordering", "(Identity)".into()),
                ("Supplement", "0".into()),
            ]),
        );
        let b = f.tt.bbox;
        w.obj(
            desc,
            &dict(&[
                ("Type", "/FontDescriptor".into()),
                ("FontName", name),
                ("FontFamily", text_string(f.font.family)),
                ("FontStretch", "/Normal".into()),
                ("FontWeight", f.tt.weight.to_string()),
                (
                    "FontBBox",
                    format!("[ {} {} {} {} ]", k(b[0]), k(b[1]), k(b[2]), k(b[3])),
                ),
                ("ItalicAngle", num(f.tt.italic_angle)),
                ("Ascent", k(f.tt.ascent)),
                ("Descent", k(f.tt.descent)),
                ("CapHeight", k(f.tt.cap_height)),
                ("XHeight", k(f.tt.x_height)),
                ("StemV", "80".into()),
                ("CIDSet", r(set)),
                (
                    "Flags",
                    (34 + u8::from(f.tt.fixed_pitch) + 64 * u8::from(f.tt.italic_angle != 0.0))
                        .to_string(),
                ),
                ("FontFile2", r(file)),
            ]),
        );
        let max = keep.last().copied().unwrap_or(0);
        let mut bits = vec![0u8; usize::from(max) / 8 + 1];
        for &g in &keep {
            bits[usize::from(g) / 8] |= 0x80 >> (g % 8);
        }
        w.stream(set, set_l, &[], &bits);
        let sub = f.tt.subset(&keep);
        w.stream(file, file_l, &[("Length1", sub.len().to_string())], &sub);
        w.stream(uni, uni_l, &[], to_unicode(&f.glyphs).as_bytes());
    }
}

/// The ToUnicode CMap: glyph → UTF-16BE.
fn to_unicode(glyphs: &BTreeMap<u16, char>) -> String {
    let mut s = String::from(
        "/CIDInit /ProcSet findresource begin\r\n12 dict begin\r\nbegincmap\r\n\
         /CIDSystemInfo << /Registry (Adobe) /Ordering (UCS) /Supplement 0 >> def\r\n\
         /CMapName /Adobe-Identity-UCS def\r\n/CMapType 2 def\r\n\
         1 begincodespacerange\r\n<0000> <FFFF>\r\nendcodespacerange\r\n",
    );
    let all: Vec<_> = glyphs.iter().collect();
    for chunk in all.chunks(100) {
        let _ = write!(s, "{} beginbfchar\r\n", chunk.len());
        for (g, c) in chunk {
            let mut u = [0u16; 2];
            let _ = write!(s, "<{g:04X}> <");
            for x in c.encode_utf16(&mut u) {
                let _ = write!(s, "{x:04X}");
            }
            s += ">\r\n";
        }
        s += "endbfchar\r\n";
    }
    s + "endcmap\r\nCMapName currentdict /CMapResource defineresource pop\r\nend\r\nend\r\n"
}

fn info_dict(opts: &PdfOptions) -> String {
    let d = text_string(&opts.date.pdf());
    let mut e: Vec<(&str, String)> = [
        ("Title", &opts.title),
        ("Author", &opts.author),
        ("Subject", &opts.subject),
        ("Keywords", &opts.keywords),
    ]
    .into_iter()
    .filter(|(_, v)| !v.is_empty())
    .map(|(k, v)| (k, text_string(v)))
    .collect();
    e.push(("Creator", text_string(CREATOR)));
    e.push(("CreationDate", d.clone()));
    e.push(("ModDate", d));
    dict(&e)
}

fn catalog_entries(
    pages: u32,
    first: Option<u32>,
    opts: &PdfOptions,
) -> Vec<(&'static str, String)> {
    let mut e = vec![("Type", "/Catalog".to_string()), ("Pages", r(pages))];
    if let Some(p) = first {
        e.push((
            "OpenAction",
            format!("[ {} /XYZ null null {} ]", r(p), num(opts.zoom)),
        ));
    }
    let layout = match opts.page_layout {
        PageLayout::SinglePage => "/SinglePage",
        PageLayout::OneColumn => "/OneColumn",
        PageLayout::TwoColumnRight => "/TwoColumnRight",
        PageLayout::TwoPageRight => "/TwoPageRight",
    };
    let mode = match opts.page_mode {
        PageMode::UseNone => "/UseNone",
        PageMode::UseThumbs => "/UseThumbs",
        PageMode::UseOutlines => "/UseOutlines",
    };
    e.push(("PageLayout", layout.into()));
    e.push(("PageMode", mode.into()));
    e
}

fn pages_dict(kids: &[u32], count: usize, parent: Option<u32>) -> String {
    let k: Vec<String> = kids.iter().map(|&n| r(n)).collect();
    let mut e = vec![
        ("Type", "/Pages".to_string()),
        ("Kids", format!("[ {} ]", k.join(" "))),
        ("Count", count.to_string()),
    ];
    if let Some(p) = parent {
        e.push(("Parent", r(p)));
    }
    dict(&e)
}

/// A new PDF file (§2.2–2.5).
pub fn write_pdf(
    pages: &[PdfPage],
    setup: &PageSetup,
    fonts: &[Font],
    opts: &PdfOptions,
) -> Result<Vec<u8>, &'static str> {
    let mut fonts = fonts_of(fonts)?;
    let version = if opts.stored { "1.4" } else { "1.6" };
    let mut buf = format!("%PDF-{version}\r\n%").into_bytes();
    buf.extend([0xBD, 0xBE, 0xBC, 0xB5]);
    buf.extend(b"\r\n");
    let mut w = Writer {
        buf,
        offsets: BTreeMap::new(),
        next: 1,
    };
    let (kids, parent) = emit_pages(&mut w, pages, setup, &mut fonts);
    emit_fonts(&mut w, &fonts);
    w.obj(parent, &pages_dict(&kids, kids.len(), None));
    let cat = w.alloc();
    w.obj(
        cat,
        &dict(&catalog_entries(parent, kids.first().copied(), opts)),
    );
    let info = w.alloc();
    w.obj(info, &info_dict(opts));
    let id = format!("<{}>", hex(&md5(&w.buf)));
    let size = w.next;
    Ok(w.finish(
        true,
        &[
            ("Size", size.to_string()),
            ("Root", r(cat)),
            ("Info", r(info)),
            ("ID", format!("[ {id} {id} ]")),
        ],
    ))
}

/// §2.7: `pages` appended to `old` by an incremental update: `old` kept
/// up to its last `%%EOF` (and the line end after it), new pages and a
/// new font set, the old `/Pages` rewritten with a `/Parent`, a node for
/// the new pages, a new root `/Pages`, a new `/Catalog` (the old one's
/// entries, `/OpenAction` unchanged) and `/Info`; `/Prev` and `/ID`
/// (first value kept). Refused for what [`appendable`] refuses.
pub fn append_pdf(
    old: &[u8],
    pages: &[PdfPage],
    setup: &PageSetup,
    fonts: &[Font],
    opts: &PdfOptions,
) -> Result<Vec<u8>, &'static str> {
    let (rd, end) = appendable(old).ok_or(BAD)?;
    let mut fonts = fonts_of(fonts)?;
    let size = rd.get("Size").and_then(PdfObj::int).ok_or(BAD)?;
    let root_ref = rd.get("Root").and_then(PdfObj::reference).ok_or(BAD)?;
    let catalog = rd.object(root_ref).ok_or(BAD)?;
    let catalog = catalog.dict().ok_or(BAD)?;
    let old_pages = lookup(catalog, "Pages")
        .and_then(PdfObj::reference)
        .ok_or(BAD)?;
    let old_node = rd.object(old_pages).ok_or(BAD)?;
    let old_node = old_node.dict().ok_or(BAD)?;
    let old_count = lookup(old_node, "Count").and_then(PdfObj::int).ok_or(BAD)?;
    let id0 = match rd.get("ID") {
        Some(PdfObj::Array(a)) => match a.first() {
            Some(PdfObj::Str(s)) => s.clone(),
            _ => return Err(BAD),
        },
        _ => md5(old).to_vec(),
    };

    let mut buf = old[..end].to_vec();
    if !buf.ends_with(b"\n") {
        buf.extend(b"\r\n");
    }
    let mut w = Writer {
        buf,
        offsets: BTreeMap::new(),
        // Room above for the new objects, clear of the old ones even when
        // `/Size` is wrong.
        next: u32::try_from(size)
            .ok()
            .map(|n| {
                n.max(
                    rd.xref
                        .last_key_value()
                        .map_or(0, |x| x.0.saturating_add(1)),
                )
            })
            .filter(|n| *n < u32::MAX / 2)
            .ok_or(BAD)?,
    };
    let (kids, node) = emit_pages(&mut w, pages, setup, &mut fonts);
    emit_fonts(&mut w, &fonts);
    let root = w.alloc();
    let mut rewritten: Dict = old_node
        .iter()
        .filter(|(k, _)| k != "Parent")
        .cloned()
        .collect();
    rewritten.push(("Parent".into(), PdfObj::Ref(root, 0)));
    w.obj(old_pages, &write_dict(&rewritten));
    w.obj(node, &pages_dict(&kids, kids.len(), Some(root)));
    let total = usize::try_from(old_count).map_err(|_| BAD)? + kids.len();
    w.obj(root, &pages_dict(&[old_pages, node], total, None));
    let cat = w.alloc();
    let mut c: Dict = catalog.to_vec();
    for (k, v) in &mut c {
        if k == "Pages" {
            *v = PdfObj::Ref(root, 0);
        }
    }
    w.obj(cat, &write_dict(&c));
    let info = w.alloc();
    w.obj(info, &info_dict(opts));
    let id1 = md5(&w.buf);
    let size = w.next;
    Ok(w.finish(
        false,
        &[
            ("Size", size.to_string()),
            ("Root", r(cat)),
            ("Info", r(info)),
            ("ID", format!("[ <{}> <{}> ]", hex(&id0), hex(&id1))),
            ("Prev", rd.startxref.to_string()),
        ],
    ))
}

const BAD: &str = "unreadable PDF";

/// Whether [`append_pdf`] can add pages to `old` and lose none: a PDF it
/// reads, whole and not protected ([`PdfReader::pages`]), with nothing after
/// its end. Its reader, and where its end is.
pub fn appendable(old: &[u8]) -> Option<(PdfReader<'_>, usize)> {
    let rd = PdfReader::parse(old)?;
    rd.pages()?;
    let mut end = find_last(old, b"%%EOF")? + 5;
    let after = &old[end..];
    // (An update cut short has a `startxref`, or objects, after it.)
    if end < find_last(old, b"startxref")? || !after.iter().all(|b| b"\0\t\n\x0c\r ".contains(b)) {
        return None;
    }
    while end < old.len() && matches!(old[end], b'\r' | b'\n') {
        end += 1;
    }
    Some((rd, end))
}

fn find_last(h: &[u8], n: &[u8]) -> Option<usize> {
    h.windows(n.len()).rposition(|w| w == n)
}

// ------------------------------------------------------------ reader

pub type Dict = Vec<(String, PdfObj)>;

/// A PDF object as read. A stream keeps its encoded bytes.
#[derive(Debug, Clone, PartialEq)]
pub enum PdfObj {
    Null,
    Bool(bool),
    Num(f64),
    Name(String),
    Str(Vec<u8>),
    Array(Vec<PdfObj>),
    Dict(Dict),
    Ref(u32, u16),
    Stream(Dict, Vec<u8>),
}

pub fn lookup<'a>(d: &'a [(String, PdfObj)], key: &str) -> Option<&'a PdfObj> {
    d.iter().find(|(k, _)| k == key).map(|(_, v)| v)
}

impl PdfObj {
    pub fn int(&self) -> Option<i64> {
        match self {
            PdfObj::Num(v) if v.fract() == 0.0 => Some(*v as i64),
            _ => None,
        }
    }
    pub fn reference(&self) -> Option<u32> {
        match self {
            PdfObj::Ref(n, _) => Some(*n),
            _ => None,
        }
    }
    pub fn name(&self) -> Option<&str> {
        match self {
            PdfObj::Name(n) => Some(n),
            _ => None,
        }
    }
    /// A dictionary's, or a stream's dictionary's, entries.
    pub fn dict(&self) -> Option<&[(String, PdfObj)]> {
        match self {
            PdfObj::Dict(d) | PdfObj::Stream(d, _) => Some(d),
            _ => None,
        }
    }
    pub fn get(&self, key: &str) -> Option<&PdfObj> {
        lookup(self.dict()?, key)
    }
    /// A stream's data, inflated when it is `/FlateDecode`.
    pub fn decoded(&self) -> Option<Vec<u8>> {
        let PdfObj::Stream(d, raw) = self else {
            return None;
        };
        match lookup(d, "Filter").and_then(PdfObj::name) {
            Some("FlateDecode") => inflate(raw.get(2..)?),
            None => Some(raw.clone()),
            _ => None,
        }
    }
}

/// Inline form, for nested values.
fn write_obj(o: &PdfObj, s: &mut String) {
    match o {
        PdfObj::Null => *s += "null",
        PdfObj::Bool(b) => *s += if *b { "true" } else { "false" },
        PdfObj::Num(v) => *s += &num(*v),
        PdfObj::Name(n) => {
            let _ = write!(s, "/{n}");
        }
        PdfObj::Str(b) => {
            let _ = write!(s, "<{}>", hex(b));
        }
        PdfObj::Array(a) => {
            *s += "[";
            for x in a {
                *s += " ";
                write_obj(x, s);
            }
            *s += " ]";
        }
        PdfObj::Dict(d) | PdfObj::Stream(d, _) => {
            *s += "<<";
            for (k, v) in d {
                let _ = write!(s, " /{k} ");
                write_obj(v, s);
            }
            *s += " >>";
        }
        PdfObj::Ref(n, g) => {
            let _ = write!(s, "{n} {g} R");
        }
    }
}

fn write_dict(d: &[(String, PdfObj)]) -> String {
    let e: Vec<(&str, String)> = d
        .iter()
        .map(|(k, v)| {
            let mut s = String::new();
            write_obj(v, &mut s);
            (k.as_str(), s)
        })
        .collect();
    dict(&e)
}

struct Lex<'a> {
    d: &'a [u8],
    at: usize,
    /// The furthest it looked for `n g R`, before going back to `at`.
    far: usize,
    /// Arrays and dictionaries open around the value being read.
    depth: usize,
    /// The values it may still read.
    left: usize,
}

/// Values nested deeper than this do not read (a hostile file would
/// exhaust the stack).
const MAX_DEPTH: usize = 200;

/// The most values of one object (each takes some 50 times its bytes).
const MAX_VALUES: usize = 1 << 21;

fn delim(c: u8) -> bool {
    c.is_ascii_whitespace() || c == 0 || b"()<>[]{}/%".contains(&c)
}

impl<'a> Lex<'a> {
    fn new(d: &'a [u8], at: usize) -> Self {
        Lex {
            d,
            at,
            far: at,
            depth: 0,
            left: MAX_VALUES,
        }
    }

    fn ws(&mut self) {
        while let Some(&c) = self.d.get(self.at) {
            if c == b'%' {
                while self
                    .d
                    .get(self.at)
                    .is_some_and(|&c| c != b'\n' && c != b'\r')
                {
                    self.at += 1;
                }
            } else if c.is_ascii_whitespace() || c == 0 {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    /// A regular token (number, keyword).
    fn word(&mut self) -> &str {
        self.ws();
        let s = self.at;
        while self.d.get(self.at).is_some_and(|&c| !delim(c)) {
            self.at += 1;
        }
        // An offset of the file may start past its end.
        std::str::from_utf8(self.d.get(s..self.at).unwrap_or_default()).unwrap_or("")
    }

    fn uint(&mut self) -> Option<u64> {
        self.word().parse().ok()
    }

    fn value(&mut self) -> Option<PdfObj> {
        if self.depth > MAX_DEPTH {
            return None;
        }
        self.left = self.left.checked_sub(1)?;
        self.depth += 1;
        let v = self.value_in();
        self.depth -= 1;
        v
    }

    fn value_in(&mut self) -> Option<PdfObj> {
        self.ws();
        let c = *self.d.get(self.at)?;
        match c {
            b'<' if self.d.get(self.at + 1) == Some(&b'<') => {
                self.at += 2;
                let mut d = vec![];
                loop {
                    self.ws();
                    if self.d.get(self.at..self.at + 2)? == b">>" {
                        self.at += 2;
                        return Some(PdfObj::Dict(d));
                    }
                    let PdfObj::Name(k) = self.value()? else {
                        return None;
                    };
                    let v = self.value()?;
                    d.push((k, v));
                }
            }
            b'<' => {
                self.at += 1;
                let s = self.at;
                while *self.d.get(self.at)? != b'>' {
                    self.at += 1;
                }
                let h: Vec<u8> = self.d[s..self.at]
                    .iter()
                    .filter(|c| c.is_ascii_hexdigit())
                    .copied()
                    .collect();
                self.at += 1;
                let nib = |c: u8| (c as char).to_digit(16).unwrap_or(0) as u8;
                Some(PdfObj::Str(
                    h.chunks(2)
                        .map(|p| (nib(p[0]) << 4) | p.get(1).map_or(0, |&c| nib(c)))
                        .collect(),
                ))
            }
            b'[' => {
                self.at += 1;
                let mut a = vec![];
                loop {
                    self.ws();
                    if *self.d.get(self.at)? == b']' {
                        self.at += 1;
                        return Some(PdfObj::Array(a));
                    }
                    a.push(self.value()?);
                }
            }
            b'(' => {
                self.at += 1;
                let (mut depth, mut out) = (1, vec![]);
                loop {
                    let c = *self.d.get(self.at)?;
                    self.at += 1;
                    match c {
                        b'\\' => {
                            let e = *self.d.get(self.at)?;
                            self.at += 1;
                            out.push(match e {
                                b'n' => b'\n',
                                b'r' => b'\r',
                                b't' => b'\t',
                                b'b' => 8,
                                b'f' => 12,
                                b'0'..=b'7' => {
                                    let mut v = u32::from(e - b'0');
                                    for _ in 0..2 {
                                        match self.d.get(self.at) {
                                            Some(&d @ b'0'..=b'7') => {
                                                v = v * 8 + u32::from(d - b'0');
                                                self.at += 1;
                                            }
                                            _ => break,
                                        }
                                    }
                                    v as u8
                                }
                                b'\r' | b'\n' => continue,
                                x => x,
                            });
                        }
                        b'(' => {
                            depth += 1;
                            out.push(c);
                        }
                        b')' => {
                            depth -= 1;
                            if depth == 0 {
                                return Some(PdfObj::Str(out));
                            }
                            out.push(c);
                        }
                        _ => out.push(c),
                    }
                }
            }
            b'/' => {
                self.at += 1;
                let s = self.at;
                while self.d.get(self.at).is_some_and(|&c| !delim(c)) {
                    self.at += 1;
                }
                Some(PdfObj::Name(
                    String::from_utf8_lossy(&self.d[s..self.at]).into_owned(),
                ))
            }
            _ => {
                let w = self.word().to_string();
                match w.as_str() {
                    "true" => return Some(PdfObj::Bool(true)),
                    "false" => return Some(PdfObj::Bool(false)),
                    "null" => return Some(PdfObj::Null),
                    _ => {}
                }
                let v: f64 = w.parse().ok()?;
                // `n g R`?
                let back = self.at;
                if let (Ok(n), Some(g)) = (w.parse::<u32>(), self.uint())
                    && self.word() == "R"
                {
                    return Some(PdfObj::Ref(n, u16::try_from(g).ok()?));
                }
                self.far = self.far.max(self.at);
                self.at = back;
                Some(PdfObj::Num(v))
            }
        }
    }
}

/// A minimal reader: the xref sections (following `/Prev`), the newest
/// trailer, objects by number.
#[derive(Debug, Clone)]
pub struct PdfReader<'a> {
    pub data: &'a [u8],
    /// Object number → offset, newest section first.
    pub xref: BTreeMap<u32, usize>,
    pub trailer: Dict,
    /// The last `startxref`.
    pub startxref: usize,
}

impl<'a> PdfReader<'a> {
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        let sx = find_last(data, b"startxref")?;
        let mut lx = Lex::new(data, sx + 9);
        let startxref = usize::try_from(lx.uint()?).ok()?;
        let mut xref = BTreeMap::new();
        let mut trailer = None;
        let mut at = Some(startxref);
        let mut seen = BTreeSet::new();
        while let Some(off) = at {
            if !seen.insert(off) {
                return None;
            }
            let mut lx = Lex::new(data, off);
            if lx.word() != "xref" {
                return None;
            }
            loop {
                let w = lx.word().to_string();
                if w == "trailer" {
                    break;
                }
                let start: u32 = w.parse().ok()?;
                let count = lx.uint()?;
                for i in 0..count {
                    let o = lx.uint()?;
                    lx.uint()?;
                    let n = start.checked_add(u32::try_from(i).ok()?)?;
                    if lx.word() == "n" {
                        xref.entry(n).or_insert(usize::try_from(o).ok()?);
                    }
                }
            }
            let PdfObj::Dict(t) = lx.value()? else {
                return None;
            };
            at = lookup(&t, "Prev")
                .and_then(PdfObj::int)
                .and_then(|p| usize::try_from(p).ok());
            trailer.get_or_insert(t);
        }
        Some(Self {
            data,
            xref,
            trailer: trailer?,
            startxref,
        })
    }

    /// The page objects, in order; `None` for a protected PDF (`/Encrypt`:
    /// what is copied or added would be in clear among encrypted objects)
    /// and for a damaged one, whose page tree does not hold the pages it
    /// counts.
    pub fn pages(&self) -> Option<Vec<u32>> {
        if self.get("Encrypt").is_some() {
            return None;
        }
        let root = self.object(self.get("Root")?.reference()?)?;
        let tree = lookup(root.dict()?, "Pages")?.reference()?;
        let (mut out, mut seen, mut todo) = (vec![], BTreeSet::new(), vec![tree]);
        while let Some(n) = todo.pop() {
            if !seen.insert(n) {
                return None;
            }
            let node = self.object(n)?;
            let d = node.dict()?;
            match lookup(d, "Kids") {
                Some(k) if lookup(d, "Type").and_then(PdfObj::name) != Some("Page") => {
                    let PdfObj::Array(k) = self.resolve(k)? else {
                        return None;
                    };
                    for k in k.iter().rev() {
                        todo.push(k.reference()?);
                    }
                }
                _ => out.push(n),
            }
        }
        let count = self.object(tree)?;
        let count = self.resolve(lookup(count.dict()?, "Count")?)?.int()?;
        (usize::try_from(count) == Ok(out.len())).then_some(out)
    }

    /// A trailer entry.
    pub fn get(&self, key: &str) -> Option<&PdfObj> {
        lookup(&self.trailer, key)
    }

    /// Object `n`; a stream's `/Length` may be indirect.
    pub fn object(&self, n: u32) -> Option<PdfObj> {
        self.object_at(n, 0)
    }

    fn object_at(&self, n: u32, depth: u8) -> Option<PdfObj> {
        let mut lx = Lex::new(self.data, *self.xref.get(&n)?);
        if lx.uint()? != u64::from(n) {
            return None;
        }
        lx.uint()?;
        if lx.word() != "obj" {
            return None;
        }
        let v = lx.value()?;
        if lx.word() != "stream" {
            return Some(v);
        }
        let PdfObj::Dict(d) = v else { return None };
        if self.data.get(lx.at) == Some(&b'\r') {
            lx.at += 1;
        }
        if self.data.get(lx.at) == Some(&b'\n') {
            lx.at += 1;
        }
        let len = match lookup(&d, "Length")? {
            PdfObj::Ref(l, _) if depth == 0 => self.object_at(*l, 1)?.int()?,
            o => o.int()?,
        };
        let data = self.data.get(lx.at..)?.get(..usize::try_from(len).ok()?)?;
        Some(PdfObj::Stream(d, data.to_vec()))
    }

    /// `o`, or the object it refers to.
    pub fn resolve(&self, o: &PdfObj) -> Option<PdfObj> {
        match o {
            PdfObj::Ref(n, _) => self.object(*n),
            x => Some(x.clone()),
        }
    }
}

// ------------------------------------------------------------ TrueType

fn be16(d: &[u8], o: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(o)?, *d.get(o + 1)?]))
}

fn be32(d: &[u8], o: usize) -> Option<u32> {
    Some(u32::from_be_bytes(d.get(o..o + 4)?.try_into().ok()?))
}

/// A minimal TrueType reader: cmap formats 4 and 12, glyf / loca, hmtx, head,
/// hhea, maxp, OS/2 heights.
#[derive(Debug, Clone)]
pub struct TrueType<'a> {
    data: &'a [u8],
    tables: BTreeMap<[u8; 4], &'a [u8]>,
    pub units: u16,
    pub ascent: i16,
    pub descent: i16,
    pub line_gap: i16,
    /// OS/2 `usWinAscent` and `usWinDescent`, else those of `hhea`.
    win: [u16; 2],
    pub cap_height: i16,
    pub x_height: i16,
    /// xMin, yMin, xMax, yMax.
    pub bbox: [i16; 4],
    pub num_glyphs: u16,
    /// OS/2 `usWeightClass` (400 without OS/2).
    pub weight: u16,
    /// post `italicAngle`, degrees.
    pub italic_angle: f64,
    /// post `isFixedPitch`.
    pub fixed_pitch: bool,
    metrics: u16,
    long_loca: bool,
    /// The format 4 subtable, else a symbol font's (platform 3, encoding 0).
    cmap: Option<&'a [u8]>,
    /// The format 12 subtable: characters past U+FFFF.
    cmap12: Option<&'a [u8]>,
}

impl<'a> TrueType<'a> {
    pub fn parse(data: &'a [u8]) -> Option<Self> {
        let n = be16(data, 4)?;
        let mut tables = BTreeMap::new();
        for i in 0..usize::from(n) {
            let e = 12 + 16 * i;
            let tag: [u8; 4] = data.get(e..e + 4)?.try_into().ok()?;
            let off = be32(data, e + 8)? as usize;
            let len = be32(data, e + 12)? as usize;
            tables.insert(tag, data.get(off..off + len)?);
        }
        let head = *tables.get(b"head")?;
        let hhea = *tables.get(b"hhea")?;
        let i16at = |d: &[u8], o| be16(d, o).map(|v| v as i16);
        let ascent = i16at(hhea, 4)?;
        let subtable = |format: u16, of: fn(u16, u16) -> bool| {
            let t = *tables.get(b"cmap")?;
            (0..usize::from(be16(t, 2)?)).find_map(|i| {
                let (p, e) = (be16(t, 4 + 8 * i)?, be16(t, 6 + 8 * i)?);
                let sub = t.get(be32(t, 8 + 8 * i)? as usize..)?;
                (of(p, e) && be16(sub, 0)? == format).then_some(sub)
            })
        };
        let cmap = subtable(4, |p, e| p == 3 && e == 1 || p == 0)
            .or_else(|| subtable(4, |p, e| p == 3 && e == 0));
        let cmap12 = subtable(12, |p, e| p == 3 && e == 10 || p == 0);
        let weight = tables.get(b"OS/2").and_then(|t| be16(t, 4)).unwrap_or(400);
        let post = tables.get(b"post");
        let italic_angle = post
            .and_then(|t| be32(t, 4))
            .map_or(0.0, |v| f64::from(v as i32) / 65536.0);
        let fixed_pitch = post.and_then(|t| be32(t, 12)).is_some_and(|v| v != 0);
        let win = |o| tables.get(b"OS/2").and_then(|t| be16(t, o));
        let low = i16at(hhea, 6)?;
        let win = [
            win(74).unwrap_or(ascent.unsigned_abs()),
            win(76).unwrap_or(low.unsigned_abs()),
        ];
        let os2 = tables
            .get(b"OS/2")
            .filter(|t| be16(t, 0).is_some_and(|v| v >= 2));
        Some(Self {
            data,
            units: be16(head, 18)?.max(1),
            bbox: [
                i16at(head, 36)?,
                i16at(head, 38)?,
                i16at(head, 40)?,
                i16at(head, 42)?,
            ],
            long_loca: be16(head, 50)? == 1,
            ascent,
            descent: low,
            win,
            line_gap: i16at(hhea, 8)?,
            metrics: be16(hhea, 34)?,
            num_glyphs: be16(tables.get(b"maxp")?, 4)?,
            weight,
            italic_angle,
            fixed_pitch,
            cap_height: os2.and_then(|t| i16at(t, 88)).unwrap_or(ascent),
            x_height: os2.and_then(|t| i16at(t, 86)).unwrap_or(ascent / 2),
            cmap,
            cmap12,
            tables,
        })
    }

    /// The bytes it was read from.
    pub fn data(&self) -> &'a [u8] {
        self.data
    }

    /// The `VDMX` table's heights above and below the baseline at `size`, in
    /// whole pixels of a screen as fine across as down.
    fn whole_heights(&self, size: u16) -> Option<(f64, f64)> {
        let t = *self.tables.get(b"VDMX")?;
        let n = usize::from(be16(t, 4)?);
        let square = |i: &usize| {
            let [_, x, from, to] = t[6 + 4 * i..][..4] else {
                return false;
            };
            x == 0 || (from..=to).contains(&x)
        };
        t.get(..6 + 6 * n)?;
        let i = (0..n).find(square)?;
        let group = t.get(usize::from(be16(t, 6 + 4 * n + 2 * i)?)..)?;
        let rows = group.get(4..)?.as_chunks::<6>().0;
        let mut rows = rows.iter().take(usize::from(be16(group, 0)?));
        let row = rows.find(|r| be16(*r, 0) == Some(size))?;
        let at = |o| be16(row, o).map(|v| f64::from(v as i16));
        Some((at(2)?, -at(4)?))
    }

    /// `c`'s glyph (cmap formats 4 and 12), 0 (.notdef) when unmapped.
    pub fn glyph(&self, c: char) -> u16 {
        let c = u32::from(c);
        let short = |c: u32| u16::try_from(c).ok().and_then(|c| self.lookup(c));
        short(c)
            // A symbol font has its characters at U+F000.
            .or_else(|| short(0xF000 + c).filter(|_| c < 0x100))
            .or_else(|| self.lookup12(c))
            .unwrap_or(0)
    }

    fn lookup12(&self, c: u32) -> Option<u16> {
        let t = self.cmap12?;
        let groups = t.get(16..)?.as_chunks::<12>().0;
        let n = groups.len().min(be32(t, 12)? as usize);
        let g = &groups[groups[..n].partition_point(|g| be32(g, 4).is_some_and(|end| end < c))..n];
        let g = g.first()?;
        let first = be32(g, 0).filter(|first| *first <= c)?;
        u16::try_from(be32(g, 8)?.checked_add(c - first)?).ok()
    }

    fn lookup(&self, c: u16) -> Option<u16> {
        let t = self.cmap?;
        let seg = usize::from(be16(t, 6)? / 2);
        for i in 0..seg {
            if c > be16(t, 14 + 2 * i)? {
                continue;
            }
            let start = be16(t, 16 + 2 * seg + 2 * i)?;
            if c < start {
                return None;
            }
            let delta = be16(t, 16 + 4 * seg + 2 * i)?;
            let ro_at = 16 + 6 * seg + 2 * i;
            let ro = usize::from(be16(t, ro_at)?);
            if ro == 0 {
                return Some(c.wrapping_add(delta));
            }
            let g = be16(t, ro_at + ro + 2 * usize::from(c - start))?;
            return (g != 0).then(|| g.wrapping_add(delta));
        }
        None
    }

    /// Advance width in font units.
    pub fn advance(&self, g: u16) -> u16 {
        let i = g.min(self.metrics.saturating_sub(1));
        self.tables
            .get(b"hmtx")
            .and_then(|t| be16(t, 4 * usize::from(i)))
            .unwrap_or(0)
    }

    /// Glyph `g`'s box in font units: xMin, yMin, xMax, yMax (`None` for
    /// an empty glyph).
    pub fn glyph_box(&self, g: u16) -> Option<[i16; 4]> {
        let o = self.outline(g)?;
        let v = |i: usize| be16(o, 2 + 2 * i).map(|v| v as i16);
        Some([v(0)?, v(1)?, v(2)?, v(3)?])
    }

    /// `text`'s width at `size` points.
    pub fn width(&self, text: &str, size: f64) -> f64 {
        let u: f64 = text
            .chars()
            .map(|c| f64::from(self.advance(self.glyph(c))))
            .sum();
        u * size / f64::from(self.units)
    }

    /// Glyph `g`'s outline in `glyf` (empty for none).
    pub fn outline(&self, g: u16) -> Option<&'a [u8]> {
        let loca = self.tables.get(b"loca")?;
        let glyf = self.tables.get(b"glyf")?;
        let i = usize::from(g);
        let (a, b) = if self.long_loca {
            (be32(loca, 4 * i)? as usize, be32(loca, 4 * i + 4)? as usize)
        } else {
            (
                2 * usize::from(be16(loca, 2 * i)?),
                2 * usize::from(be16(loca, 2 * i + 2)?),
            )
        };
        glyf.get(a..b)
    }

    /// The glyphs a composite glyph uses.
    fn components(&self, g: u16) -> Vec<u16> {
        let mut out = vec![];
        let Some(o) = self.outline(g) else { return out };
        if o.len() < 10 || (o[0] & 0x80) == 0 {
            return out;
        }
        let mut at = 10;
        while let (Some(flags), Some(c)) = (be16(o, at), be16(o, at + 2)) {
            out.push(c);
            at += 4 + if flags & 1 != 0 { 4 } else { 2 };
            at += match flags {
                f if f & 0x80 != 0 => 8,
                f if f & 0x40 != 0 => 4,
                f if f & 0x08 != 0 => 2,
                _ => 0,
            };
            if flags & 0x20 == 0 {
                break;
            }
        }
        out
    }

    /// `used` with every composite's components, recursively.
    pub fn closure(&self, used: &BTreeSet<u16>) -> BTreeSet<u16> {
        let mut all = used.clone();
        let mut todo: Vec<u16> = used.iter().copied().collect();
        while let Some(g) = todo.pop() {
            for c in self.components(g) {
                if c < self.num_glyphs && all.insert(c) {
                    todo.push(c);
                }
            }
        }
        all
    }

    /// A subset: glyph numbers kept, outlines only for `keep`; tables
    /// head (long loca), hhea, maxp, hmtx, loca, glyf, and cvt / fpgm /
    /// prep when present.
    pub fn subset(&self, keep: &BTreeSet<u16>) -> Vec<u8> {
        let mut glyf = vec![];
        let mut loca = vec![];
        for g in 0..self.num_glyphs {
            loca.extend((glyf.len() as u32).to_be_bytes());
            if keep.contains(&g) {
                glyf.extend(self.outline(g).unwrap_or_default());
                glyf.resize(glyf.len().div_ceil(4) * 4, 0);
            }
        }
        loca.extend((glyf.len() as u32).to_be_bytes());
        let mut head = self
            .tables
            .get(b"head")
            .map(|t| t.to_vec())
            .unwrap_or_default();
        if head.len() >= 52 {
            head[8..12].fill(0);
            head[50..52].copy_from_slice(&[0, 1]);
        }
        let mut tables: BTreeMap<[u8; 4], Vec<u8>> = BTreeMap::new();
        for tag in [b"hhea", b"maxp", b"hmtx", b"cvt ", b"fpgm", b"prep"] {
            if let Some(t) = self.tables.get(tag) {
                tables.insert(*tag, t.to_vec());
            }
        }
        tables.insert(*b"head", head);
        tables.insert(*b"loca", loca);
        tables.insert(*b"glyf", glyf);
        let sum = |d: &[u8]| {
            d.chunks(4).fold(0u32, |s, c| {
                let mut w = [0u8; 4];
                w[..c.len()].copy_from_slice(c);
                s.wrapping_add(u32::from_be_bytes(w))
            })
        };
        let n = tables.len() as u16;
        let pow = 1u16 << (15 - n.leading_zeros());
        let mut out = vec![0, 1, 0, 0];
        for v in [n, pow * 16, pow.trailing_zeros() as u16, n * 16 - pow * 16] {
            out.extend(v.to_be_bytes());
        }
        let mut off = 12 + 16 * tables.len();
        let mut body = vec![];
        let mut head_at = 0;
        for (tag, t) in &tables {
            if tag == b"head" {
                head_at = off;
            }
            out.extend(tag);
            out.extend(sum(t).to_be_bytes());
            out.extend((off as u32).to_be_bytes());
            out.extend((t.len() as u32).to_be_bytes());
            body.extend(t);
            body.resize(body.len().div_ceil(4) * 4, 0);
            off = 12 + 16 * tables.len() + body.len();
        }
        out.extend(body);
        let adj = 0xB1B0_AFBAu32.wrapping_sub(sum(&out));
        if let Some(w) = out.get_mut(head_at + 8..head_at + 12) {
            w.copy_from_slice(&adj.to_be_bytes());
        }
        out
    }
}

// ------------------------------------------------------------ MD5

/// MD5 (RFC 1321), for `/ID`.
pub fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
    let k: Vec<u32> = (0..64)
        .map(|i| (f64::from(i + 1).sin().abs() * 4_294_967_296.0) as u32)
        .collect();
    let mut h: [u32; 4] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend(((data.len() as u64).wrapping_mul(8)).to_le_bytes());
    for block in msg.chunks(64) {
        let m: Vec<u32> = block
            .chunks(4)
            .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
            .collect();
        let [mut a, mut b, mut c, mut d] = h;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(k[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[(i / 16) * 4 + i % 4]));
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 16];
    for (i, w) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&w.to_le_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn md5_vectors() {
        assert_eq!(hex(&md5(b"")), "D41D8CD98F00B204E9800998ECF8427E");
        assert_eq!(hex(&md5(b"abc")), "900150983CD24FB0D6963F7D28E17F72");
        assert_eq!(
            hex(&md5(b"1234567890".repeat(8).as_slice())),
            "57EDF4A22BE3C955AC49DA2E2107B67A"
        );
    }

    #[test]
    fn numbers_and_strings() {
        assert_eq!(num(40.0 / 255.0), "0.156863");
        assert_eq!(num(842.0), "842");
        assert_eq!(num(-0.0), "0");
        assert_eq!(text_string("a(b)"), "(a\\(b\\))");
        assert_eq!(text_string("é"), "<FEFF00E9>");
        let d = PdfDate {
            year: 2026,
            month: 12,
            day: 1,
            hour: 9,
            minute: 49,
            second: 24,
            offset_minutes: 60,
        };
        assert_eq!(d.pdf(), "D:20261201094924+01'00'");
    }

    /// Radii longer than the box are all reduced alike, as CSS does.
    #[test]
    fn radii_longer_than_the_box() {
        assert_eq!(reduced_radii(40.0, 40.0, [100.0; 4]), [20.0; 4]);
        assert_eq!(reduced_radii(40.0, 20.0, [5.0; 4]), [5.0; 4]);
        let one = reduced_radii(40.0, 20.0, [30.0, 0.0, 10.0, 0.0]);
        assert_eq!(one, [20.0, 0.0, 10.0 * (20.0 / 30.0), 0.0]);
        let disc = |g| path(g, 40.0, 40.0, Some([0.0; 3]), None, Dash::Solid);
        assert_eq!(
            disc(Geometry::Rect { radius: 100.0 }),
            disc(Geometry::Round([20.0; 4]))
        );
    }

    /// Where FileMaker Pro 26.0.1 breaks lines: how many letters fit (an
    /// ideograph takes two), and a text with `¦` where it starts a new line.
    #[test]
    fn lines_break_where_filemakers_do() {
        for (fit, lines) in [
            (6, "Rose ¦Garden ¦555¦-123¦-4567 ¦or 555¦-123¦-4568"),
            (21, "rose_garden@example.¦com and tulip.¦bed@example.org"),
            (
                9,
                "http:¦//www.¦example.¦com/garde¦n/list.¦html?¦bed=3&row¦=12",
            ),
            (8, "Path: ¦/Users/r¦ose/Gard¦en/beds¦-2026.¦txt"),
            (19, "C:¦\\Garden\\Beds\\Tulips ¦2026.txt"),
            (12, "12/31/2026 ¦11:59:59 PM ¦and 2026-12¦-31"),
            (11, "$1,234.56 ¦and -¦$1,234.56 ¦and ¦($1,234.56)"),
            (8, "well-¦known, ¦half-¦open, ¦twenty-¦one"),
            (7, "and/or, ¦he/she, ¦3/4 ¦cup, ¦1/2 ¦inch"),
            (6, "U.S.¦A., e.¦g. ¦this, ¦i.e. ¦that, ¦a.m. ¦or p.¦m."),
            (5, "(a) ¦one ¦(b) ¦two ¦[c] ¦three ¦{d} ¦four"),
            (8, "Don't, ¦can't, ¦O'Neil's ¦\"quoted ¦words\" ¦here"),
            (5, "wait.¦.. ¦what?¦! ¦No!!! ¦Yes??¦?"),
            (7, "a=b¦+c*d/e-¦f"),
            (8, "x<y>z ¦<<Name>> ¦end"),
            (5, "50% ¦off, ¦100% ¦sure, ¦#1 ¦and ¦#23"),
            (6, "rose & ¦tulip, ¦R&D, ¦AT&T"),
            (6, "one;¦two;¦three: ¦four:¦five"),
            (6, "one,¦two,¦three, ¦four,¦five"),
            (6, "one.¦two.¦three. ¦four.¦five"),
            (6, "1.234.¦567,89 ¦and ¦1,234,¦567.89"),
            (17, "3.14159265358979"),
            (8, "555.123.¦4567 555 ¦123 4567"),
            (5, "+1 ¦(555) ¦123¦-4567 ¦ext. ¦89"),
            (9, "A-1, B¦-22, C¦-333, 1-¦A, 22-B, ¦333-C"),
            (7, "Mary-¦Jane ¦Smith-¦Jones"),
            (7, "rose–¦tulip—¦lily … ¦end"),
            (7, "«rose» ¦“tulip” ¦‘lily’"),
            (17, "self*evident ¦under_score_name"),
            (11, "key=value;¦key2=value2"),
            (5, "a|b|c ¦and ¦a\\b\\c"),
            (8, "~/garden ¦^caret ¦`tick`"),
            (6, "No. 5, ¦p. 12, ¦pp. 3¦-4"),
            (5, "1st, ¦2nd, ¦3rd, ¦4th"),
            (5, "H2O, ¦CO2, ¦B12, ¦4x4"),
            (6, "12:30¦-13:45¦, 9am¦-5pm"),
            (7, "#garden ¦@rose"),
            (5, "12 x ¦34 x ¦56"),
            (5, "100°C ¦50€ ¦£20"),
            (17, "01234567890123456¦78901234567890"),
            (19, "abcdefghijklmnopqrs¦tuvwxyzabcdefghi"),
            (5, "Row 1¦-2-3¦-4-5¦-6-7¦-8-9¦-10"),
            (7, "rose-¦tulip-¦lily-¦daisy-¦iris-¦poppy"),
            (10, "-5 -12 ¦-345 ¦(-6789) -¦-10"),
            // Across a space.
            (5, "c ¦ccx )¦bbb"),
            (5, "c ¦ccx ,¦bbb"),
            (5, "c ¦ccx !¦bbb"),
            (5, "c ccx ¦%bbb"),
            (5, "c ccx ¦-bbb"),
            (5, "c ccx ¦|bbb"),
            (5, "c ccx ¦\"bbb"),
            (6, "c ¦cc\" (b¦bb"),
            (6, "c ¦cc» “b¦bb"),
            (6, "c cc” ¦“bbb"),
            (6, "c cc¦“ (bbb"),
            (6, "c cc¦$ )bbb"),
            (6, "c cc¦— —bbb"),
        ] {
            let text = lines.replace('¦', "");
            let b = TextBlock {
                bounds: Bounds {
                    top: 0.0,
                    left: 0.0,
                    bottom: 10.0,
                    right: f64::from(fit) + 0.25,
                },
                runs: vec![Run::new(&text, 0, 10.0)],
                align: Align::Left,
                wrap: true,
            };
            let got = wrap_runs_split(&b, |_, c| if wide(c) { 2.0 } else { 1.0 }, true);
            let got = got
                .into_iter()
                .map(|l| l.into_iter().map(|x| x.1).collect());
            assert_eq!(got.collect::<Vec<String>>().join("¦"), lines);
        }
    }

    /// Text without spaces breaks between ideographs, closing punctuation
    /// staying on its line; a Latin word stays whole.
    #[test]
    fn ideographs_wrap_between_characters() {
        let lines = |text: &str| -> Vec<String> {
            let b = TextBlock {
                bounds: Bounds {
                    top: 0.0,
                    left: 0.0,
                    bottom: 10.0,
                    right: 40.0,
                },
                runs: vec![Run::new(text, 0, 10.0)],
                align: Align::Left,
                wrap: true,
            };
            let lines = wrap_runs(&b, |_, c| if wide(c) { 10.0 } else { 5.0 });
            let text = |l: Vec<(usize, char)>| l.into_iter().map(|x| x.1).collect();
            lines.into_iter().map(text).collect()
        };
        assert_eq!(lines("日本語文字列"), ["日本語文", "字列"]);
        assert_eq!(lines("日本語文。字"), ["日本語", "文。字"]);
        assert_eq!(lines("日本abcdef"), ["日本", "abcdef"]);
        assert_eq!(lines("日本ab.字"), ["日本ab.", "字"]);
        assert_eq!(lines("ab cdefgh"), ["ab ", "cdefgh"]);
    }

    /// A character past U+FFFF is found in the format 12 table.
    #[test]
    fn characters_of_the_other_planes() {
        let mut t = vec![0u8; 12];
        for v in [2u32, 0x1F600, 0x1F602, 7, 0x20000, 0x20001, 40] {
            t.extend(v.to_be_bytes());
        }
        let mut data = vec![0, 1, 0, 0, 0, 5];
        data.resize(12 + 16 * 5, 0);
        let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12, 0, 12];
        cmap.extend(&t[2..]);
        for (i, (tag, body)) in [
            (b"head", vec![0; 54]),
            (b"hhea", vec![0; 36]),
            (b"maxp", vec![0; 6]),
            (b"hmtx", vec![0; 4]),
            (b"cmap", cmap),
        ]
        .into_iter()
        .enumerate()
        {
            let (at, off) = (12 + 16 * i, data.len() as u32);
            data[at..at + 4].copy_from_slice(tag);
            data[at + 8..at + 12].copy_from_slice(&off.to_be_bytes());
            data[at + 12..at + 16].copy_from_slice(&(body.len() as u32).to_be_bytes());
            data.extend(body);
        }
        let tt = TrueType::parse(&data).unwrap();
        let glyphs = ['\u{1F5FF}', '\u{1F601}', '\u{1F603}', '\u{20001}', 'a'];
        assert_eq!(glyphs.map(|c| tt.glyph(c)), [0, 8, 0, 41, 0]);
    }

    /// Line to line in PDFs of FileMaker Pro 26.0.1 on Windows (LAY-04 §2.6.2,
    /// LAY-07 §2.8.1), with the computer's own fonts.
    #[cfg(windows)]
    #[test]
    fn windows_lines() {
        let fonts = std::path::Path::new(&std::env::var("SystemRoot").unwrap()).join("Fonts");
        for (font, seen) in [
            (
                "arial",
                &[
                    (9., 12.),
                    (10., 13.),
                    (11., 14.),
                    (12., 15.),
                    (14., 16.),
                    (16., 19.),
                    (18., 22.),
                    (24., 28.),
                ][..],
            ),
            ("times", &[(10., 12.), (12., 16.)]),
            ("verdana", &[(12., 14.)]),
        ] {
            let Ok(file) = std::fs::read(fonts.join(font).with_extension("ttf")) else {
                continue;
            };
            for (size, high) in seen {
                let line = line([(&file[..], *size)]).unwrap();
                assert_eq!(line.height(), *high, "{font} {size}");
            }
        }
        // Bytes that end too early, or that lie, are no table.
        let t = |vdmx: &'static [u8]| TrueType {
            tables: BTreeMap::from([(*b"VDMX", vdmx)]),
            ..TrueType::parse(&std::fs::read(fonts.join("arial.ttf")).unwrap().leak()[..]).unwrap()
        };
        for bad in [
            &[][..],
            &[0; 6],
            &[0, 0, 0, 9, 0, 9],
            &[0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 99],
        ] {
            assert_eq!(t(bad).whole_heights(12), None);
        }
    }

    /// Line to line in FileMaker Pro 26.0.1 on a Mac: ten fonts at ten sizes,
    /// with their `hhea` ascent, descent and gap per em (issue 87).
    #[test]
    fn a_macs_lines() {
        const SIZES: [f64; 10] = [9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 16.0, 18.0, 24.0, 36.0];
        type Font = (&'static str, [f64; 3], [f64; 10]);
        #[rustfmt::skip]
        const SEEN: [Font; 10] = [
            ("Helvetica Neue", [0.952, 0.213, 0.028], [11., 12., 12., 14., 15., 16., 18., 22., 29., 43.]),
            ("Helvetica", [0.770, 0.230, 0.0], [9., 10., 11., 12., 13., 14., 16., 18., 24., 36.]),
            ("Arial", [0.905, 0.212, 0.033], [10., 11., 12., 14., 15., 16., 18., 21., 28., 42.]),
            ("Times New Roman", [0.891, 0.216, 0.042], [10., 11., 12., 15., 16., 16., 18., 21., 27., 42.]),
            ("Verdana", [1.005, 0.210, 0.0], [11., 12., 13., 15., 16., 17., 19., 22., 29., 44.]),
            ("Georgia", [0.917, 0.219, 0.0], [10., 11., 12., 14., 15., 16., 19., 21., 27., 41.]),
            ("Courier New", [0.833, 0.300, 0.0], [10., 11., 12., 14., 15., 16., 18., 20., 27., 41.]),
            ("Tahoma", [1.000, 0.207, 0.0], [11., 12., 13., 14., 16., 17., 19., 22., 29., 43.]),
            ("Trebuchet MS", [0.939, 0.222, 0.0], [10., 11., 12., 14., 15., 16., 19., 21., 28., 42.]),
            ("Avenir Next", [1.000, 0.366, 0.0], [12., 14., 15., 16., 18., 19., 22., 25., 33., 49.]),
        ];
        for (font, em, want) in SEEN {
            let high = SIZES.map(|size| hhea_line([(em, size)].into_iter()).height());
            assert_eq!(high, want, "{font}");
        }
        // Two texts in a line, 24-point Verdana and Courier New (31 points)
        // and 16-point Arial with 12-point Avenir Next (19).
        let line = |a: usize, b: usize, sizes: [f64; 2]| {
            hhea_line([(SEEN[a].1, sizes[0]), (SEEN[b].1, sizes[1])].into_iter())
        };
        assert_eq!(line(4, 6, [24.0, 24.0]).height(), 31.0);
        assert_eq!(line(2, 9, [16.0, 12.0]).height(), 19.0);
    }

    /// The letters of a line may begin up to half a point above it. They are
    /// drawn on the page of their line, never on two pages.
    #[test]
    fn a_line_is_on_its_own_page() {
        let piece = |starts, cut| Group {
            bounds: Bounds {
                top: 40.0,
                left: 0.0,
                bottom: 100.0,
                right: 50.0,
            },
            shapes: Vec::new(),
            cut,
            starts,
        };
        // Page 1 is cut 50 points down, where a line begins; page 2 goes on.
        let (first, rest) = (piece(true, Some(90.0)), piece(false, None));
        for above in [-0.4, 0.0, 0.4] {
            assert!(!shown(50.0 + above, &first.lines()), "{above}");
            assert!(shown(above, &rest.lines()), "{above}");
            // The line before it, 12 points higher.
            assert!(shown(38.0 + above, &first.lines()), "{above}");
            assert!(!shown(above - 12.0, &rest.lines()), "{above}");
        }
    }

    /// A word of 200 000 letters in a wrapping text takes no longer for
    /// each letter than a short one.
    #[test]
    fn a_very_long_word_wraps_quickly() {
        let b = TextBlock {
            bounds: Bounds {
                top: 0.0,
                left: 0.0,
                bottom: 10.0,
                right: 40.0,
            },
            runs: vec![Run::new(
                &("ab ".to_string() + &"x".repeat(200_000)),
                0,
                10.0,
            )],
            align: Align::Left,
            wrap: true,
        };
        let at = std::time::Instant::now();
        let lines = wrap_runs(&b, |_, _| 5.0);
        assert_eq!([lines[0].len(), lines[1].len()], [3, 200_000]);
        assert!(at.elapsed().as_secs() < 5, "{:?}", at.elapsed());
    }
}
