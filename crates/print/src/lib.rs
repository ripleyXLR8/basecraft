//! Preview mode and printing: lays a layout's parts out on pages the way
//! FileMaker's Preview mode does, and draws the pages as `fmstore::pdf`
//! (PRN-02) shapes to write them as PDF.
//!
//! The pages come from the clean-room `fmstore::paginate` (PRN-01): the
//! header (title header on page 1) and footer (title footer on page 1)
//! on every page, the body once per record, sub-summaries around their
//! groups in sort order, grand summaries once, the part options.

pub mod chart;
pub mod chart_themes;
pub mod fonts;
pub use engine::format;
pub mod look;
pub mod objects;
pub mod picture;
pub mod raster;
mod slide;
pub mod svg;

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;

use engine::{Database, SortedBy};
use fmp12::layouts::{HIDE_WHEN_PRINTING, Layout, LayoutObject, SLIDE_UP, part};
use fmp12::schema::{DataType, FieldKind};
use fmp12::theme::{self, ObjectStyle};

use fmstore::layouts::Bounds as PdfBounds;
use fmstore::pdf::{self as fp, Align, Dash, Geometry, IconPath, PdfPage, Run, Seg, Shape, Stroke};
use look::{Look, resolve};

/// Paper size and margins, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paper {
    pub width: f64,
    pub height: f64,
    /// Top, right, bottom, left.
    pub margins: [f64; 4],
}

impl Paper {
    /// US Letter, portrait, half-inch margins.
    pub fn letter() -> Paper {
        Paper {
            width: 612.0,
            height: 792.0,
            margins: [36.0; 4],
        }
    }
    /// A4, portrait, half-inch margins; 595 × 842 as FileMaker's PDF
    /// `MediaBox` (PRN-01 §2.3).
    pub fn a4() -> Paper {
        Paper {
            width: 595.0,
            height: 842.0,
            margins: [36.0; 4],
        }
    }
    /// Where the printable width ends: nothing is printed past it (PRN-01
    /// v1.13 §2.8.2).
    fn right(&self) -> f64 {
        self.width - self.margins[1]
    }

    pub fn landscape(self) -> Paper {
        Paper {
            width: self.height,
            height: self.width,
            ..self
        }
    }
    pub fn with_margins(self, m: f64) -> Paper {
        Paper {
            margins: [m; 4],
            ..self
        }
    }
}

/// The paper sizes of File › Print Setup… (French, English, width and
/// height in points, portrait). A4 first: the default (PRN-01 §2.3,
/// VIS-34). ponytail: the system dialog lists what the printer offers;
/// BaseCraft names no printer, so this list is fixed.
pub const PAPER_SIZES: [(&str, &str, f64, f64); 9] = [
    ("A4", "A4", 595.0, 842.0),
    ("Lettre", "Letter", 612.0, 792.0),
    ("Légal", "Legal", 612.0, 1008.0),
    ("A3", "A3", 842.0, 1191.0),
    ("A5", "A5", 420.0, 595.0),
    ("A6", "A6", 298.0, 420.0),
    ("B5 (JIS)", "B5 (JIS)", 516.0, 729.0),
    ("Exécutive", "Executive", 522.0, 756.0),
    ("Tabloïd", "Tabloid", 792.0, 1224.0),
];

/// The regions whose usual paper is Letter (Unicode's CLDR); A4 elsewhere.
const LETTER_REGIONS: [&str; 14] = [
    "BZ", "CA", "CL", "CO", "CR", "GT", "MX", "NI", "PA", "PH", "PR", "SV", "US", "VE",
];

thread_local! {
    /// The setup of a file that stores none ([`set_region`]).
    static USUAL: std::cell::Cell<PageSetup> = std::cell::Cell::default();
}

/// The computer's region (`US`), set by the host for its thread: a file
/// that stores no page setup is laid out on its usual paper, on a Mac with
/// that paper's [`system_margins`]. A4 until set, or when it is not known.
pub fn set_region(region: Option<&str>) {
    let letter = region.is_some_and(|r| LETTER_REGIONS.contains(&r));
    let size = usize::from(letter);
    USUAL.set(PageSetup {
        size,
        margins: cfg!(target_os = "macos").then(|| system_margins(size)),
        ..PageSetup::default()
    });
}

/// The margins macOS gives one of the [`PAPER_SIZES`], or a custom paper,
/// when no printer is chosen: top, right, bottom and left, in points.
/// FileMaker on a Mac prints a file without a Mac's page setup with them.
fn system_margins(size: usize) -> [f64; 4] {
    let bottom = match PAPER_SIZES.get(size).map(|p| p.1) {
        Some("A4") => 41.0,
        Some("Letter" | "Legal") => 40.0,
        _ => 18.0,
    };
    [18.0, 18.0, bottom, 18.0]
}

/// File › Print Setup… (PRN-01 v1.9 §2.8): *Papier › Taille* and
/// *Orientation*; Preview, Print and Save Records as PDF lay their pages
/// out on it. The default is A4 portrait, a file's [`PageSetup::usual`].
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct PageSetup {
    /// Index into [`PAPER_SIZES`].
    pub size: usize,
    /// Another paper, stored by a step or the file: its width and height
    /// in points, upright, in place of `size`.
    pub custom: Option<(u16, u16)>,
    /// *Paysage*.
    pub landscape: bool,
    /// Top, right, bottom and left of the upright paper, in points: on a
    /// Mac, those the file stores or the paper's [`system_margins`].
    /// `None`, elsewhere: 12 points, as FileMaker prints on Windows.
    pub margins: Option<[f64; 4]>,
}

impl PageSetup {
    /// The setup of a file that stores none: the usual paper of the
    /// computer's region, upright.
    pub fn usual() -> Self {
        USUAL.get()
    }

    /// The setup a file or a step stores: the [`PAPER_SIZES`] within 2
    /// points of its paper, or a custom one. On a Mac, FileMaker prints
    /// with its margins when a Mac stored it (`of_mac`,
    /// [`fmstore::scripts::PageComm::of_mac`]; 🔸 a step's, not seen).
    pub fn stored(c: &fmstore::scripts::PageComm, of_mac: bool) -> Self {
        let (w, h) = c.size();
        let (w, h) = (f64::from(w), f64::from(h));
        let size = PAPER_SIZES
            .iter()
            .position(|p| (p.2 - w).abs() <= 2.0 && (p.3 - h).abs() <= 2.0);
        Self {
            size: size.unwrap_or(0),
            custom: size.is_none().then(|| (w.round() as u16, h.round() as u16)),
            landscape: c.landscape,
            margins: Self::usual().margins.map(|_| {
                if of_mac {
                    c.margins().map(f64::from)
                } else {
                    system_margins(size.unwrap_or(usize::MAX))
                }
            }),
        }
    }

    /// This setup on another of the [`PAPER_SIZES`].
    pub fn on(self, size: usize) -> Self {
        Self {
            size,
            custom: None,
            margins: Self::usual().margins.map(|_| system_margins(size)),
            ..self
        }
    }

    /// [`Self::margins`] on the page as it is printed. FileMaker starts a
    /// wide page at the upright one's left margin from the top and its top
    /// margin from the left, and ends it at the printable size past the
    /// two margins as they are upright (one file seen, all four different).
    pub fn page_margins(self) -> Option<[f64; 4]> {
        let [t, r, b, l] = self.margins?;
        Some(if self.landscape {
            [l, t + b - l, l + r - t, t]
        } else {
            [t, r, b, l]
        })
    }

    /// The paper's width and height in points, upright.
    pub fn upright(self) -> (f64, f64) {
        let (_, _, w, h) = PAPER_SIZES[self.size.min(PAPER_SIZES.len() - 1)];
        self.custom.map_or((w, h), |c| (c.0.into(), c.1.into()))
    }

    /// The paper's name in the dialog.
    pub fn name(self, french: bool) -> String {
        let p = PAPER_SIZES[self.size.min(PAPER_SIZES.len() - 1)];
        match self.custom {
            Some((w, h)) => format!("{w} × {h} pt"),
            None if french => p.0.into(),
            None => p.1.into(),
        }
    }

    /// The page, with `margins` (top, right, bottom, left) for its
    /// printable area.
    pub fn paper(self, margins: [f64; 4]) -> Paper {
        let (width, height) = self.upright();
        let p = Paper {
            width,
            height,
            margins,
        };
        if self.landscape { p.landscape() } else { p }
    }
}

/// One part placed on a page.
#[derive(Debug, Clone, PartialEq)]
pub struct Band {
    /// Index into the layout's parts.
    pub part: usize,
    /// Top of the part, from the top margin.
    pub y: f64,
    /// PRN-01 v1.4 §2.7: the piece printed, from `from` points below the
    /// part's top, `height` tall (the whole part unless it was cut).
    pub from: f64,
    pub height: f64,
    /// The height of its clip (`fmstore::paginate::PlacedPart::clip`):
    /// past `height` when the cut was raised to a line's top (v1.7).
    pub clip: f64,
    /// Its column, from 0 ([`cell_width`]).
    pub column: usize,
    /// Record whose fields the part shows (index into the table).
    pub record: Option<usize>,
    /// Records summary fields summarize, as a range of the found set.
    pub group: Range<usize>,
}

impl Band {
    /// Whether an object whose top is `top` (layout coordinates) prints
    /// in this band of part `p`: inside the part, and in the piece
    /// printed (`fmstore::paginate::PlacedPart::holds`).
    pub fn holds(&self, p: &fmp12::layouts::Part, top: f64) -> bool {
        let whole = self.from == 0.0 && self.height >= p.height;
        let piece = (self.from..self.from + self.height).contains(&(top - p.top));
        top >= p.top && top < p.top + p.height && (whole || piece)
    }

    /// Whether an object from `top` to `bottom` (layout coordinates) in
    /// part `p` reaches into this band: PRN-01 v1.6 §2.7, an object
    /// crossing the cut is drawn in each piece, clipped ([`Band::cut`]).
    pub fn meets(&self, p: &fmp12::layouts::Part, top: f64, bottom: f64) -> bool {
        let inside = top >= p.top && top < p.top + p.height;
        self.holds(p, top)
            || (inside && top - p.top < self.from + self.height && bottom - p.top > self.from)
    }

    /// PRN-01 v1.6 §2.7 (PR13): whether this band is a piece of a part
    /// cut across pages, drawn moved up by `from` and clipped to the piece.
    pub fn cut(&self, p: &fmp12::layouts::Part) -> bool {
        self.from > 0.0 || self.height < p.height
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    /// The number printed on it (PRN-01 v1.3: « N° de page initial après
    /// chaque occurrence » restarts it).
    pub number: usize,
    pub bands: Vec<Band>,
}

/// LAY-11 §2.2, §2.4: how wide a column is when `layout` prints in columns,
/// which start at the left margin; `None`: it does not. The
/// width stored (a label's, the gap after it included), else, as FileMaker
/// computes it when columns are turned on, an equal share of the page's.
fn cell_width(layout: &Layout, paper: &Paper) -> Option<f64> {
    let on = layout.options & fmstore::labels::F1_COLUMNS != 0;
    // (A damaged file's may be anything; a layout is 32 000 points at most.)
    let stored = Some(layout.column_width).filter(|w| *w > 0.0 && *w <= 32_000.0);
    let width = paper.right() - paper.margins[3];
    on.then(|| stored.unwrap_or(width / layout.columns.max(1) as f64))
}

fn layout_to(l: &Layout) -> u32 {
    (l.table_occurrence & 0xFFF) as u32
}

/// Lays `found` (in sort order `sort`) out on pages of `paper`, through
/// the clean-room `fmstore::paginate` (PRN-01) on the printable area, and
/// maps the placed parts back onto the layout's parts and records: a
/// leading sub-summary shows its group's first record, a trailing one its
/// last, and the grand summaries do so for the found set (observed in Preview
/// of FileMaker Pro 26.0.1).
pub fn paginate(
    db: &Database,
    layout: &Layout,
    found: &[usize],
    sort: &[SortedBy],
    paper: &Paper,
) -> Vec<Page> {
    paginate_as(db, layout, found, sort, paper, &PrintOptions::default())
}

/// [`paginate`], with [`PrintOptions::blank`] and [`PrintOptions::only`].
fn paginate_as(
    db: &Database,
    layout: &Layout,
    found: &[usize],
    sort: &[SortedBy],
    paper: &Paper,
    &PrintOptions { blank, only, .. }: &PrintOptions,
) -> Vec<Page> {
    use fmstore::paginate::{PageSetup, PartKind, Placed, ReportPart};
    let table = db.table_of(layout_to(layout)).map_or(0, |t| t.id);
    // Parts as fmstore sees them, by the layout's part index.
    let parts: Vec<ReportPart> = layout
        .parts
        .iter()
        .map(|p| {
            // Not a sort key: a name none has.
            let named = |(to, f)| {
                let key = sort.iter().find(|k| k.is(to, f));
                key.map_or_else(|| format!("{to}::{f}"), SortedBy::name)
            };
            let by = || p.break_field.map(named);
            let kind = match p.kind {
                part::TITLE_HEADER => PartKind::TitleHeader,
                part::HEADER => PartKind::Header,
                part::LEADING_GRAND_SUMMARY => PartKind::LeadingGrandSummary,
                part::BODY => PartKind::Body,
                part::FOOTER => PartKind::Footer,
                part::TITLE_FOOTER => PartKind::TitleFooter,
                part::TRAILING_GRAND_SUMMARY => PartKind::GrandSummary,
                part::LEADING_SUB_SUMMARY => {
                    by().map_or(PartKind::Other(p.kind), PartKind::LeadingSubSummary)
                }
                part::TRAILING_SUB_SUMMARY => {
                    by().map_or(PartKind::Other(p.kind), PartKind::TrailingSubSummary)
                }
                k => PartKind::Other(k),
            };
            ReportPart {
                kind,
                height: p.height,
                options: p.options,
                every: p.every,
            }
        })
        .collect();
    // The records placed, all in one group when it is one alone: `found` is
    // what the summaries cover (PRT-D2 R9).
    let placed = only.as_ref().map_or(found, std::slice::from_ref);
    let sorted_by = if only.is_none() { sort } else { &[] };
    let keys: Vec<String> = sorted_by.iter().map(SortedBy::name).collect();
    // The printable area as the page: y from the top margin.
    let setup = PageSetup {
        width: paper.width - paper.margins[1] - paper.margins[3],
        height: paper.height - paper.margins[0] - paper.margins[2],
        margin: 0.0,
        columns: cell_width(layout, paper).map_or(1, |_| layout.columns as usize),
        down: layout.options & fmstore::labels::F1_VERTICAL != 0,
        printable: None,
    };
    let all = 0..found.len();
    let index = |k: &PartKind| parts.iter().position(|p| &p.kind == k);
    // A sub-summary's groups, by the record that places it: its group's
    // first (leading) or last (trailing) record.
    let groups: Vec<(usize, std::collections::HashMap<u64, Range<usize>>)> = parts
        .iter()
        .enumerate()
        .filter_map(|(i, p)| {
            let (PartKind::LeadingSubSummary(f) | PartKind::TrailingSubSummary(f)) = &p.kind else {
                return None;
            };
            let leading = matches!(p.kind, PartKind::LeadingSubSummary(_));
            let level = keys.iter().position(|s| s == f)?;
            let by = engine::groups(db, table, found, &sort[..=level])
                .into_iter()
                .map(|g| ((found[if leading { g.start } else { g.end - 1 }]) as u64, g))
                .collect();
            Some((i, by))
        })
        .collect();
    let (first, last) = (placed.first().copied(), placed.last().copied());
    let rec = |r: Option<&u64>| r.map(|r| *r as usize);
    // The layout part, record and summary group of a placed part; `recs`
    // the records of its page's bodies.
    let locate = |placed: &Placed, recs: &[u64]| {
        Some(match placed {
            Placed::Body(r) => (index(&PartKind::Body)?, Some(*r as usize), all.clone()),
            Placed::SubSummary {
                field,
                record,
                leading,
            } => {
                let k = if *leading {
                    PartKind::LeadingSubSummary(field.clone())
                } else {
                    PartKind::TrailingSubSummary(field.clone())
                };
                let i = index(&k)?;
                let g = groups.iter().find(|(p, _)| *p == i)?.1.get(record)?.clone();
                (i, Some(*record as usize), g)
            }
            Placed::LeadingGrandSummary => {
                (index(&PartKind::LeadingGrandSummary)?, first, all.clone())
            }
            Placed::GrandSummary => (index(&PartKind::GrandSummary)?, last, all.clone()),
            // Headers and footers show the page's first and last record.
            Placed::Header => (index(&PartKind::Header)?, rec(recs.first()), all.clone()),
            Placed::TitleHeader => (
                index(&PartKind::TitleHeader)?,
                rec(recs.first()),
                all.clone(),
            ),
            Placed::Footer => (index(&PartKind::Footer)?, rec(recs.last()), all.clone()),
            Placed::TitleFooter => (
                index(&PartKind::TitleFooter)?,
                rec(recs.last()),
                all.clone(),
            ),
        })
    };
    let sums = engine::Summaries::default();
    let theme = fmp12::theme::of_layout(&db.themes, layout);
    let print = PrintOptions {
        blank,
        ..PrintOptions::default()
    };
    let ctx = Ctx {
        db,
        layout,
        theme: theme.as_deref(),
        found,
        sort,
        sums: &sums,
        row: None,
        print: &print,
        slid: None,
    };
    let looks = std::cell::LazyCell::new(|| ctx.looks());
    let out = std::cell::RefCell::new(Out::default());
    // PRN-01 v1.7 (PR14): the text lines of a part being cut, as drawn
    // (`text_lines`); looked up only when a cut is made.
    let lines = |placed: &Placed| {
        locate(placed, &[]).map_or_else(Vec::new, |(part, record, group)| {
            let shown = (part, record, group);
            text_lines(&mut out.borrow_mut(), &ctx, &looks, paper, shown)
        })
    };
    // The objects of each part that slide up make it shorter.
    let sliding: Vec<Vec<usize>> = (0..parts.len())
        .map(|i| slide::objects(&ctx, i, SLIDE_UP))
        .collect();
    let heights = |placed: &Placed| {
        let (part, record, group) = locate(placed, &[])?;
        let here = sliding.get(part).filter(|s| !s.is_empty())?;
        let shown = (part, record, &found[group]);
        let shorter = slide::shorter(&mut out.borrow_mut(), &ctx, &looks, here, shown);
        Some(parts[part].height - shorter)
    };
    let measures: engine::Measures = (&lines, &heights);
    let pages = engine::paginate(db, table, placed, sorted_by, &parts, &setup, measures);
    pages
        .into_iter()
        .map(|page| {
            let recs = page.records();
            let mut bands: Vec<Band> = page
                .parts
                .iter()
                .filter_map(|pp| {
                    let (part, record, group) = locate(&pp.placed, &recs)?;
                    Some(Band {
                        part,
                        y: pp.y,
                        from: pp.from,
                        height: pp.height,
                        clip: pp.clip,
                        column: pp.column,
                        record,
                        group,
                    })
                })
                .collect();
            // Without a body, header and footer show the page's first
            // and last record of any part.
            if recs.is_empty() {
                let any: Vec<Option<usize>> = bands
                    .iter()
                    .filter(|b| {
                        !matches!(
                            layout.parts[b.part].kind,
                            part::HEADER | part::TITLE_HEADER | part::FOOTER | part::TITLE_FOOTER
                        )
                    })
                    .map(|b| b.record)
                    .collect();
                for b in &mut bands {
                    match layout.parts[b.part].kind {
                        part::HEADER | part::TITLE_HEADER => {
                            b.record = any.iter().flatten().next().copied()
                        }
                        part::FOOTER | part::TITLE_FOOTER => {
                            b.record = any.iter().flatten().last().copied()
                        }
                        _ => {}
                    }
                }
            }
            Page {
                number: page.printed,
                bands,
            }
        })
        .collect()
}

/// Whether the account may not see field object `field`'s value for
/// `record` of occurrence `from` (its first related record's, for a field
/// of another occurrence).
fn no_access(db: &Database, from: u32, field: (u64, u64, u64), record: Option<usize>) -> bool {
    let (to, f) = ((field.0 & 0xFFF) as u32, field.1 as u32);
    let Some(t) = db.table_of(to) else {
        return false;
    };
    if t.field(f).is_some_and(|x| x.kind == FieldKind::Summary) {
        return !db.can_see_summary(t.id, f);
    }
    if db.field_access(t.id, f) == fmp12::security::NO_ACCESS {
        return true;
    }
    let shown = match record {
        Some(r) if to != from => db.related(from, r, to).first().copied(),
        r => r,
    };
    shown.is_some_and(|r| !db.can_see(t.id, r, f))
}

/// What a band draws its objects with.
struct Ctx<'a> {
    db: &'a Database,
    layout: &'a Layout,
    theme: Option<&'a fmp12::theme::Theme>,
    found: &'a [usize],
    /// Sort fields of the found set, in order.
    sort: &'a [SortedBy],
    sums: &'a engine::Summaries,
    /// In a portal row: its occurrence and record.
    row: Option<(u32, usize)>,
    print: &'a PrintOptions<'a>,
    /// What slid up in the part being drawn, whose `layout` is then its.
    slid: Option<&'a slide::Slid>,
}

impl Ctx<'_> {
    /// The occurrence its objects are drawn from: the layout's or the
    /// portal row's.
    fn to(&self) -> u32 {
        self.row.map_or(layout_to(self.layout), |r| r.0)
    }

    /// Where its objects' calculations are evaluated, on `record`.
    fn at(&self, record: Option<usize>) -> objects::Context<'_> {
        let to = self.to();
        let table = self.db.table_of(to).map_or(0, |t| t.id);
        objects::Context {
            table,
            to,
            record,
            found: self.row.is_none().then_some(engine::FoundSet {
                table,
                records: self.found,
                sort: self.sort,
            }),
        }
    }

    /// The objects' looks.
    fn looks(&self) -> Vec<Look> {
        let look = |o: &LayoutObject| self.look(o, &o.style_raw);
        self.layout.objects.iter().map(look).collect()
    }

    /// Object `o`'s look in `style` (PRN-02 v1.2 §2.1a: a field object's
    /// plain box or straight underline).
    fn look(&self, o: &LayoutObject, style: &[u8]) -> Look {
        let mut lk = resolve(self.theme, &ObjectStyle::parse(style));
        if o.field.is_some() && o.kind != 9 {
            match self.print.appearance {
                Appearance::Boxes => {
                    lk.background = Some([1.0; 4]);
                    lk.borders = [BLANK_LINE; 4];
                }
                Appearance::Underlines => {
                    lk.background = None;
                    lk.borders = [(0.0, [0.0; 4]); 4];
                    lk.borders[2] = BLANK_LINE;
                }
                Appearance::AsFormatted | Appearance::Placeholder => {
                    if self.unboxes() {
                        // A condition's fill is not the field's own.
                        let own = || resolve(self.theme, &ObjectStyle::parse(&o.style_raw));
                        lk.background = lk
                            .background
                            .filter(|c| style != o.style_raw && own().background != Some(*c));
                        lk.unboxed = true;
                    }
                    return lk;
                }
            }
            lk.radii = [0.0; 4];
            lk.inner_borders = [(0.0, [0.0; 4]); 4];
            lk.fx.lines = [5; 4];
            lk.fx.gradient = None;
            lk.fx.shadows = [None; 2];
        }
        lk
    }

    /// Whether fields print without their own fill and border: "Delineate
    /// fields on current row only" shows them on the screen alone (measured
    /// in FileMaker Pro 26.0.1). A table has cells of its own.
    fn unboxes(&self) -> bool {
        let on = self.layout.usual_options() & fmp12::layouts::setup::DELINEATE != 0;
        on && !self.print.blank && self.print.table.is_none()
    }

    /// Whether `o` shows a container field, with something in it or not.
    fn holds_files(&self, o: &LayoutObject) -> bool {
        self.shows_a(DataType::Container, o)
    }

    /// Whether `o` shows a field of `data_type`.
    fn shows_a(&self, data_type: DataType, o: &LayoutObject) -> bool {
        o.field.is_some_and(|(to, f, _)| {
            let table = self.db.table_of((to & 0xFFF) as u32);
            let field = table.and_then(|t| t.field(f as u32));
            field.is_some_and(|f| f.data_type == data_type)
        })
    }

    /// How the value of field object `o` breaks into lines: a number doesn't.
    /// (🔸 What a pop-up menu's list shows for a number does.)
    fn wrap(&self, o: &LayoutObject) -> Wrap {
        let listed = o.display == 2 && o.value_list.is_some();
        match self.shows_a(DataType::Number, o) && !listed {
            true => Wrap::Number,
            false => Wrap::Field,
        }
    }

    /// LAY-02 §2.3: the repetitions object `o` shows, from 8.2.3's, as many
    /// as 8.3 says and its field has: each as an object showing that one
    /// alone. Empty: `o` shows one.
    fn repetitions(&self, o: &LayoutObject) -> Vec<LayoutObject> {
        let Some((to, f, first)) = o.field.filter(|_| o.repetitions > 1) else {
            return Vec::new();
        };
        let field = self.db.table_of((to & 0xFFF) as u32);
        let field = field.and_then(|t| t.field(f as u32));
        let reps = field.map_or(1, |f| u64::from(engine::repetitions(f)));
        let first = first.clamp(1, reps);
        let last = first.saturating_add(o.repetitions - 1).min(reps);
        if last == first {
            return Vec::new();
        }
        let one = |rep| LayoutObject {
            field: Some((to, f, rep)),
            repetitions: 1,
            ..o.clone()
        };
        (first..=last).map(one).collect()
    }

    fn find(&self, id: u64) -> Option<&LayoutObject> {
        self.layout.objects.iter().find(|o| o.id == id)
    }

    /// Front panel of a tab control: field 6, else its first panel.
    fn front(&self, tc: &LayoutObject) -> Option<u64> {
        tc.active_child.or_else(|| {
            self.layout
                .objects
                .iter()
                .filter(|x| x.parent == Some(tc.id) && matches!(x.kind, 12 | 17))
                .map(|x| x.id)
                .min()
        })
    }

    /// Hidden behind another tab or slide, a panel or popover itself (popovers
    /// do not print), drawn by its portal, or in a group, tab or slide control
    /// that hides when printing.
    fn skipped(&self, o: &LayoutObject) -> bool {
        if matches!(o.kind, 12 | 15 | 17) {
            return true;
        }
        let mut p = o.parent;
        while let Some(id) = p {
            let Some(a) = self.find(id) else { break };
            if matches!(a.kind, 9 | 15) || a.options & HIDE_WHEN_PRINTING != 0 {
                return true;
            }
            if matches!(a.kind, 12 | 17) {
                let tc = a.parent.and_then(|t| self.find(t));
                if tc.is_some_and(|tc| self.front(tc) != Some(a.id)) {
                    return true;
                }
            }
            p = a.parent;
        }
        false
    }

    fn text(&self, v: &calc::Value) -> String {
        engine::stored_text(v, &self.db.locale)
    }

    /// Text a merge field shows for `record`, summary fields over `group`
    /// ([`merged_text`]).
    fn field_text(
        &self,
        field: (u64, u64, u64),
        format: Option<&fmp12::formats::Format>,
        record: Option<usize>,
        group: &[usize],
        kind: u64,
    ) -> String {
        match self.shown(field, record, group, kind) {
            Ok(v) => v.map_or_else(String::new, |v| merged_text(self.db, format, &v)),
            Err(no) => no.into(),
        }
    }

    /// The value a field object shows for `record` (a portal row's as
    /// [`Database::row_value`]); `Err`: the text in its place, where the
    /// account may not see it.
    fn shown(
        &self,
        field: (u64, u64, u64),
        record: Option<usize>,
        group: &[usize],
        kind: u64,
    ) -> Result<Option<calc::Value>, &'static str> {
        if self.print.blank {
            return Ok(None);
        }
        let from = layout_to(self.layout);
        if let Some((to, row)) = self.row {
            let found = engine::FoundSet {
                table: self.db.table_of(from).map_or(0, |t| t.id),
                records: self.found,
                sort: self.sort,
            };
            let (ft, f) = ((field.0 & 0xFFF) as u32, field.1 as u32);
            let v = match self.rep(field) {
                1 => self.db.row_value(to, row, ft, f, found),
                rep => {
                    let (from, row) = self.db.drawn_from(to, row, ft);
                    let row = if self.db.same_record(from, ft) {
                        Some(row)
                    } else {
                        self.db.related(from, row, ft).first().copied()
                    };
                    match (self.db.table_of(ft), row) {
                        // The table's, related record or not.
                        (Some(t), _) if t.is_global(f) => {
                            self.db.shown_value(t.id, 0, f, rep, None)
                        }
                        (Some(t), Some(r)) => self.db.shown_value(t.id, r, f, rep, None),
                        _ => return Ok(None),
                    }
                }
            };
            return v.map(Some).ok_or((self.print.tr)(engine::NO_ACCESS_TEXT));
        }
        if no_access(self.db, from, field, record) {
            return Err((self.print.tr)(engine::NO_ACCESS_TEXT));
        }
        Ok(self.field_value(field, record, group, kind))
    }

    /// [`Self::shown`] of field object `o`, `None` for another; `Err` too
    /// where the file its field is in cannot be opened.
    fn object(
        &self,
        o: &LayoutObject,
        record: Option<usize>,
        group: &[usize],
        kind: u64,
    ) -> Option<Result<Option<calc::Value>, &'static str>> {
        let field = o.field?;
        let to = (field.0 & 0xFFF) as u32;
        let gone = || match self.db.missing_text(to, field.1 as u32) {
            _ if self.print.blank => None,
            _ if self.db.file_missing(to) => Some("<File Missing>"),
            t => t,
        };
        Some(match gone() {
            Some(t) => Err((self.print.tr)(t)),
            None => self.shown(field, record, group, kind),
        })
    }

    /// The repetition `field` names, one its field has.
    fn rep(&self, (to, f, rep): (u64, u64, u64)) -> u32 {
        let t = self.db.table_of((to & 0xFFF) as u32);
        let f = t.and_then(|t| t.field(f as u32));
        let reps = f.map_or(1, engine::repetitions);
        rep.clamp(1, reps.into()) as u32
    }

    /// Value a field object shows for `record`, summary fields over `group`
    /// or, by the `kind` of part it is in, up to the record or over the
    /// whole found set (PRT-D2 R19, R20).
    fn field_value(
        &self,
        field: (u64, u64, u64),
        record: Option<usize>,
        group: &[usize],
        kind: u64,
    ) -> Option<calc::Value> {
        let (to, fid) = ((field.0 & 0xFFF) as u32, field.1 as u32);
        let t = self.db.table_of(to)?;
        let f = t.field(fid)?;
        let from = layout_to(self.layout);
        if f.kind == FieldKind::Summary {
            return Some(match record {
                // Running summaries and fractions show the record's own value.
                Some(r) if to == from && kind == part::BODY => {
                    self.sums.at(self.db, (t.id, fid), r, self.found, self.sort)
                }
                _ if to == from
                    && kind != part::LEADING_SUB_SUMMARY
                    && kind != part::TRAILING_SUB_SUMMARY =>
                {
                    self.sums.total(self.db, (t.id, fid), self.found)
                }
                _ if to == from => {
                    self.sums
                        .over(self.db, (t.id, fid), group, self.found, self.sort)
                }
                _ => {
                    let set = record.map_or_else(Vec::new, |r| self.db.related(from, r, to));
                    engine::summarize(self.db, t.id, fid, &set, &set)
                }
            });
        }
        let r = if to == from {
            record?
        } else {
            self.db.related(from, record?, to).first().copied()?
        };
        self.db.shown_value(t.id, r, fid, self.rep(field), None)
    }

    /// The record's stored text of a field object's value, which « as
    /// entered » shows (LAY-03 v1.11 §2.11.1).
    // ponytail: fields of the layout's own table only; a related field's
    // text is produced again from its value.
    fn field_stored(&self, field: Option<(u64, u64, u64)>, record: Option<usize>) -> Option<&str> {
        let rep = self.rep(field?);
        let (to, fid, _) = field?;
        let to = (to & 0xFFF) as u32;
        if to != self.to() {
            return None;
        }
        self.db
            .stored_rep(self.db.table_of(to)?.id, record?, fid as u32, rep)
    }

    /// APP-11: the style runs of a field object's value, as
    /// [`Self::field_stored`] finds it.
    fn field_styled(
        &self,
        field: Option<(u64, u64, u64)>,
        record: Option<usize>,
    ) -> Option<engine::Styled> {
        let rep = self.rep(field?);
        let (to, fid, _) = field?;
        let to = (to & 0xFFF) as u32;
        if to != self.to() {
            return None;
        }
        self.db
            .styled_rep(self.db.table_of(to)?.id, record?, fid as u32, rep)
    }

    /// Text object `o`'s text (`text` and `rank`: [`live_text`]) with its
    /// placeholders replaced: `<<Field>>`, `<<TO::Field>>` and `<<$$name>>`
    /// too. LAY-09 v1.6 §2.5 (P07): a merge field by name is looked up only
    /// in BaseCraft's own objects ([`LayoutObject::merges_names`]).
    fn merge(
        &self,
        o: &LayoutObject,
        text: (&str, &Cell<usize>),
        record: Option<usize>,
        group: &[usize],
        kind: u64,
    ) -> String {
        let to = self.to();
        let found = self.row.is_none().then(|| engine::FoundSet {
            table: self.db.table_of(to).map_or(0, |t| t.id),
            records: self.found,
            sort: self.sort,
        });
        live_text(self.db, o, text, to, record, found, |name| {
            // LAY-09 §2.2 (M04): the session's variables, as calculations
            // read them; one not set shows nothing.
            if name.starts_with("$$") {
                let w = &self.db.windows;
                let key = fmstore::runtime::callstack::key(name, 1);
                let v = w.set.get(name, 1).or_else(|| w.globals.get(&key).cloned());
                return Some(
                    v.map_or_else(String::new, |v| merged_text(self.db, o.format.as_ref(), &v)),
                );
            }
            let (to, f) = match fmp12::layouts::merge_ref(name) {
                None if o.merges_names() => self.db.merge_field(name, to)?,
                r => r?,
            };
            if let Some(t) = self.db.missing_text(to, f).filter(|_| !self.print.blank) {
                return Some((self.print.tr)(t).to_string());
            }
            Some(self.field_text(
                (to.into(), f.into(), fmstore::merge::repetition(name).into()),
                o.format.as_ref(),
                record,
                group,
                kind,
            ))
        })
    }
}

/// How the items of a checkbox or radio button set stand, in points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SetItem {
    /// Where the first one stands inside the border and padding.
    pub at: (f64, f64),
    /// How far apart the rows are.
    pub pitch: f64,
    /// The side of the box, at its column's left edge. `None`: not measured.
    pub side: Option<f64>,
    /// Where the text starts in its column.
    pub text: f64,
    /// The gap after a column's widest text.
    pub gap: f64,
}

impl SetItem {
    /// The items of a set in `size` pt text whose lines are `line`, where the
    /// theme puts them (`item`, [`look::item`]), inside `border` (its widths:
    /// top, right, bottom, left).
    pub fn new(
        size: f64,
        line: Option<fp::Line>,
        item: Option<(f32, f32)>,
        border: [f32; 4],
    ) -> Self {
        // As the text's lines, where their rule is known: on a Mac
        // ([`fp::line`]). Else LAY-08 v1.2 §2.7: 24 pt at 16 pt. 🔸 There
        // other sizes: in proportion.
        let pitch = line.map_or(size * 1.5, |l| l.height());
        let Some((left, text)) = item.filter(|_| line.is_some()) else {
            // 🔸 Not measured: chosen so the ten vectors of §2.7 hold with
            // 16 pt Helvetica widths.
            return SetItem {
                at: (0.0, 0.0),
                pitch,
                side: None,
                text: 22.0,
                gap: 8.0,
            };
        };
        // FileMaker Pro 26.0.1 on a Mac, six sizes from 9 to 24 pt. Without a
        // border a point stays free, as in an edit box.
        let free = |side: usize| f64::from((1.0 - border[side]).max(0.0));
        SetItem {
            at: (free(3) + f64::from(left), free(0)),
            pitch,
            side: Some(size),
            text: f64::from(text),
            gap: size * 2.0,
        }
    }

    /// The box as paper and Layout mode draw it in `size` pt text: how far it
    /// stands from its column's left edge, and its side.
    pub fn drawn(&self, size: f64) -> (f64, f64) {
        self.side
            .map_or((2.0, (size * 0.75).round()), |side| (0.0, side))
    }
}

/// LAY-08 v1.2 §2.7: where the items of a set `w` × `h` points go, given
/// their text widths: (item, x, y) from the object's top-left corner. As
/// many rows as the height holds (at least one; the last one may lack a
/// point, FileMaker Pro 26.0.1 on a Mac), down the columns first, each column
/// as wide as its widest item plus the gap; a column starting at or past `w`
/// is left out, and on a Mac also one whose box doesn't fit. The caller clips
/// the rest at the object's right edge (no wrapping).
pub fn set_cells(w: f64, h: f64, it: &SetItem, text_widths: &[f64]) -> Vec<(usize, f64, f64)> {
    // The point, and what a place loses as an `f32`.
    let rows = (((h + 1.01) / it.pitch).floor() as usize).max(1);
    let mut out = Vec::new();
    let mut x = it.at.0;
    for (c, col) in text_widths.chunks(rows).enumerate() {
        if x >= w || (c > 0 && it.side.is_some_and(|side| x + side > w)) {
            break;
        }
        out.extend((0..col.len()).map(|r| (c * rows + r, x, it.at.1 + r as f64 * it.pitch)));
        x += it.text + col.iter().copied().fold(0.0, f64::max) + it.gap;
    }
    out
}

/// Where a container field `w` × `h` points shows a file that is no picture,
/// from its corner: its icon (left, top, side) and its name's box. The icon
/// stands above the name, or beside it in a field too low for both, such as
/// Table view's (FileMaker Pro 26.0.1: 60 and 22 or 17 points high; 🔸 from
/// which height).
pub fn file_places(w: f64, h: f64, font_size: f64) -> ([f64; 3], Rect) {
    if h >= 3.0 * font_size {
        let side = (h * 0.5).clamp(10.0, 32.0);
        return ([(w - side) / 2.0, 2.0, side], (0.0, h / 2.0, w, h / 2.0));
    }
    let side = (h - 4.0).clamp(8.0, 16.0);
    let left = side + 2.0;
    (
        [2.0, (h - side) / 2.0, side],
        (left, 0.0, (w - left).max(0.0), h),
    )
}

/// The symbols of layout text (Claris, "Inserting the date, page number,
/// or other variable onto a layout"): `{{Name}}` shows `Get ( Name )`
/// (`{{PageNumber}}`, `{{PageCount}}`, `{{CurrentDate}}`, `{{CurrentTime}}`,
/// `{{UserName}}`, `{{RecordNumber}}`, `{{AccountName}}`…), the name in
/// any case and with nothing else between the braces, or its LAY-09 number
/// (`{{1015}}` page, `{{1020}}` record, `{{1002}}` date, `{{1029}}` time;
/// v1.11 §2.1.3: any `{{1000 + Get code}}`, `{{1043}}` `RecordAccess`).
/// Anything else stays as typed. Page flags come from [`calc::functions::set_page`].
/// ponytail: `{{RecordNumber}}` in a portal row is the record's number,
/// not the row's.
pub fn symbols(
    db: &Database,
    text: &str,
    to: u32,
    record: Option<usize>,
    found: Option<engine::FoundSet>,
) -> String {
    fmstore::merge::scan(text, |open, name| {
        let v = (open == '{').then(|| symbol(db, name, true, to, record, found))??;
        Some(engine::stored_text(&v, &db.locale))
    })
}

/// What `{{name}}` shows ([`symbols`]); `None`: it is no symbol. LAY-09 §2.2
/// (M05): FileMaker draws a name kept in a file as text, so names count only
/// with `by_name` ([`fmp12::layouts::LayoutObject::merges_names`]).
fn symbol(
    db: &Database,
    name: &str,
    by_name: bool,
    to: u32,
    record: Option<usize>,
    found: Option<engine::FoundSet>,
) -> Option<calc::Value> {
    // LAY-09 §2.3: FileMaker stores the symbols it inserts as numbers.
    let number = name.parse().ok().and_then(fmp12::layouts::symbol_get);
    let name = number.or(by_name.then_some(name))?;
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) {
        return None;
    }
    let table = db.table_of(to).map_or(0, |t| t.id);
    let scope = engine::Scope {
        found,
        self_value: None,
    };
    db.eval_source_in(&format!("Get ( {name} )"), table, to, record, &scope)
        .ok()
}

/// The text a value merged in a text object shows, whatever placeholder it
/// comes from: in the object's own data formats `format` (LAY-D4 R23, R24),
/// else in the active locale's form (LOC-01 §2.4). A General number keeps
/// all its digits here (FileMaker Pro 26.0.1).
// ponytail: the negative colour is left out (LAY-D4 R25, to observe).
pub fn merged_text(
    db: &Database,
    format: Option<&fmp12::formats::Format>,
    v: &calc::Value,
) -> String {
    let own = |f| format::apply(f, v, &db.locale);
    format
        .and_then(own)
        .map_or_else(|| db.plain_text(v), |x| x.0)
}

/// The text `text` of live text object `o` with its placeholders replaced
/// for `record`, in one pass: what a placeholder shows is not searched for
/// others (LAY-09 §4). Symbols ([`symbols`]); each `<<ƒ:…>>` by the value of
/// the layout calculation of the same rank (v1.11 §2.1.4,
/// [`fmp12::layouts::LayoutObject::text_calcs`]); any other `<<name>>` by
/// `merged ( name )`, `None` leaving it as it is.
/// `text` may be a piece of the object's text, its pieces given in order:
/// `rank` counts the calculations of those before it.
pub fn live_text(
    db: &Database,
    o: &fmp12::layouts::LayoutObject,
    (text, rank): (&str, &Cell<usize>),
    to: u32,
    record: Option<usize>,
    found: Option<engine::FoundSet>,
    mut merged: impl FnMut(&str) -> Option<String>,
) -> String {
    let table = db.table_of(to).map_or(0, |t| t.id);
    let scope = engine::Scope {
        found,
        self_value: None,
    };
    let by_name = o.merges_names();
    fmstore::merge::scan(text, |open, inner| {
        if open == '{' {
            let v = symbol(db, inner, by_name, to, record, found)?;
            return Some(merged_text(db, o.format.as_ref(), &v));
        }
        let calc = o.text_calcs.get(rank.get());
        let Some(t) = calc.filter(|_| inner.starts_with('ƒ')) else {
            return merged(inner);
        };
        rank.set(rank.get() + 1);
        let v = db
            .eval_tokens_scoped(t, table, to, record, &scope, None)
            .unwrap_or_else(|_| calc::Value::text("?"));
        Some(merged_text(db, o.format.as_ref(), &v))
    })
}

/// [`live_text`], its merge fields and variables left as they are.
pub fn placeholders(
    db: &Database,
    o: &fmp12::layouts::LayoutObject,
    text: (&str, &Cell<usize>),
    to: u32,
    record: Option<usize>,
    found: Option<engine::FoundSet>,
) -> String {
    live_text(db, o, text, to, record, found, |_| None)
}

/// (x, y, width, height) on the page.
pub type Rect = (f64, f64, f64, f64);

fn bounds((x, y, w, h): Rect) -> PdfBounds {
    PdfBounds {
        top: y,
        left: x,
        bottom: y + h,
        right: x + w,
    }
}

fn rgb(c: look::Color) -> [f64; 3] {
    [c[0], c[1], c[2]].map(f64::from)
}

/// `fmstore::pdf` face bits drawn from a style run's (the same values):
/// strike-through, super / subscript, underlines, highlight, condensed,
/// extended. Bold and italic pick the font.
const RUN_FACES: u16 = fp::FACE_STRIKE
    | fp::FACE_SUPERSCRIPT
    | fp::FACE_SUBSCRIPT
    | fp::FACE_WORD_UNDERLINE
    | fp::FACE_DOUBLE_UNDERLINE
    | fp::FACE_UNDERLINE
    | fp::FACE_HIGHLIGHT
    | fp::FACE_CONDENSED
    | fp::FACE_EXTENDED;

/// An installed font embedded by `fmstore::pdf`.
pub struct FontFile {
    name: String,
    pub family: String,
    /// The standalone TrueType file.
    pub data: Arc<[u8]>,
    /// What [`fonts::find`] finds it by: family list, bold, italic; `None`:
    /// [`fonts::fallback`]'s.
    pub list: Option<(String, bool, bool)>,
    /// Ascent per point of size.
    pub ascent: f64,
    /// Descent per point of size, positive.
    descent: f64,
    /// Only for characters the texts' own fonts lack ([`fonts::covering`]).
    stand_in: bool,
}

/// A picture file's bytes, shared by the shapes that draw it.
type File = Arc<[u8]>;

/// The pages drawn as `fmstore::pdf` shapes (a group per page in page
/// coordinates, and one per cut band, clipped to it), and the installed
/// fonts they use.
#[derive(Default)]
pub struct Out {
    pub pages: Vec<PdfPage>,
    pub fonts: Vec<FontFile>,
    /// Where the portals are (left, top, width, height), all pages together.
    pub portals: Vec<Rect>,
    /// Text goes at the top of its line boxes, not where its baselines
    /// ([`Out::lines`]) put it: what a page's cut falls between.
    boxes: bool,
    /// Pixels per point of the shadows and gradients (0: 1), where the
    /// drawing is looked at on a screen.
    pub dots: f32,
    /// (family list, bold, italic) → index into `fonts`.
    keys: std::collections::HashMap<(String, bool, bool), Option<usize>>,
    /// Shadows and gradients drawn so far, by what they are: where each
    /// goes from its box's corner, and its PNG.
    rasters: std::collections::HashMap<String, Option<(Rect, File)>>,
    /// Picture files drawn so far and what the PDF holds for them
    /// ([`Out::file`]); `None`: not a picture.
    files: std::collections::HashMap<File, Option<File>>,
    /// The pictures of containers stored by reference, by their paths.
    references: std::collections::HashMap<String, Option<File>>,
    /// What the value lists that depend on no record show for the values
    /// stored ([`Database::value_list_texts`]).
    labels: std::collections::HashMap<u32, Option<BTreeMap<String, String>>>,
    /// While [`Out::lines_of`] asks: the lines, which are then not drawn.
    asked: Option<Lines>,
}

/// The lines of one text together.
#[derive(Clone, Copy)]
struct Lines {
    /// How wide the longest is, without the spaces at its end.
    width: f64,
    height: f64,
    /// Whether all of them start at the left.
    left: bool,
}

impl Lines {
    const NONE: Lines = Lines {
        width: 0.0,
        height: 0.0,
        left: true,
    };
}

/// Where text is broken into lines besides `\r` / `\n`.
#[derive(Clone, Copy, PartialEq)]
enum Wrap {
    No,
    /// A text object's own words, as [`Wrap::No`]: the spaces at the end of a
    /// line count where it is aligned right or centred ([`Out::end_spaces`]).
    Typed,
    /// LAY-09 v1.7 §2.5 (P09), a text object: between words to the text
    /// box's width; the lines that begin past its bottom are not drawn, and
    /// the one across it is cut there (FileMaker Pro 26.0.1).
    Object,
    /// PRN-02 §2.8.5, a field's value: between words, 🔸 a word longer than
    /// the line between letters (as on screen, LAY-08 §2.6); the lines past
    /// the text box are written, and hidden by its clip.
    Field,
    /// A field's number: on one line, or "?" where the text box is too narrow
    /// for it (FileMaker Pro 26.0.1). Cut or broken, it would look like
    /// another number.
    Number,
}

impl Out {
    fn page(&mut self, paper: &Paper) {
        self.pages.push(PdfPage::default());
        self.group(bounds((0.0, 0.0, paper.right(), paper.height)));
    }

    /// Starts a group on the current page: shapes after it are drawn
    /// from its top-left corner and clipped to it.
    fn group(&mut self, b: fmstore::layouts::Bounds) {
        if let Some(p) = self.pages.last_mut() {
            p.groups.push(fp::Group {
                bounds: b,
                shapes: Vec::new(),
                cut: None,
                starts: true,
            });
        }
    }

    fn shape_count(&self) -> usize {
        self.pages
            .last()
            .and_then(|p| p.groups.last())
            .map_or(0, |g| g.shapes.len())
    }

    /// The shapes added since `from`, turned by `tenths` about the centre
    /// of `b` (LAY-06 v1.7, [`Shape::Rotated`]).
    fn turn_since(&mut self, from: usize, b: fmstore::layouts::Bounds, tenths: u64) {
        if let Some(g) = self.pages.last_mut().and_then(|p| p.groups.last_mut()) {
            let shapes = g.shapes.split_off(from.min(g.shapes.len()));
            g.shapes.push(Shape::Rotated {
                bounds: b,
                tenths,
                shapes,
            });
        }
    }

    /// What `draw` adds, at `c`'s opacity ([`rgb`] keeps its colour only).
    fn faded(&mut self, c: look::Color, draw: impl FnOnce(&mut Self)) {
        let from = self.shape_count();
        draw(self);
        if c[3] < 1.0
            && let Some(g) = self.pages.last_mut().and_then(|p| p.groups.last_mut())
        {
            let shapes = g.shapes.split_off(from.min(g.shapes.len()));
            g.shapes.extend(shapes.into_iter().map(|s| Shape::Faded {
                alpha: f64::from(c[3]),
                shape: Box::new(s),
            }));
        }
    }

    fn shape(&mut self, s: Shape) {
        if let Some(g) = self.pages.last_mut().and_then(|p| p.groups.last_mut()) {
            g.shapes.push(s);
        }
    }

    fn line(&mut self, a: (f64, f64), b: (f64, f64), width: f64, c: look::Color) {
        let stroke = Some(Stroke { width, rgb: rgb(c) });
        // `Geometry::Line` runs from the top-left to the bottom-right
        // corner; other directions go through a path.
        if (b.0 - a.0) * (b.1 - a.1) < 0.0 {
            return self.poly(&[a, b], false, None, stroke);
        }
        let (x, y) = (a.0.min(b.0), a.1.min(b.1));
        self.shape(Shape::Path {
            bounds: bounds((x, y, (b.0 - a.0).abs(), (b.1 - a.1).abs())),
            geometry: Geometry::Line,
            fill: None,
            stroke,
            dash: Dash::Solid,
        });
    }

    /// A polyline or polygon in page coordinates, as an icon path (§2.8.6)
    /// laid over its bounding box.
    fn poly(
        &mut self,
        points: &[(f64, f64)],
        closed: bool,
        fill: Option<[f64; 3]>,
        stroke: Option<Stroke>,
    ) {
        let Some(&first) = points.first() else {
            return;
        };
        let pad = stroke.map_or(0.0, |s| s.width);
        let (mut x0, mut y0, mut x1, mut y1) = (first.0, first.1, first.0, first.1);
        for &(x, y) in points {
            (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
        }
        let r = (x0 - pad, y0 - pad, x1 - x0 + 2.0 * pad, y1 - y0 + 2.0 * pad);
        let size = r.2.max(r.3).max(0.01);
        let k = size / fp::ICON_VIEW;
        let (cx, cy) = (r.0 + r.2 / 2.0, r.1 + r.3 / 2.0);
        let at = |(x, y): (f64, f64)| {
            let h = fp::ICON_VIEW / 2.0;
            ((x - cx) / k + h, (y - cy) / k + h)
        };
        let mut segs: Vec<Seg> = points
            .iter()
            .enumerate()
            .map(|(i, &p)| {
                let (x, y) = at(p);
                if i == 0 {
                    Seg::Move(x, y)
                } else {
                    Seg::Line(x, y)
                }
            })
            .collect();
        if closed {
            segs.push(Seg::Close);
        }
        self.shape(Shape::Icon {
            bounds: bounds(r),
            size,
            paths: vec![IconPath {
                segs,
                fill,
                stroke: stroke.map(|s| Stroke {
                    width: s.width / k,
                    ..s
                }),
            }],
        });
    }

    /// The embedded font for font family list `family` (font catalog, e.g.
    /// "arial,sans-serif"; `None`: the default sans-serif font); egui's
    /// bundled font ([`fonts::fallback`]) when no installed TrueType face
    /// can be found (always on the web).
    fn font(&mut self, family: Option<&str>, bold: bool, italic: bool) -> Option<usize> {
        let family = family.unwrap_or("sans-serif");
        let key = (family.to_string(), bold, italic);
        if let Some(i) = self.keys.get(&key) {
            return *i;
        }
        let ttf = |list: &str| {
            #[cfg(test)]
            if tests::NO_SYSTEM_FONTS.with(std::cell::Cell::get) {
                return None;
            }
            let face = fonts::find(list, bold, italic)?;
            let (name, data) = fonts::pdf_font(&face, bold, italic)?;
            Some((name, face.family, data, Some((list.into(), bold, italic))))
        };
        let fallback = || {
            let (name, family, data) = fonts::fallback(family);
            (name, family, data, None)
        };
        // A CFF face: the default sans-serif font instead.
        let i = ttf(family)
            .or_else(|| ttf("sans-serif"))
            .or_else(|| Some(fallback()))
            .map(|(name, family, data, list)| {
                self.fonts
                    .iter()
                    .position(|f| f.name == name)
                    .unwrap_or_else(|| {
                        let (ascent, descent) =
                            fmstore::pdf::TrueType::parse(&data).map_or((0.8, 0.2), |t| {
                                let u = f64::from(t.units);
                                (f64::from(t.ascent) / u, -f64::from(t.descent) / u)
                            });
                        self.fonts.push(FontFile {
                            name,
                            family,
                            data: data.into(),
                            list,
                            ascent,
                            descent,
                            stand_in: true,
                        });
                        self.fonts.len() - 1
                    })
            });
        self.keys.insert(key, i);
        i
    }

    /// A style run, cut where its font lacks a character that another
    /// installed one has ([`fonts::pieces`]); none without a font.
    #[allow(clippy::too_many_arguments)]
    fn run(
        &mut self,
        family: Option<&str>,
        bold: bool,
        italic: bool,
        text: &str,
        size: f64,
        c: look::Color,
        face: u16,
    ) -> Vec<Run> {
        let Some(own) = self.font(family, bold, italic) else {
            return Vec::new();
        };
        self.fonts[own].stand_in = false;
        let run = |text: &str, font| Run {
            rgb: rgb(c),
            face: face & RUN_FACES,
            ..Run::new(text, font, size)
        };
        #[cfg(test)]
        if tests::NO_SYSTEM_FONTS.with(std::cell::Cell::get) {
            return vec![run(text, own)];
        }
        let pieces = {
            let tt = fp::TrueType::parse(&self.fonts[own].data);
            let has = |c| tt.as_ref().is_none_or(|t| t.glyph(c) != 0);
            fonts::pieces(text, has, bold, italic)
        };
        if pieces.is_empty() {
            return vec![run(text, own)];
        }
        let font = |out: &mut Self, f: Option<String>| match f {
            Some(f) => out.font(Some(&f), bold, italic).unwrap_or(own),
            None => own,
        };
        (pieces.into_iter())
            .map(|(f, s)| run(&s, font(self, f)))
            .collect()
    }

    /// Lines of runs (each with its alignment and size) in `r` less the
    /// padding, aligned vertically as `lk` says, one text block per line.
    /// PRN-02 v1.7 §2.1a (F31–F32): each line is clipped across and at the
    /// bottom to the text box, a field's value and its placeholder alike.
    fn lines(&mut self, lk: &Look, r: Rect, lines: Vec<(Vec<Run>, Align, f64)>, wrap: Wrap) {
        let (x, y, w, h) = r;
        let [pt, pr, pb, pl] = lk.room().map(f64::from);
        let (cx, cy, cw, ch) = (
            x + pl,
            y + pt,
            (w - pl - pr).max(0.0),
            (h - pt - pb).max(0.0),
        );
        let lines = match wrap {
            Wrap::No | Wrap::Typed => lines,
            Wrap::Object => self.wrapped(lines, cw, false),
            Wrap::Field => self.wrapped(lines, cw, true),
            Wrap::Number => {
                let (typed, first) = (lines.len(), lines.first().cloned());
                let lines = self.wrapped(lines, cw, true);
                match first {
                    Some((mut runs, align, size)) if lines.len() > typed => {
                        runs.truncate(1);
                        runs.iter_mut().for_each(|r| r.text = "?".into());
                        vec![(runs, align, size)]
                    }
                    _ => lines,
                }
            }
        };
        // The lines FileMaker makes, where its rule is known.
        let known: Vec<Option<fp::Line>> = (lines.iter())
            .map(|(runs, _, size)| match runs.as_slice() {
                [] => self.empty_line(lk, *size),
                runs => self.text_line(runs),
            })
            .collect();
        let pitch = fp::LEADING * f64::from(lk.spacing);
        let heights: Vec<f64> = (lines.iter().zip(&known))
            .map(|(l, known)| known.map_or(l.2 * pitch, |k| lk.apart(&k)))
            .collect();
        let block: f64 = heights.iter().sum();
        // How much higher the last line is on its own than its spacing makes
        // it. An object that slides up is as high as its lines with that, up
        // to a whole point (less what a spacing of 1.2 is more, in an f32).
        let more = (known.last().copied().flatten()).map(|l| l.height() - lk.apart(&l));
        if self.asked.is_some() {
            self.asked = Some(Lines {
                width: self.widest(&lines),
                height: more.map_or(block, |more| (block + more - 1e-3).ceil()),
                left: lines.iter().all(|l| matches!(l.1, Align::Left)),
            });
            return;
        }
        let block = block + more.map_or(0.0, |more| more.max(0.0));
        // FileMaker on macOS: every line's baseline is its ascent below its
        // top, in whole points; the room that spacing adds is below the line.
        //
        // PRN-02 v1.8 §2.1a (F31–F34): every alignment places one line in
        // a line box of the font's ascent and descent, each rounded up
        // (19 = 15 + 4 for Arial 16 pt), its baseline at the rounded
        // ascent; the block's top is where the drawn ascent puts it.
        // Several lines keep their pitch-high block (PRN-01 PR12–PR14), the
        // first baseline below its top as on screen, in whole points (§2.8.5:
        // 12, 27… for Arial 12 pt).
        // ponytail: rounding up fits Arial 16 pt (F33); other fonts and
        // several lines 🔸.
        let (lbox, shift) = match (lines.as_slice(), known.as_slice()) {
            (_, [Some(_), ..]) => (block, 0.0),
            ([one], _) => {
                let (a, d) = self.metrics(one);
                let (h, base) = fp::line_box(a, d);
                (h, base - a)
            }
            ([first, ..], _) => {
                let (a, d) = self.metrics(first);
                let lead = ((first.2 * fp::LEADING - a - d) / 2.0).max(0.0);
                // (Never above the box: PRN-01 PR14 puts a line on the page
                // that holds its top.)
                (block, (a + lead).round().max(a) - a)
            }
            ([], _) => return,
        };
        let boxes = self.boxes && (lk.valign == 0 || lines.len() > 1);
        let shift = if boxes { 0.0 } else { shift };
        let mut top = match lk.valign {
            0 => cy + shift,
            // Text of several lines that does not fit starts at the top
            // (P09; LAY-08 §2.3: the first line of a field shows).
            _ if (wrap == Wrap::Object || lines.len() > 1) && block > ch => cy + shift,
            2 => cy + ch - lbox + shift,
            _ => cy + (ch - lbox) / 2.0 + shift,
        };
        let bottom = cy + ch;
        let count = lines.len();
        let lines = lines.into_iter().zip(known).zip(heights);
        for (i, (((runs, align, _), known), lh)) in lines.enumerate() {
            if wrap == Wrap::Object && i > 0 && top >= bottom {
                break;
            }
            if !runs.is_empty() {
                // Another font's characters sit on the line's own baseline.
                let ascent = |r: &Run| self.fonts[r.font].ascent * r.size;
                let highest = runs.iter().map(ascent).fold(0.0, f64::max);
                let own = self.metrics(&(runs.clone(), align, 0.0)).0;
                let base = known.filter(|_| !boxes).map_or(own, |k| k.ascent);
                // (A line that begins below the box shows nothing.)
                let begins = top < bottom;
                let top = top + base - highest;
                let high = if begins { bottom - top } else { 0.0 };
                // ponytail: a centred line wider than its box is cut that
                // much before the box's right edge.
                let spaces = match (wrap, align) {
                    (Wrap::Typed, Align::Right | Align::Center) => {
                        self.end_spaces(&runs, i + 1 < count)
                    }
                    _ => 0.0,
                };
                self.shape(Shape::Block(fp::TextBlock {
                    bounds: bounds((cx, top, (cw - spaces).max(0.0), high.max(0.0))),
                    runs,
                    align,
                    wrap: false,
                }));
            }
            top += lh;
        }
    }

    /// The lines of the one text that `draw` draws.
    fn lines_of(&mut self, draw: impl FnOnce(&mut Self)) -> Lines {
        self.asked = Some(Lines::NONE);
        draw(self);
        self.asked.take().unwrap_or(Lines::NONE)
    }

    /// How wide the longest of `lines` is, without the spaces at its end.
    fn widest(&self, lines: &[(Vec<Run>, Align, f64)]) -> f64 {
        let fonts = self.fonts.iter().map(|f| fp::TrueType::parse(&f.data));
        let fonts: Vec<Option<fp::TrueType>> = fonts.collect();
        let width = |runs: &[Run]| {
            let (mut end, mut last) = (0.0, 0.0);
            for r in runs {
                let Some(tt) = fonts.get(r.font).and_then(Option::as_ref) else {
                    continue;
                };
                let drawn = |c: &char| !c.is_control() || *c == '\t';
                for c in r.text.chars().filter(drawn) {
                    end = fp::line_end(end, c, fp::run_advance(tt, r, c));
                    if c != ' ' {
                        last = end;
                    }
                }
            }
            last
        };
        lines.iter().map(|l| width(&l.0)).fold(0.0, f64::max)
    }

    /// How much room the spaces at the end of a line of a text object take,
    /// each in its own size. FileMaker Pro 26.0.1 counts one more before a
    /// line break (`more`), after a no-break space too.
    fn end_spaces(&self, runs: &[Run], more: bool) -> f64 {
        let signs = (runs.iter().rev()).flat_map(|r| r.text.chars().rev().map(move |c| (r, c)));
        let space = |r: &Run| {
            let tt = (self.fonts.get(r.font)).and_then(|f| fp::TrueType::parse(&f.data));
            tt.map_or(0.0, |tt| fp::run_advance(&tt, r, ' '))
        };
        let breaks = match signs.clone().next() {
            Some((r, ' ' | '\u{a0}')) if more => space(r),
            _ => 0.0,
        };
        let own = signs.take_while(|s| s.1 == ' ');
        breaks + own.map(|(r, _)| space(r)).sum::<f64>()
    }

    /// The ascent and descent (points) of a line of runs: the largest of
    /// its runs', as the PDF block places its baseline, those of a
    /// [`FontFile::stand_in`] only when it has no other; of its size when
    /// it has none.
    fn metrics(&self, (runs, _, size): &(Vec<Run>, Align, f64)) -> (f64, f64) {
        if runs.is_empty() {
            return (0.8 * size, 0.2 * size);
        }
        self.own_fonts(runs)
            .map(|(f, size)| (f.ascent * size, f.descent * size))
            .fold((0.0, 0.0), |(a, d), (x, y)| {
                (f64::max(a, x), f64::max(d, y))
            })
    }

    /// The fonts and sizes of a line's runs, without those of a
    /// [`FontFile::stand_in`] when it has others.
    fn own_fonts<'a>(&'a self, runs: &'a [Run]) -> impl Iterator<Item = (&'a FontFile, f64)> {
        let font = |r: &Run| self.fonts.get(r.font);
        let own = move |r: &Run| font(r).is_some_and(|f| !f.stand_in);
        let all = !runs.iter().any(own);
        (runs.iter())
            .filter(move |r| all || own(r))
            .filter_map(move |r| Some((font(r)?, r.size)))
    }

    /// The line that FileMaker makes of `runs`, if known ([`fp::line`]).
    fn text_line(&self, runs: &[Run]) -> Option<fp::Line> {
        fp::line(self.own_fonts(runs).map(|(f, size)| (&f.data[..], size)))
    }

    /// An empty line: as high as one in `lk`'s own font.
    fn empty_line(&mut self, lk: &Look, size: f64) -> Option<fp::Line> {
        let own = self.font(lk.family.as_deref(), lk.bold, lk.italic)?;
        fp::line([(&self.fonts[own].data[..], size)])
    }

    /// Lines broken to `width` between words, with `split` in the words
    /// longer than it too (`fmstore::pdf::wrap_runs_split`), measured in the
    /// embedded fonts.
    fn wrapped(
        &self,
        lines: Vec<(Vec<Run>, Align, f64)>,
        width: f64,
        split: bool,
    ) -> Vec<(Vec<Run>, Align, f64)> {
        let tts: Vec<Option<fp::TrueType>> = self
            .fonts
            .iter()
            .map(|f| fp::TrueType::parse(&f.data))
            .collect();
        let adv = |r: &Run, c: char| {
            tts.get(r.font)
                .and_then(Option::as_ref)
                .map_or(0.0, |t| fp::run_advance(t, r, c))
        };
        let mut out = Vec::new();
        for (runs, align, size) in lines {
            let b = fp::TextBlock {
                bounds: bounds((0.0, 0.0, width, 0.0)),
                runs,
                align,
                wrap: true,
            };
            for row in fp::wrap_runs_split(&b, adv, split) {
                let mut runs: Vec<Run> = vec![];
                let mut last = None;
                for (i, c) in row {
                    if last != Some(i) {
                        last = Some(i);
                        runs.push(Run {
                            text: String::new(),
                            ..b.runs[i].clone()
                        });
                    }
                    if let Some(r) = runs.last_mut() {
                        r.text.push(c);
                    }
                }
                out.push((runs, align, size));
            }
        }
        out
    }

    /// Text in `lk`'s font, size and colour, one line per `\r` / `\n`.
    fn text(&mut self, lk: &Look, r: Rect, text: &str) {
        self.text_wrapped(lk, r, text, Wrap::No);
    }

    /// [`Self::text`], broken into lines as `wrap` says.
    fn text_wrapped(&mut self, lk: &Look, r: Rect, text: &str, wrap: Wrap) {
        if text.is_empty() {
            return;
        }
        if lk.faces != 0 {
            return paint_runs(self, lk, r, text, (&[], &[]), wrap, str::to_string);
        }
        let size = f64::from(lk.font_size.max(4.0));
        let lines = text
            .split(['\r', '\n'])
            .map(|line| {
                let runs = self.run(
                    lk.family.as_deref(),
                    lk.bold,
                    lk.italic,
                    line,
                    size,
                    lk.color,
                    0,
                );
                (runs, align(lk.align), size)
            })
            .collect();
        self.lines(lk, r, lines, wrap);
    }

    /// One line of chart text, its baseline at `y`, in the default font.
    fn chart_text(&mut self, x: f64, y: f64, size: f32, bold: bool, c: look::Color, text: &str) {
        let size = f64::from(size);
        let runs = self.run(None, bold, false, text, size, c, 0);
        if runs.is_empty() {
            return;
        }
        let ascent = |r: &Run| self.fonts[r.font].ascent * size;
        let top = y - runs.iter().map(ascent).fold(0.0, f64::max);
        // Laid out with Helvetica's widths: room for a wider font.
        let w = 2.0 * f64::from(chart::text_width(text, size as f32, false)) + size;
        self.shape(Shape::Block(fp::TextBlock {
            bounds: bounds((x, top, w, 2.0 * size)),
            runs,
            align: Align::Left,
            wrap: false,
        }));
    }

    /// Picture file `data` as a JPEG or PNG `fmstore::pdf` reads, any other
    /// converted to PNG; `None` when it is no picture.
    /// ponytail: a JPEG is judged by its header; its pixels are not decoded.
    fn file(&mut self, data: &[u8]) -> Option<File> {
        if let Some(f) = self.files.get(data) {
            return f.clone();
        }
        let png = |data: &[u8]| {
            let img = picture::decode(data)?;
            let mut out = std::io::Cursor::new(Vec::new());
            let img = if img.pixels().all(|p| p.0[3] == 255) {
                image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(img).to_rgb8())
            } else {
                image::DynamicImage::ImageRgba8(img)
            };
            img.write_to(&mut out, image::ImageFormat::Png).ok()?;
            Some(out.into_inner())
        };
        let own: File = data.into();
        // (A CMYK JPEG's inks may be stored inverted: as its RGB pixels.)
        let kept = match fp::image::jpeg_info(data) {
            Some((_, _, parts)) => matches!(parts, 1 | 3),
            None => fp::image::decode_png(data).is_some(),
        };
        let file = if kept {
            Some(own.clone())
        } else {
            png(data).map(File::from)
        };
        self.files.insert(own, file.clone());
        file
    }

    /// A graphic object's picture, as large as `r` allows
    /// ([`Shape::Picture`]).
    fn image(&mut self, data: &[u8], r: Rect) {
        if let Some(data) = self.file(data) {
            let bounds = bounds(r);
            self.shape(Shape::Picture { bounds, data });
        }
    }

    /// What a field with value list `list` shows for the values stored on
    /// `record`, when the list shows its second field.
    fn labels(
        &mut self,
        ctx: &Ctx,
        list: u32,
        record: Option<usize>,
    ) -> Option<Cow<'_, BTreeMap<String, String>>> {
        let at = record.map(|r| (ctx.to(), r));
        let at = ctx.db.value_list_record(list, at);
        let read = || ctx.db.value_list_texts(list, at);
        if at.is_some() {
            return read().map(Cow::Owned);
        }
        let labels = self.labels.entry(list).or_insert_with(read);
        labels.as_ref().map(Cow::Borrowed)
    }

    /// What a container field holds, as on screen: its picture at 1 point
    /// per pixel, centred inside the border and reduced to fit (PRN-02
    /// §2.8.2, whose 126 × 94 points are taken as a 128 × 96 field less a
    /// border of 1), else an icon and its file's name.
    // ponytail: the field's graphic format (`Format::graphic`: enlarge,
    // crop, alignment) is not decoded in the specs, nor used on screen.
    fn container(&mut self, ctx: &Ctx, lk: &Look, r: Rect, c: &calc::value::Container) {
        let (x, y, w, h) = r;
        let file = if c.data.is_empty() && !c.path.is_empty() {
            match self.references.get(&c.path) {
                Some(f) => f.clone(),
                None => {
                    let read = ctx.print.references.and_then(|read| read(&c.path));
                    let f = read.and_then(|b| self.file(&b));
                    self.references.insert(c.path.clone(), f.clone());
                    f
                }
            }
        } else {
            self.file(c.picture())
        };
        if let Some(data) = file {
            let [t, ri, b, le] = lk.insets().map(f64::from);
            let inside = (x + le, y + t, (w - le - ri).max(0.0), (h - t - b).max(0.0));
            if inside.2 <= 0.0 || inside.3 <= 0.0 {
                return;
            }
            // 🔸 (A larger picture is not in the specs.)
            let (pw, ph) = fp::image::jpeg_info(&data).map_or_else(
                || fp::image::png_size(&data).unwrap_or_default(),
                |(w, h, _)| (w, h),
            );
            let fits = f64::from(pw) <= inside.2 && f64::from(ph) <= inside.3;
            let bounds = bounds(inside);
            return self.shape(if fits {
                Shape::Image { bounds, data }
            } else {
                Shape::Picture { bounds, data }
            });
        }
        // The screen's icon, a page with a folded corner (its font is not in
        // every build of this crate).
        let ([ix, iy, side], n) = file_places(w, h, f64::from(lk.font_size));
        let at = |(px, py): (f64, f64)| (x + ix + px * side, y + iy + py * side);
        let stroke = Stroke {
            width: side / 16.0,
            rgb: [90.0 / 255.0; 3],
        };
        let page = [
            (0.2, 0.05),
            (0.6, 0.05),
            (0.8, 0.25),
            (0.8, 0.95),
            (0.2, 0.95),
        ];
        self.poly(&page.map(at), true, None, Some(stroke));
        for y in [0.45, 0.6, 0.75] {
            self.poly(&[(0.32, y), (0.68, y)].map(at), false, None, Some(stroke));
        }
        let name = if c.path.is_empty() {
            &c.name
        } else {
            fmp12::containers::ref_name(&c.path)
        };
        self.text_wrapped(lk, (x + n.0, y + n.1, n.2, n.3), name, Wrap::Field);
    }

    /// A shadow or gradient of the box `r`, made once per look and size.
    /// ponytail: one pixel per point in PDFs, a sharp shadow's corners are
    /// coarse.
    fn raster(
        &mut self,
        r: Rect,
        what: &dyn std::fmt::Debug,
        make: impl FnOnce(f32) -> Option<raster::Raster>,
    ) {
        // (A raster has 2048 pixels a side at most.)
        let dots = self.dots.min(1800.0 / r.2.max(r.3) as f32).max(1.0);
        let key = format!("{what:?} {:?}", (r.2, r.3, dots));
        let made = self.rasters.entry(key).or_insert_with(|| {
            let m = make(dots)?;
            let (x, y, w, h) = m.rect;
            let img = image::RgbaImage::from_raw(m.size[0] as u32, m.size[1] as u32, m.rgba)?;
            let mut png = std::io::Cursor::new(Vec::new());
            img.write_to(&mut png, image::ImageFormat::Png).ok()?;
            let at = (f64::from(x), f64::from(y), f64::from(w), f64::from(h));
            Some((at, png.into_inner().into()))
        });
        if let Some(((x, y, w, h), data)) = made {
            let bounds = bounds((r.0 + *x, r.1 + *y, *w, *h));
            let data = data.clone();
            self.shape(if dots > 1.0 {
                Shape::Picture { bounds, data }
            } else {
                Shape::Image { bounds, data }
            });
        }
    }

    /// The chart's shapes (in page coordinates).
    fn chart(&mut self, shapes: &[chart::Shape]) {
        for s in shapes {
            match s {
                chart::Shape::Rect {
                    x,
                    y,
                    w,
                    h,
                    fill,
                    stroke,
                    width,
                    radius,
                } => self.shape(Shape::Path {
                    bounds: bounds((*x, *y, *w, *h)),
                    geometry: Geometry::Rect { radius: *radius },
                    fill: (fill[3] > 0.0).then(|| rgb(*fill)),
                    stroke: stroke.map(|c| Stroke {
                        width: *width,
                        rgb: rgb(c),
                    }),
                    dash: Dash::Solid,
                }),
                chart::Shape::Line { a, b, width, color } => self.line(*a, *b, *width, *color),
                chart::Shape::Polygon { points, fill } => {
                    self.poly(points, true, Some(rgb(*fill)), None)
                }
                chart::Shape::Circle { c, r, fill, stroke } => self.shape(Shape::Path {
                    bounds: bounds((c.0 - r, c.1 - r, 2.0 * r, 2.0 * r)),
                    geometry: Geometry::Ellipse,
                    fill: Some(rgb(*fill)),
                    stroke: Some(Stroke {
                        width: 1.0,
                        rgb: rgb(*stroke),
                    }),
                    dash: Dash::Solid,
                }),
                chart::Shape::Text {
                    x,
                    y,
                    angle,
                    size,
                    bold,
                    color,
                    text,
                } => {
                    let from = self.shape_count();
                    self.chart_text(*x, *y, *size, *bold, *color, text);
                    let tenths = (f64::from(*angle) * 10.0).round() as u64;
                    if tenths > 0 {
                        let about = bounds((*x - 1.0, *y - 1.0, 2.0, 2.0));
                        self.turn_since(from, about, tenths);
                    }
                }
            }
        }
    }

    /// The PDF file (PRN-02), appended to `existing` when given.
    fn finish(
        self,
        paper: &Paper,
        opts: &fp::PdfOptions,
        existing: Option<&[u8]>,
    ) -> Result<Vec<u8>, String> {
        let fonts: Vec<fp::Font> = self
            .fonts
            .iter()
            .map(|f| fp::Font {
                name: &f.name,
                family: &f.family,
                data: &f.data,
            })
            .collect();
        let setup = fmstore::paginate::PageSetup {
            width: paper.width,
            height: paper.height,
            // PRN-02 §2.3: the pages are clipped to the printable area.
            printable: Some(PdfBounds {
                top: paper.margins[0],
                left: paper.margins[3],
                bottom: paper.height - paper.margins[2],
                right: paper.right(),
            }),
            ..Default::default()
        };
        fp::save_drawn_pdf(&self.pages, &setup, &fonts, opts, existing).map_err(str::to_string)
    }
}

fn align(a: u8) -> Align {
    match a {
        1 => Align::Center,
        2 => Align::Right,
        _ => Align::Left,
    }
}

/// An object's box: outer shadow, fill or gradient, inner shadow, borders
/// (inside the bounds, LAY-08 §2.6). An oval has one border, the first
/// side drawn.
fn paint_shape(out: &mut Out, lk: &Look, r: Rect, oval: bool) {
    if lk.unboxed {
        if lk.background.is_some() {
            let [t, ri, b, le] = lk.insets().map(f64::from);
            let fill = Look {
                background: lk.background,
                ..Look::default()
            };
            let inner = (r.0 + le, r.1 + t, r.2 - le - ri, r.3 - t - b);
            paint_shape(out, &fill, inner, false);
        }
        return;
    }
    let fx = &lk.fx;
    let shape = |(_, _, w, h): Rect, less: f32| raster::Shape {
        size: (w as f32, h as f32),
        radii: lk.radii.map(|v| (v - less).max(0.0)),
        oval,
    };
    let geometry = if oval {
        Geometry::Ellipse
    } else if lk.radii.iter().any(|r| *r > 0.0) {
        Geometry::Round(lk.radii.map(f64::from))
    } else {
        Geometry::Rect { radius: 0.0 }
    };
    let path = |fill: Option<look::Color>, stroke: Option<(f32, look::Color)>| Shape::Path {
        bounds: bounds(r),
        geometry,
        fill: fill.map(rgb),
        stroke: stroke.map(|s| Stroke {
            width: f64::from(s.0),
            rgb: rgb(s.1),
        }),
        dash: Dash::Solid,
    };
    if let Some(s) = &fx.shadows[0] {
        let b = shape(r, 0.0);
        out.raster(r, &(s, b), |k| raster::shadow(s, &b, k));
    }
    let even = if oval {
        lk.borders.iter().find(|s| look::drawn(s)).copied()
    } else {
        lk.even_border()
    };
    // The border over what the fill's plain shape cannot draw, or not
    // with the same opacity.
    let clear = |c: look::Color| c[3] < 1.0;
    let apart = fx.gradient.is_some()
        || fx.shadows[1].is_some()
        || lk.background.is_some_and(clear)
        || even.is_some_and(|s| clear(s.1));
    let first = even.filter(|_| !apart);
    if lk.background.is_some() || first.is_some() {
        let opaque = [0.0, 0.0, 0.0, 1.0];
        out.faded(lk.background.unwrap_or(opaque), |out| {
            out.shape(path(lk.background, first));
        });
    }
    if let Some(g) = &fx.gradient {
        let b = shape(r, 0.0);
        out.raster(r, &(g, b), |k| raster::gradient(g, &b, k));
    }
    if let Some(s) = &fx.shadows[1] {
        let [t, ri, b, le] = lk.borders.map(|s| f64::from(s.0));
        let inner = (r.0 + le, r.1 + t, r.2 - le - ri, r.3 - t - b);
        let b = shape(inner, t.min(ri).min(b).min(le) as f32);
        out.raster(inner, &(s, b), |k| raster::shadow(s, &b, k));
    }
    if let Some(s) = even {
        if apart {
            out.faded(s.1, |out| out.shape(path(None, even)));
        }
    } else if !oval {
        paint_sides(out, r, lk.radii, lk.borders, fx.lines);
        let [t, ri, b, le] = lk.borders.map(|s| f64::from(s.0));
        let inner = (r.0 + le, r.1 + t, r.2 - le - ri, r.3 - t - b);
        paint_sides(out, inner, lk.radii, lk.inner_borders, [5; 4]);
    }
}

fn dash_of(style: i64) -> Dash {
    match style {
        look::DASHED => Dash::Dashed,
        look::DOTTED => Dash::Dotted,
        _ => Dash::Solid,
    }
}

/// Each side of the box `r` drawn alone, in its border style.
/// ponytail: a dashed side with rounded corners is drawn solid.
fn paint_sides(
    out: &mut Out,
    r: Rect,
    radii: [f32; 4],
    sides: [(f32, look::Color); 4],
    lines: [i64; 4],
) {
    for (i, s) in sides.iter().enumerate().filter(|(_, s)| look::drawn(s)) {
        let w = f64::from(s.0);
        let stroke = |width| Stroke {
            width,
            rgb: rgb(s.1),
        };
        let at = |inset| look::side_path(r, radii.map(f64::from), i, inset);
        let double = lines[i] == look::DOUBLE && w >= 3.0;
        let paths = if double {
            vec![(at(w / 6.0), w / 3.0), (at(w * 5.0 / 6.0), w / 3.0)]
        } else {
            vec![(at(w / 2.0), w)]
        };
        for (pts, w) in paths {
            let &[(x0, y0), (x1, y1)] = pts.as_slice() else {
                out.faded(s.1, |out| out.poly(&pts, false, None, Some(stroke(w))));
                continue;
            };
            // A line is drawn half its width longer at each end (PRN-02
            // §2.8.3).
            let (x, y) = (x0.min(x1), y0.min(y1));
            let (dx, dy) = ((x1 - x0).abs(), (y1 - y0).abs());
            let less = |d: f64| if d > w { w / 2.0 } else { 0.0 };
            let (lx, ly) = (less(dx), less(dy));
            let line = Shape::Path {
                bounds: bounds((x + lx, y + ly, dx - 2.0 * lx, dy - 2.0 * ly)),
                geometry: Geometry::Line,
                fill: None,
                stroke: Some(stroke(w)),
                dash: dash_of(lines[i]),
            };
            out.faded(s.1, |out| out.shape(line));
        }
    }
}

/// LAY-08 v1.2 §2.7: a checkbox set (circles for a radio set) of
/// `items` in `r`, their texts and whether they are marked, laid out by
/// [`set_cells`]. What passes the right edge is cut: a box that does not
/// fit is left out, a text loses the characters that do not fit.
fn paint_set(out: &mut Out, lk: &Look, r: Rect, radio: bool, items: &[(String, bool)]) {
    let (x0, y0, w, h) = r;
    let size = f64::from(lk.font_size.max(4.0));
    let it = SetItem::new(size, out.empty_line(lk, size), lk.item, lk.insets());
    let tw = |s: &str| f64::from(chart::text_width(s, size as f32, lk.bold));
    let widths: Vec<f64> = items.iter().map(|i| tw(&i.0)).collect();
    let mut plain = lk.clone();
    plain.background = None;
    plain.borders = [(0.0, [0.0; 4]); 4];
    plain.padding = [0.0; 4];
    plain.align = 0;
    plain.valign = 1;
    let (inset, side) = it.drawn(size);
    let ink = Some(Stroke {
        width: 1.0,
        rgb: rgb(lk.color),
    });
    for (i, x, y) in set_cells(w, h, &it, &widths) {
        let (v, on) = &items[i];
        let (bx, by) = (x0 + x + inset, y0 + y + (it.pitch - side) / 2.0);
        if x + inset + side <= w {
            out.shape(Shape::Path {
                bounds: bounds((bx, by, side, side)),
                geometry: if radio {
                    Geometry::Ellipse
                } else {
                    Geometry::Rect { radius: 0.0 }
                },
                fill: None,
                stroke: ink,
                dash: Dash::Solid,
            });
            if *on {
                let q = side / 4.0;
                if radio {
                    out.shape(Shape::Path {
                        bounds: bounds((bx + q, by + q, side - 2.0 * q, side - 2.0 * q)),
                        geometry: Geometry::Ellipse,
                        fill: Some(rgb(lk.color)),
                        stroke: None,
                        dash: Dash::Solid,
                    });
                } else {
                    let pts = [
                        (bx + q * 0.8, by + side / 2.0),
                        (bx + side * 0.42, by + side - q),
                        (bx + side - q * 0.8, by + q),
                    ];
                    out.poly(&pts, false, None, ink);
                }
            }
        }
        let tx = x + it.text;
        let room = w - tx;
        if room <= 0.0 {
            continue;
        }
        // ponytail: the cut is per character, not per pixel.
        let mut shown = String::new();
        for c in v.chars() {
            shown.push(c);
            if tw(&shown) > room {
                shown.pop();
                break;
            }
        }
        out.text(&plain, (x0 + tx, y0 + y, room, it.pitch), &shown);
    }
}

fn paint_box(out: &mut Out, lk: &Look, r: Rect) {
    paint_shape(out, lk, r, false);
}

/// Paints a text object's text with its style runs and paragraph
/// alignment (FORMAT.md §10), each piece of stored text passed through
/// `f` (merge fields resolved): pieces keep their font, size, colour,
/// bold, italic, underline and strikethrough.
fn paint_styled(out: &mut Out, lk: &Look, r: Rect, o: &LayoutObject, f: impl Fn(&str) -> String) {
    let text = o.text.as_deref().unwrap_or("");
    // LAY-09 v1.7 §2.5 (P09): bits 02 and 08 wrap; without a stored 7.1,
    // one line per paragraph as before. A button's label always wraps.
    let wrap = match o.wraps() {
        Some(true) => Wrap::Object,
        _ if matches!(o.kind, 10 | 14) => Wrap::Field,
        _ if o.kind == 2 && !o.live_text() => Wrap::Typed,
        _ => Wrap::No,
    };
    paint_runs(
        out,
        lk,
        r,
        text,
        (&o.char_runs(), &o.paragraph_aligns()),
        wrap,
        f,
    );
}

/// [`paint_styled`] for `text` with character runs and paragraph
/// alignments `runs` (a text object's, or a styled field value's, APP-11).
fn paint_runs(
    out: &mut Out,
    lk: &Look,
    r: Rect,
    text: &str,
    (runs, aligns): (&[(usize, fmp12::layouts::CharStyle)], &[u8]),
    wrap: Wrap,
    f: impl Fn(&str) -> String,
) {
    use fmp12::layouts::{CharStyle, face};
    if runs.is_empty() && aligns.iter().all(|a| *a == 0) && lk.faces == 0 {
        return out.text_wrapped(lk, r, &fmp12::layouts::filled(text, f), wrap);
    }
    let size_of = |s: &CharStyle| f64::from(s.size.map_or(lk.font_size, f32::from).max(4.0));
    let face_of = |s: &CharStyle| {
        s.faces(
            lk.faces
                | if lk.bold { face::BOLD } else { 0 }
                | if lk.italic { face::ITALIC } else { 0 },
        )
    };
    let family_of = |s: &CharStyle| {
        s.font
            .and_then(|id| look::family(&lk.fonts, &lk.font_faces, id as i64))
            .or_else(|| lk.family.clone())
    };
    let lines = fmp12::layouts::filled_lines(text, runs, f)
        .iter()
        .map(|&(i, ref line)| {
            let size = line
                .iter()
                .map(|p| size_of(&p.1))
                .fold(f64::from(lk.font_size.max(4.0)), f64::max);
            let a = match aligns.get(i).copied().unwrap_or(0) {
                0 => lk.align,
                2 => 1,
                3 => 2,
                _ => 0,
            };
            let runs = line
                .iter()
                .filter(|p| !p.0.is_empty())
                .flat_map(|(s, st)| {
                    let fc = face_of(st);
                    let color = st
                        .color
                        .map_or(lk.color, |[r, g, b, _]| look::rgb([r, g, b]));
                    let mark = match st.over & face::HIGHLIGHT {
                        0 => lk.fx.highlight,
                        _ => look::YELLOW,
                    };
                    let mut runs = out.run(
                        family_of(st).as_deref(),
                        fc & face::BOLD != 0,
                        fc & face::ITALIC != 0,
                        &look::cased(s, fc),
                        size_of(st),
                        color,
                        fc,
                    );
                    runs.iter_mut().for_each(|r| r.highlight = rgb(mark));
                    runs
                })
                .collect();
            (runs, align(a), size)
        })
        .collect();
    out.lines(lk, r, lines, wrap);
}

/// Renders found set `found` (sorted by `sort`) on layout `layout_id` to
/// PDF with `fmstore::pdf` (PRN-02), drawing the layout's `charts` too,
/// appended to the PDF `existing` when given (Save Records as PDF's
/// « Append to existing PDF »). Returns the PDF bytes and the page count.
///
/// Text is drawn in the installed fonts the layout asks for
/// ([`fonts::find`]), embedded as subsets; without one (the web build)
/// in egui's bundled font ([`fonts::fallback`]).
pub fn pdf(
    db: &Database,
    charts: &Charts,
    layout_id: u32,
    found: &[usize],
    sort: &[SortedBy],
    paper: &Paper,
    existing: Option<&[u8]>,
) -> Result<(Vec<u8>, usize), String> {
    pdf_from(
        db,
        charts,
        layout_id,
        found,
        sort,
        paper,
        existing,
        &PrintOptions::default(),
    )
}

/// How a blank record's fields are drawn (PRN-02 v1.2 §2.1a; PRN-01 v1.9
/// §2.8's *telles quelles*, *encadrées*, *soulignées*, *avec espace texte
/// réservé*).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Appearance {
    /// As on the layout (the default).
    #[default]
    AsFormatted,
    /// A plain box: white fill, thin dark border.
    Boxes,
    /// Only a line under the field; no fill, no border.
    Underlines,
    /// As formatted, each empty field showing its placeholder text in
    /// light grey (PRN-02 v1.6 §2.1a, F30).
    Placeholder,
}

/// Reads the picture of a container stored by reference, given its paths
/// (`script::files::reference_picture`); `None`: it cannot be read.
pub type References = dyn Fn(&str) -> Option<Vec<u8>>;

/// FileMaker's own print options (PRN-01 v1.9 §2.8, PRN-02 v1.2 §2.1a).
#[derive(Clone, Copy)]
pub struct PrintOptions<'a> {
    /// « Numéroter les pages à partir de : » (1).
    pub first_page: usize,
    /// The fields' look; meant for a blank record.
    pub appearance: Appearance,
    /// A blank record (PRN-02 §2.1a): every field is empty, a global field
    /// or a calculation too.
    pub blank: bool,
    /// « Enregistrement courant »: this record of the found set is placed
    /// alone, with no sub-summary; the totals still cover the found set
    /// (PRT-D2 R9).
    pub only: Option<usize>,
    /// PRN-02 v1.5 §2.1b: only the pages *From* to *To* (1-based
    /// positions in the output); `None`: all.
    pub pages: Option<(usize, usize)>,
    /// Without it, those containers show an icon and a name.
    pub references: Option<&'a References>,
    /// The program's own words (`<No Access>`) in its language.
    pub tr: fn(&'static str) -> &'static str,
    /// Table view's columns and rows, printed in place of the file's own
    /// layout, whose access to records still applies. A cell shows its value
    /// in one style.
    pub table: Option<&'a Layout>,
}

impl Default for PrintOptions<'_> {
    fn default() -> Self {
        Self {
            first_page: 1,
            appearance: Appearance::AsFormatted,
            blank: false,
            only: None,
            pages: None,
            references: None,
            tr: |s| s,
            table: None,
        }
    }
}

/// The thin dark line of [`Appearance::Boxes`] and [`Appearance::Underlines`].
const BLANK_LINE: (f32, look::Color) = (0.5, [0.2, 0.2, 0.2, 1.0]);

/// [`pdf`] with `opts`: the pages numbered on from page 1 are numbered on
/// from `opts.first_page` (a number restarted by « N° de page initial
/// après chaque occurrence » stays as it is); field objects drawn as
/// `opts.appearance` says.
#[allow(clippy::too_many_arguments)]
pub fn pdf_from(
    db: &Database,
    charts: &Charts,
    layout_id: u32,
    found: &[usize],
    sort: &[SortedBy],
    paper: &Paper,
    existing: Option<&[u8]>,
    print: &PrintOptions,
) -> Result<(Vec<u8>, usize), String> {
    let (out, opts, n) = drawn(db, charts, layout_id, found, sort, paper, print)?;
    Ok((out.finish(paper, &opts, existing)?, n))
}

/// [`pdf`]'s pages as drawn, before writing.
fn drawn(
    db: &Database,
    charts: &Charts,
    layout_id: u32,
    found: &[usize],
    sort: &[SortedBy],
    paper: &Paper,
    print: &PrintOptions,
) -> Result<(Out, fp::PdfOptions, usize), String> {
    let own = db.layouts.iter().find(|l| l.id == layout_id);
    let layout = (print.table.or(own)).ok_or_else(|| format!("no layout {layout_id}"))?;
    // A layout that gives no access to records prints none of their values.
    let through;
    let db = if db.layout_records(layout_id) == fmp12::security::NO_ACCESS {
        let mut d = db.clone();
        d.access.layout = Some(layout_id);
        through = d;
        &through
    } else {
        db
    };
    let mut pages = paginate_as(db, layout, found, sort, paper, print);
    for (i, p) in pages.iter_mut().enumerate() {
        if p.number != i + 1 {
            break;
        }
        p.number = i + print.first_page.max(1);
    }
    // ponytail: with both a range and *NumberFrom* (🔸 PRN-02 §2.1a), a
    // page keeps the number it has in the whole output.
    if let Some((from, to)) = print.pages {
        pages = pages
            .into_iter()
            .enumerate()
            .filter(|(i, _)| (from..=to).contains(&(i + 1)))
            .map(|(_, p)| p)
            .collect();
        if pages.is_empty() {
            return Err(format!("no page between {from} and {to}"));
        }
    }
    let sums = engine::Summaries::default();
    let theme = fmp12::theme::of_layout(&db.themes, layout);
    let ctx = Ctx {
        db,
        layout,
        theme: theme.as_deref(),
        found,
        sort,
        sums: &sums,
        row: None,
        print,
        slid: None,
    };
    let looks = ctx.looks();
    let mut out = Out::default();
    for page in &pages {
        draw_page(
            &mut out,
            &ctx,
            &looks,
            charts,
            page,
            Some(pages.len()),
            paper,
        );
    }
    let t = db.table_of(layout_to(layout)).map_or(0, |t| t.id);
    let opts = fp::PdfOptions {
        date: pdf_date_in(db, t, layout_to(layout)),
        ..Default::default()
    };
    Ok((out, opts, pages.len()))
}

/// Preview's page: `page` of [`paginate`]'s, drawn in `out` as [`pdf_from`]
/// prints it, but for its page count, known only while printing. The text
/// lines the PDF leaves out are gone. `out` keeps its fonts, shadows and
/// gradients from page to page, and `sums` the summaries; `db` says already
/// through which layout its records are seen.
#[allow(clippy::too_many_arguments)]
pub fn preview(
    out: &mut Out,
    db: &Database,
    layout: &Layout,
    (found, sort): (&[usize], &[SortedBy]),
    sums: &engine::Summaries,
    page: &Page,
    paper: &Paper,
    print: &PrintOptions,
) {
    *out = Out {
        fonts: std::mem::take(&mut out.fonts),
        keys: std::mem::take(&mut out.keys),
        rasters: std::mem::take(&mut out.rasters),
        dots: out.dots,
        ..Out::default()
    };
    let theme = fmp12::theme::of_layout(&db.themes, layout);
    let ctx = Ctx {
        db,
        layout,
        theme: theme.as_deref(),
        found,
        sort,
        sums,
        row: None,
        print,
        slid: None,
    };
    draw_page(out, &ctx, &ctx.looks(), &Charts::new(), page, None, paper);
    fn prune(shapes: &mut Vec<Shape>, lines: &Range<f64>) {
        shapes.retain_mut(|s| {
            if let Shape::Rotated { shapes, .. } = s {
                prune(shapes, lines);
            }
            !matches!(s, Shape::Block(b) if !fp::shown(b.bounds.top, lines))
        });
    }
    for g in out.pages.iter_mut().flat_map(|p| &mut p.groups) {
        let lines = g.lines();
        prune(&mut g.shapes, &lines);
    }
}

/// Draws `page` as `out`'s next one; `count`: the pages printed with it.
fn draw_page(
    out: &mut Out,
    ctx: &Ctx,
    looks: &[Look],
    charts: &Charts,
    page: &Page,
    count: Option<usize>,
    paper: &Paper,
) {
    // `{{NuméroPage}}`: the number printed on the page.
    calc::functions::set_page(page.number, count);
    out.page(paper);
    for band in &page.bands {
        draw_band(out, ctx, looks, Some(charts), band, paper);
    }
    calc::functions::set_page(0, None);
}

/// Draws `band` on `out`'s current page. `charts` `None`: charts left out.
fn draw_band(
    out: &mut Out,
    ctx: &Ctx,
    looks: &[Look],
    charts: Option<&Charts>,
    band: &Band,
    paper: &Paper,
) {
    let (db, whole, found) = (ctx.db, ctx.layout, ctx.found);
    let [mt, _, _, ml] = paper.margins;
    let group = &found[band.group.clone()];
    let slid = slide::slid(out, ctx, looks, (band.part, band.record, group));
    let layout = slid.as_ref().map_or(whole, |s| &s.layout);
    let ctx = &Ctx {
        layout,
        slid: slid.as_ref(),
        ..*ctx
    };
    let p = &layout.parts[band.part];
    let body = p.kind == part::BODY;
    // PRN-01 v1.6 §2.7 (PR13): a cut band draws the whole part
    // moved up by `from`, in a group clipped to the piece (its
    // shapes from the group's top).
    // LAY-11 §2.2: in columns, likewise clipped to its column: a body, and
    // down first every part but the headers and footers.
    let ends = [
        part::TITLE_HEADER,
        part::HEADER,
        part::FOOTER,
        part::TITLE_FOOTER,
    ];
    let down = layout.options & fmstore::labels::F1_VERTICAL != 0;
    let cell = cell_width(layout, paper).filter(|_| body || (down && !ends.contains(&p.kind)));
    let grouped = band.cut(p) || cell.is_some();
    let ox = cell.map_or(0.0, |w| ml + band.column as f64 * w);
    let oy = if grouped { mt + band.y } else { 0.0 };
    let ml = if cell.is_some() { 0.0 } else { ml };
    if grouped {
        let width = cell.unwrap_or(f64::MAX).min(paper.right() - ox);
        out.group(bounds((ox, oy, width.max(0.0), band.clip)));
        if let Some(g) = out.pages.last_mut().and_then(|p| p.groups.last_mut()) {
            g.starts = band.from == 0.0;
            g.cut = (band.clip > band.height).then_some(oy + band.height);
        }
    }
    let dy = mt + band.y - p.top - band.from - oy;
    let mut plook = resolve(ctx.theme, &ObjectStyle::parse(&p.style_raw));
    // 🔸 Not the borders that would cover all of it (the specs have none).
    let [t, _, b, _] = plook.insets();
    if f64::from(t + b) >= p.height {
        (plook.borders, plook.inner_borders) = Default::default();
    }
    // The whole part, cut by the band's clip like a box (PR13).
    let area = (ml, p.top + dy, layout.width.max(1.0), p.height);
    paint_box(out, &plook, area);
    let here = |o: &LayoutObject| {
        let b = layout.absolute(o);
        band.meets(p, b.top, b.bottom) && !ctx.skipped(o)
    };
    // Objects are stored front to back: paint them in reverse.
    for (o, lk) in layout.objects.iter().zip(looks).rev() {
        // With its chart or rows.
        if !here(o)
            || o.options & HIDE_WHEN_PRINTING != 0
            || objects::hidden_within(db, &layout.objects, o, ctx.at(band.record))
            || ctx.slid.is_some_and(|s| s.gone.contains(&o.id))
        {
            continue;
        }
        let b = layout.absolute(o);
        let r = (ml + b.left, b.top + dy, b.right - b.left, b.bottom - b.top);
        let ours = charts.and_then(|m| m.get(&(layout.id, o.id)));
        if let Some(c) = ours.or(o.chart.as_deref()) {
            // PRN-01 v1.7 (PR16): at its place and scale, cut by the
            // band's clip like a box.
            if charts.is_some() {
                let to = layout_to(layout);
                let set = engine::FoundSet {
                    table: db.table_of(to).map_or(0, |t| t.id),
                    records: found,
                    sort: ctx.sort,
                };
                let at = Some(band.group.clone());
                let place = chart::Place::of(db, Some(p), set, band.record, at);
                let d = chart::data(db, c, to, set, band.record, &place);
                out.chart(&chart::shapes(c, &d, r));
            }
            continue;
        }
        turned(out, o, r, |out, r| {
            draw(out, ctx, o, lk, r, band.record, group, p.kind);
            if o.kind == 9 {
                out.portals.push((ox + r.0, oy + r.1, r.2, r.3));
                portal(out, ctx, o, looks, r, band.record);
            }
        });
    }
    if grouped {
        out.group(bounds((0.0, 0.0, paper.right(), paper.height)));
    }
}

/// LAY-06 v1.7 §2.5: `draw`s object `o`, at `r` once rotated, in its
/// unrotated rectangle, then turns it about the centre (a transform matrix).
fn turned(out: &mut Out, o: &LayoutObject, r: Rect, draw: impl FnOnce(&mut Out, Rect)) {
    let tenths = fmstore::themes::style_rotation(&o.style_raw);
    let from = out.shape_count();
    let ur = bounds(r).unrotated(tenths);
    let fr = (ur.left, ur.top, ur.right - ur.left, ur.bottom - ur.top);
    draw(out, fr);
    // An object turns by quarters only (LAY-06 v1.7).
    if !tenths.is_multiple_of(3600) && tenths.is_multiple_of(900) {
        out.turn_since(from, bounds(r), tenths);
    }
}

/// PRN-01 v1.7 (PR14): the text lines (top, bottom), from the part's top,
/// of layout part `part` showing `record`, laid out as [`pdf`] draws them
/// (without the room that spacing adds), less those a field's text box hides;
/// charts left out. `out` keeps fonts and pictures from call to call.
/// FileMaker Pro 26.0.1 cuts one point above such a line, even one that starts
/// right at the limit, and takes an empty field as one line.
fn text_lines(
    out: &mut Out,
    ctx: &Ctx,
    looks: &[Look],
    paper: &Paper,
    (part, record, group): (usize, Option<usize>, Range<usize>),
) -> Vec<(f64, f64)> {
    let Some(p) = ctx.layout.parts.get(part) else {
        return Vec::new();
    };
    let band = Band {
        part,
        y: 0.0,
        from: 0.0,
        height: p.height,
        clip: p.height,
        column: 0,
        record,
        group,
    };
    // The part alone at the page's top-left corner: shapes in part
    // coordinates.
    let flat = Paper {
        margins: [0.0; 4],
        ..*paper
    };
    out.pages.clear();
    out.page(&flat);
    out.boxes = true;
    draw_band(out, ctx, looks, None, &band, &flat);
    out.boxes = false;
    out.pages
        .iter()
        .flat_map(|pg| &pg.groups)
        .flat_map(|g| &g.shapes)
        .filter_map(|s| match s {
            Shape::Block(b) if b.bounds.bottom > b.bounds.top => {
                let size = b.runs.iter().map(|r| r.size).fold(0.0, f64::max);
                let high = (out.text_line(&b.runs)).map_or(size * fp::LEADING, |l| l.height());
                Some((b.bounds.top - 1.0, b.bounds.top + high))
            }
            _ => None,
        })
        .collect()
}

/// The local date and time, for a PDF's `/CreationDate`.
pub fn pdf_date(db: &Database) -> fp::PdfDate {
    pdf_date_in(db, 0, 0)
}

fn pdf_date_in(db: &Database, table: u32, to: u32) -> fp::PdfDate {
    let v = db.eval_source(
        "Let ( [ t = Get ( CurrentTimestamp ) ; u = Get ( CurrentTimeUTCMilliseconds ) ] ; \
         List ( Year ( t ) ; Month ( t ) ; Day ( t ) ; Hour ( t ) ; Minute ( t ) ; \
         Int ( Seconds ( t ) ) ; Round ( ( GetAsNumber ( t ) - u / 1000 ) / 60 ; 0 ) ) )",
        table,
        to,
        None,
    );
    let n: Vec<i32> = v
        .to_text()
        .split(['\r', '\n'])
        .filter_map(|x| x.trim().parse().ok())
        .collect();
    let [year, month, day, hour, minute, second, offset_minutes] = n[..] else {
        return fp::PdfDate::default();
    };
    let b = |x: i32| u8::try_from(x).unwrap_or(0);
    fp::PdfDate {
        year,
        month: b(month),
        day: b(day),
        hour: b(hour),
        minute: b(minute),
        second: b(second),
        offset_minutes,
    }
}

/// Charts by (layout id, object id) drawn instead of the layout's own
/// (`LayoutObject::chart`, read through `fmstore::charts`).
pub type Charts = std::collections::BTreeMap<(u32, u64), fmstore::charts::Chart>;

#[allow(clippy::too_many_arguments)]
fn draw(
    out: &mut Out,
    ctx: &Ctx,
    o: &LayoutObject,
    lk: &Look,
    r: Rect,
    record: Option<usize>,
    group: &[usize],
    kind: u64,
) {
    let wrap = ctx.wrap(o);
    // The box around all the repetitions, in the look the first one gives.
    let reps = ctx.repetitions(o);
    let o = reps.first().unwrap_or(o);
    let value = match ctx.object(o, record, group, kind) {
        Some(Err(no)) => {
            paint_box(out, lk, r);
            return out.text_wrapped(lk, r, no, wrap);
        }
        Some(Ok(v)) => v,
        None => None,
    };
    let lk = &*conditioned(ctx, o, lk, value.as_ref(), record);
    if o.kind == 4 {
        // §2.8.3: from corner to corner, in its style.
        if let Some(b) = lk.borders.iter().find(|s| look::drawn(s)) {
            out.shape(Shape::Path {
                bounds: bounds(r),
                geometry: Geometry::Line,
                fill: None,
                stroke: Some(Stroke {
                    width: f64::from(b.0),
                    rgb: rgb(b.1),
                }),
                dash: dash_of(lk.fx.lines[0]),
            });
        }
        return;
    }
    paint_shape(out, lk, r, o.kind == 7);
    if o.kind == fmp12::layouts::kind::TAB_CONTROL {
        return paint_tabs(out, ctx, o, lk, r);
    }
    if o.kind == fmp12::layouts::kind::SLIDE_CONTROL {
        return paint_dots(out, ctx, o, lk, r);
    }
    if reps.is_empty() {
        return content(
            out,
            ctx,
            o,
            lk,
            r,
            value.as_ref(),
            wrap,
            record,
            group,
            kind,
        );
    }
    let slid = ctx.slid.and_then(|s| s.repetitions.get(&o.id));
    let mut top = r.1;
    for (i, o) in reps.iter().enumerate() {
        let h = slid.map_or(r.3 / reps.len() as f64, |s| s[i]);
        let r = (r.0, top, r.2, h);
        top += h;
        if let Some(Ok(v)) = ctx.object(o, record, group, kind) {
            content(out, ctx, o, lk, r, v.as_ref(), wrap, record, group, kind);
        }
    }
}

/// The tabs of tab control `o`, with their names, as on screen (FileMaker Pro
/// 26 prints them), but those whose name the theme gives no place (`.text`).
/// (FileMaker's Classic theme has no `.tab`, and its tabs print.)
fn paint_tabs(out: &mut Out, ctx: &Ctx, o: &LayoutObject, lk: &Look, r: Rect) {
    let front = ctx.front(o);
    for (p, left, width) in objects::tabs(ctx.layout, o) {
        if !look::given(ctx.theme, &ObjectStyle::parse(&p.style_raw), theme::TEXT) {
            continue;
        }
        let gray = objects::tab_grays(front == Some(p.id)).map(|g| [f32::from(g) / 255.0; 3]);
        let [fill, edge, ink] = gray.map(|[r, g, b]| [r, g, b, 1.0]);
        let tab = (r.0 + left, r.1, width, objects::TAB_HEIGHT);
        let lk = Look {
            background: Some(fill),
            borders: [(1.0, edge); 4],
            color: ink,
            align: 1,
            valign: 1,
            font_size: lk.font_size,
            bold: lk.bold,
            italic: lk.italic,
            faces: lk.faces,
            family: lk.family.clone(),
            padding: [0.0; 4],
            ..Default::default()
        };
        paint_box(out, &lk, tab);
        let name = p.text.as_deref().unwrap_or_default();
        out.text_wrapped(&lk, tab, name, Wrap::No);
    }
}

/// The navigation dots of slide control `o`, as on screen (FileMaker Pro 26
/// prints them), unless the theme gives them no look.
fn paint_dots(out: &mut Out, ctx: &Ctx, o: &LayoutObject, lk: &Look, r: Rect) {
    let panels = fmp12::layouts::panels(ctx.layout, o.id);
    let shown = look::given(ctx.theme, &ObjectStyle::parse(&o.style_raw), theme::DOT);
    if !shown || o.flags & fmp12::layouts::slide::NO_DOTS != 0 || panels.len() < 2 {
        return;
    }
    let front = ctx.front(o);
    let size = f64::from(lk.dot.clamp(2.0, 40.0));
    let places = objects::dots(r.2, r.3, size, panels.len());
    for ((x, y), p) in places.zip(panels) {
        let gray = f32::from(objects::dot_gray(front == Some(p))) / 255.0;
        let corner = (r.0 + x - size / 2.0, r.1 + y - size / 2.0);
        out.shape(Shape::Path {
            bounds: bounds((corner.0, corner.1, size, size)),
            geometry: Geometry::Ellipse,
            fill: Some(rgb([gray, gray, gray, 1.0])),
            stroke: None,
            dash: Dash::Solid,
        });
    }
}

/// What [`draw`] draws in object `o`'s box: `value` in a field.
#[allow(clippy::too_many_arguments)]
fn content(
    out: &mut Out,
    ctx: &Ctx,
    o: &LayoutObject,
    lk: &Look,
    r: Rect,
    value: Option<&calc::Value>,
    wrap: Wrap,
    record: Option<usize>,
    group: &[usize],
    kind: u64,
) {
    let oc = ctx.at(record);
    let (t, to) = (oc.table, oc.to);
    if let Some(id) = o.picture
        && let Some(p) = ctx.db.pictures.get(&id)
    {
        out.image(p.picture(), r);
    }
    if let Some(calc::Value::Container(c)) = value.filter(|v| !v.is_empty()) {
        return out.container(ctx, lk, r, c);
    }
    if o.kind == fmp12::layouts::kind::EXTERNAL && o.url.is_some() {
        // No browser engine here: a web viewer prints its box alone. Its
        // address may hold a key, which is not for who reads the page.
        return;
    }
    if matches!(o.kind, 10 | 14)
        && let Some((i, data)) = svg::button_icon(o, &[&ctx.db.pictures])
    {
        let label = match &o.label {
            Some(l) => ctx.db.eval_tokens(l, t, to, record).to_text(),
            None => o.text.clone().unwrap_or_default(),
        };
        let f = |v: f64| v as f32;
        let (ir, lr) = svg::layout((f(r.0), f(r.1), f(r.2), f(r.3)), i.size as f32, i.position);
        // LAY-10: the SVG's outlines, the icon colour inside `fm_fill`.
        let paths = svg::icon_paths(data, rgb(lk.icon_color.unwrap_or(lk.color)));
        let d = |v: f32| f64::from(v);
        out.shape(Shape::Icon {
            bounds: bounds((d(ir[0]), d(ir[1]), d(ir[2]), d(ir[3]))),
            size: d(ir[2].min(ir[3])),
            paths,
        });
        if i.position != fmp12::layouts::icon_position::ICON_ONLY {
            let r = (d(lr[0]), d(lr[1]), d(lr[2]), d(lr[3]));
            out.text_wrapped(lk, r, &label, Wrap::Field);
        }
        return;
    }
    if matches!(o.display, 3 | 4)
        && o.field.is_some()
        && let Some(vl) = o.value_list
    {
        let checked = value.map(|v| ctx.text(v)).unwrap_or_default();
        let at = record.map(|r| (to, r));
        let at = ctx.db.value_list_record(vl, at);
        let values = ctx.db.value_list_shown(vl, at);
        let on: Vec<&str> = checked.split(['\r', '\n']).collect();
        let labels = out.labels(ctx, vl, record);
        let item = |v: String| {
            let marked = on.contains(&v.as_str());
            let shown = labels.as_ref().and_then(|l| l.get(&v).cloned());
            (shown.unwrap_or(v), marked)
        };
        let items: Vec<_> = values.into_iter().map(item).collect();
        return paint_set(out, lk, r, o.display == 4, &items);
    }
    if o.field.is_some() {
        let mut words = field_words(out, ctx, o, lk, value, record);
        // (An empty line takes room too: [`text_lines`].)
        if out.boxes && words.text.is_empty() && !ctx.holds_files(o) {
            words.text = " ".into();
        }
        return paint_words(out, r, &words, wrap);
    }
    let text = if let Some(l) = o.label.as_ref().filter(|_| matches!(o.kind, 10 | 14 | 18)) {
        ctx.db.eval_tokens(l, t, to, record).to_text()
    } else if o.text.is_some() {
        // LAY-09 v1.5 §2.5: placeholders are replaced only with the bit.
        if !o.live_text() {
            return paint_styled(out, lk, r, o, str::to_string);
        }
        let rank = Cell::new(0);
        return paint_styled(out, lk, r, o, |t| {
            ctx.merge(o, (t, &rank), record, group, kind)
        });
    } else {
        return;
    };
    out.text_wrapped(lk, r, &text, Wrap::Field);
}

/// Object `o`'s look for the `value` it shows on `record`: `lk`, or its
/// conditional formatting's.
fn conditioned<'a>(
    ctx: &Ctx,
    o: &LayoutObject,
    lk: &'a Look,
    value: Option<&calc::Value>,
    record: Option<usize>,
) -> Cow<'a, Look> {
    if o.conditions.is_empty() {
        return Cow::Borrowed(lk);
    }
    let text = || calc::Value::text(o.text.clone().unwrap_or_default());
    let shown = value.cloned().unwrap_or_else(text);
    let style = objects::conditional_style(ctx.db, o, &shown, ctx.at(record));
    Cow::Owned(ctx.look(o, &style))
}

/// What a field object shows, in the look it shows it, and its style runs.
struct Words<'a> {
    look: Cow<'a, Look>,
    text: String,
    styled: Option<engine::Styled>,
}

/// What field object `o`, no container nor set, shows for `value`.
fn field_words<'a>(
    out: &mut Out,
    ctx: &Ctx,
    o: &LayoutObject,
    lk: &'a Look,
    value: Option<&calc::Value>,
    record: Option<usize>,
) -> Words<'a> {
    let words = |look, text| Words {
        look,
        text,
        styled: None,
    };
    let coloured = |c| {
        let mut l = lk.clone();
        l.color = look::rgb(c);
        Cow::Owned(l)
    };
    let own = Cow::Borrowed(lk);
    if let Some(v) = value.filter(|v| !v.is_empty() && objects::concealed(o)) {
        return words(own, objects::bullets(&ctx.text(v)).into());
    }
    let stored = ctx.field_stored(o.field, record);
    // SCH-06 §2.3.1: a pop-up menu prints what its list shows for the value,
    // its second field too. A drop-down list prints the value itself.
    if let (2, Some(list), Some(v)) = (o.display, o.value_list, value) {
        let v = stored.map_or_else(|| Cow::Owned(ctx.text(v)), Cow::Borrowed);
        let labels = out.labels(ctx, list, record);
        if let Some(l) = labels.and_then(|l| l.get(v.as_ref()).cloned()) {
            return words(own, l);
        }
    }
    let text = match (value, &o.format) {
        (Some(v), Some(f)) => {
            match format::apply_stored(f, v, ctx.db.shown_type(o.field), stored, &ctx.db.locale) {
                Some((s, Some(c))) => return words(coloured(c), s),
                Some((s, None)) => s,
                None => ctx.text(v),
            }
        }
        (Some(v), None) => ctx.db.plain_text(v),
        (None, _) => String::new(),
    };
    // PRN-02 v1.6 §2.1a (F30): with placeholder text, an empty field shows
    // its placeholder, evaluated now, in the field's font and size, light
    // grey, whatever its Find-mode setting.
    if text.is_empty()
        && ctx.print.appearance == Appearance::Placeholder
        && let Some(ph) = &o.placeholder
    {
        let at = ctx.at(record);
        let s = ctx.db.eval_tokens(ph, at.table, at.to, record).to_text();
        return words(coloured([0xCC; 3]), s);
    }
    if ctx.print.table.is_some() {
        return words(own, text);
    }
    // APP-11: a styled value prints with its runs (shown as stored).
    let styled = ctx.field_styled(o.field, record).filter(|s| s.text == text);
    Words {
        styled,
        ..words(own, text)
    }
}

fn paint_words(out: &mut Out, r: Rect, w: &Words, wrap: Wrap) {
    let Some(s) = &w.styled else {
        return out.text_wrapped(&w.look, r, &w.text, wrap);
    };
    let runs = fmp12::layouts::value_char_runs(s);
    let aligns = fmp12::layouts::value_paragraph_aligns(s);
    let runs = (&runs[..], &aligns[..]);
    paint_runs(out, &w.look, r, &w.text, runs, wrap, str::to_string);
}

/// What `f` says of the words that field object `o` shows as [`draw`]
/// prints it; `None` when it shows none (not a field, a container, 🔸 a
/// checkbox or radio button set).
fn with_words<T>(
    out: &mut Out,
    ctx: &Ctx,
    o: &LayoutObject,
    lk: &Look,
    (record, group, kind): (Option<usize>, &[usize], u64),
    f: impl FnOnce(&mut Out, &Words) -> T,
) -> Option<T> {
    if matches!(o.display, 3 | 4) && o.value_list.is_some() || ctx.holds_files(o) {
        return None;
    }
    let value = ctx.object(o, record, group, kind)?;
    let look;
    let words = match &value {
        Ok(Some(calc::Value::Container(_))) => return None,
        Ok(v) => {
            look = conditioned(ctx, o, lk, v.as_ref(), record);
            field_words(out, ctx, o, &look, v.as_ref(), record)
        }
        Err(no) => Words {
            look: Cow::Borrowed(lk),
            text: no.to_string(),
            styled: None,
        },
    };
    Some(f(out, &words))
}

/// An object of a portal row as it prints.
struct PortalCell {
    /// Its index in the layout's objects.
    object: usize,
    /// Left, top, width and height from the portal's top-left corner.
    rect: Rect,
    /// The row's record and its occurrence.
    record: usize,
    to: u32,
}

/// What portal `o` prints for its related records `related` of the
/// layout's `record`, in paint order, inside its borders `inset`
/// ([`Look::insets`]).
fn portal_cells(
    db: &Database,
    layout: &Layout,
    o: &LayoutObject,
    inset: [f32; 4],
    record: usize,
    related: &[usize],
) -> Vec<PortalCell> {
    let Some((pto, rows, first)) = o.portal else {
        return Vec::new();
    };
    let to = (pto & 0xFFF) as u32;
    let table = db.table_of(to).map_or(0, |t| t.id);
    let rows = rows.max(1) as usize;
    let [bt, _, bb, bl] = inset.map(f64::from);
    let row_h = (o.bounds.bottom - o.bounds.top - bt - bb) / rows as f64;
    let shown = related.iter().skip(first.saturating_sub(1) as usize);
    // A row's objects, those of its groups and button bars too, each after
    // what holds it there. Popovers do not print (PRN-01 §2.5), nor does what
    // hides when printing.
    let up = |x: &&LayoutObject| {
        let id = x.parent?;
        layout.objects.iter().find(|p| p.id == id)
    };
    let in_rows = |(object, c)| {
        let held: Vec<&LayoutObject> = (std::iter::successors(Some(c), up))
            .take_while(|x| x.id != o.id)
            .collect();
        let prints = |x: &&LayoutObject| x.kind != 15 && x.options & HIDE_WHEN_PRINTING == 0;
        let inside = held.last()?.parent == Some(o.id) && held.iter().all(prints);
        inside.then_some((object, held))
    };
    let inside: Vec<_> = (layout.objects.iter().enumerate().rev())
        .filter_map(in_rows)
        .collect();
    let mut cells = Vec::new();
    for (row, &rr) in shown.take(rows).enumerate() {
        let drawn = &db.windows.drawn;
        drawn.set((layout_to(layout), Some(record)), (to, Some(rr)));
        for (object, held) in &inside {
            // LAY-05: hidden in this row.
            let cx = objects::Context {
                table,
                to,
                record: Some(rr),
                found: None,
            };
            if held.iter().any(|x| objects::hidden(db, x, cx)) {
                continue;
            }
            let from = |edge: fn(&fmp12::layouts::Bounds) -> f64| -> f64 {
                held.iter().map(|x| edge(&x.bounds)).sum()
            };
            let own = &layout.objects[*object].bounds;
            cells.push(PortalCell {
                object: *object,
                rect: (
                    bl + from(|b| b.left),
                    bt + row as f64 * row_h + from(|b| b.top),
                    own.right - own.left,
                    own.bottom - own.top,
                ),
                record: rr,
                to,
            });
        }
    }
    db.windows.drawn.clear();
    cells
}

/// The related records of `record` that portal `o` lists, by its filter and
/// sort as in Browse mode (PRN-01 §2.9).
fn portal_records(ctx: &Ctx, o: &LayoutObject, record: usize) -> Vec<usize> {
    let (from, to) = (
        layout_to(ctx.layout),
        o.portal.map_or(0, |p| (p.0 & 0xFFF) as u32),
    );
    let mut related = if to == from {
        ctx.found.to_vec()
    } else {
        ctx.db.related(from, record, to)
    };
    (ctx.db).filter_portal(o, to, (from, Some(record)), &mut related);
    related
}

/// Portal rows: [`portal_records`], one row each, their objects drawn as any
/// other ([`draw`]).
fn portal(
    out: &mut Out,
    ctx: &Ctx,
    o: &LayoutObject,
    looks: &[Look],
    r: Rect,
    record: Option<usize>,
) {
    let (Some((_, rows, first)), Some(rec)) = (o.portal, record) else {
        return;
    };
    // LAY-08 §2.5: equal rows inside the border, each drawn, with a
    // related record or not.
    let style = ObjectStyle::parse(&o.style_raw);
    let inset = resolve(ctx.theme, &style).insets();
    let [bt, br, bb, bl] = inset.map(f64::from);
    let rows = rows.max(1) as usize;
    let row_h = (r.3 - bt - bb) / rows as f64;
    let skip = first.saturating_sub(1) as usize;
    for row in 0..rows {
        if let Some(lk) = look::portal_row(ctx.theme, &style, skip + row) {
            let y = r.1 + bt + row as f64 * row_h;
            paint_box(out, &lk, (r.0 + bl, y, r.2 - bl - br, row_h));
        }
    }
    let from = layout_to(ctx.layout);
    let related = portal_records(ctx, o, rec);
    for cell in portal_cells(ctx.db, ctx.layout, o, inset, rec, &related) {
        let at = (cell.to, Some(cell.record));
        ctx.db.windows.drawn.set((from, Some(rec)), at);
        let (c, lk) = (&ctx.layout.objects[cell.object], &looks[cell.object]);
        let ctx = Ctx {
            row: Some((cell.to, cell.record)),
            ..*ctx
        };
        let (x, y, w, h) = cell.rect;
        turned(out, c, (r.0 + x, r.1 + y, w, h), |out, r| {
            draw(out, &ctx, c, lk, r, at.1, &[], part::BODY);
        });
    }
    ctx.db.windows.drawn.clear();
}

#[cfg(test)]
mod tests;
