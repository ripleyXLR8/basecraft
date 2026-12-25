//! Preview mode and printing: lays a layout's parts out on pages the way
//! FileMaker's Preview mode does, and draws the pages as `fmstore::pdf`
//! (PRN-02) shapes to write them as PDF.
//!
//! The pages come from the clean-room `fmstore::paginate` (PRN-01): the
//! header (title header on page 1) and footer (title footer on page 1)
//! on every page, the body once per record, sub-summaries around their
//! groups in sort order, grand summaries once, the part options.

pub mod chart;
pub mod fonts;
pub use engine::format;
pub mod look;
pub mod objects;
pub mod picture;
pub mod svg;

use std::ops::Range;

use engine::{Database, Order};
use fmp12::layouts::{Layout, LayoutObject, part};
use fmp12::schema::FieldKind;
use fmp12::theme::ObjectStyle;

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
pub const PAPER_SIZES: [(&str, &str, f64, f64); 5] = [
    ("A4", "A4", 595.0, 842.0),
    ("Lettre", "Letter", 612.0, 792.0),
    ("Légal", "Legal", 612.0, 1008.0),
    ("A3", "A3", 842.0, 1191.0),
    ("A5", "A5", 420.0, 595.0),
];

/// File › Print Setup… (PRN-01 v1.9 §2.8): *Papier › Taille* and
/// *Orientation*; Preview, Print and Save Records as PDF lay their pages
/// out on it. The default is A4 portrait.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PageSetup {
    /// Index into [`PAPER_SIZES`].
    pub size: usize,
    /// *Paysage*.
    pub landscape: bool,
}

impl PageSetup {
    /// The setup of a paper `width` × `height` points, wider than tall
    /// being landscape; `None` when no [`PAPER_SIZES`] is within 2 points.
    pub fn of_size(width: f64, height: f64) -> Option<Self> {
        let landscape = width > height;
        let (w, h) = if landscape {
            (height, width)
        } else {
            (width, height)
        };
        let size = PAPER_SIZES
            .iter()
            .position(|p| (p.2 - w).abs() <= 2.0 && (p.3 - h).abs() <= 2.0)?;
        Some(Self { size, landscape })
    }

    /// The page, with `margins` (top, right, bottom, left) for its
    /// printable area.
    pub fn paper(self, margins: [f64; 4]) -> Paper {
        let (_, _, width, height) = PAPER_SIZES[self.size.min(PAPER_SIZES.len() - 1)];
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

fn layout_to(l: &Layout) -> u32 {
    (l.table_occurrence & 0xFFF) as u32
}

/// Lays `found` (in sort order `sort`) out on pages of `paper`, through
/// the clean-room `fmstore::paginate` (PRN-01) on the printable area, and
/// maps the placed parts back onto the layout's parts and records: a
/// leading sub-summary shows its group's first record, a trailing one its
/// last, the grand summaries the found set's first.
pub fn paginate(
    db: &Database,
    layout: &Layout,
    found: &[usize],
    sort: &[(u32, Order)],
    paper: &Paper,
) -> Vec<Page> {
    use fmstore::paginate::{PageSetup, PartKind, Placed, ReportPart};
    let table = db.table_of(layout_to(layout)).map_or(0, |t| t.id);
    let sort_fields: Vec<u32> = sort.iter().map(|(f, _)| *f).collect();
    // Parts as fmstore sees them, by the layout's part index.
    let parts: Vec<ReportPart> = layout
        .parts
        .iter()
        .map(|p| {
            let by = || p.break_field.map(|(_, f)| f.to_string());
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
    let keys: Vec<String> = sort_fields.iter().map(u32::to_string).collect();
    // The printable area as the page: y from the top margin.
    let setup = PageSetup {
        width: paper.width - paper.margins[1] - paper.margins[3],
        height: paper.height - paper.margins[0] - paper.margins[2],
        margin: 0.0,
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
            let level = sort_fields.iter().position(|s| s.to_string() == *f)?;
            let by = engine::groups(db, table, found, &sort_fields[..=level])
                .into_iter()
                .map(|g| ((found[if leading { g.start } else { g.end - 1 }]) as u64, g))
                .collect();
            Some((i, by))
        })
        .collect();
    let first = |r: &Range<usize>| found.get(r.start).copied();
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
            Placed::LeadingGrandSummary => (
                index(&PartKind::LeadingGrandSummary)?,
                first(&all),
                all.clone(),
            ),
            Placed::GrandSummary => (index(&PartKind::GrandSummary)?, first(&all), all.clone()),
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
    // PRN-01 v1.7 (PR14): the text lines of a part being cut, as drawn
    // (`text_lines`); looked up only when a cut is made.
    let sums = engine::Summaries::default();
    let lines = |placed: &Placed| {
        locate(placed, &[]).map_or_else(Vec::new, |(part, record, group)| {
            text_lines(
                db,
                layout,
                (found, &sort_fields, &sums),
                paper,
                part,
                record,
                group,
            )
        })
    };
    let pages = engine::paginate(db, table, found, &keys, &parts, &setup, &lines);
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

/// Where `objects`, those of one placed part, print (PRN-01 §2.5, through
/// `fmstore::paginate::print_objects`), by id, in layout coordinates: one
/// hidden when printing is left out; one that slides left shrinks to the
/// width of `text` (`width` measures it in the object's font) and moves
/// with its left neighbour.
pub fn printed<'a>(
    layout: &Layout,
    objects: impl IntoIterator<Item = &'a LayoutObject>,
    text: impl Fn(&LayoutObject) -> Option<String>,
    width: impl Fn(&LayoutObject, &str) -> f64,
) -> std::collections::HashMap<u64, fmp12::layouts::Bounds> {
    let objs: Vec<(&LayoutObject, fmstore::layouts::Object)> = objects
        .into_iter()
        .map(|o| {
            let b = layout.absolute(o);
            let bounds = PdfBounds {
                top: b.top,
                left: b.left,
                bottom: b.bottom,
                right: b.right,
            };
            let mut c = fmstore::layouts::Object::new(o.kind, o.id as u32, bounds);
            c.flags = o.options;
            (o, c)
        })
        .collect();
    let of = |c: &fmstore::layouts::Object| objs.iter().find(|x| x.1.id == c.id).map(|x| x.0);
    // ponytail: `Measure` sees only the text, so the object being slid is
    // kept here between the two calls `print_objects` makes for it.
    let current = std::cell::Cell::new(None);
    let measure = |s: &str| current.get().map_or(0.0, |o| width(o, s));
    fmstore::paginate::print_objects(
        objs.iter().map(|x| &x.1),
        |c| {
            let o = of(c)?;
            current.set(Some(o));
            text(o)
        },
        &measure,
    )
    .into_iter()
    .map(|d| {
        let b = d.bounds;
        let b = fmp12::layouts::Bounds {
            top: b.top,
            left: b.left,
            bottom: b.bottom,
            right: b.right,
        };
        (u64::from(d.id), b)
    })
    .collect()
}

/// Text field object `field` (occurrence, field, repetition) shows on
/// `band` of the pages of `found` sorted by `sort` (summary fields over
/// the band's records, kept in `sums`).
pub fn field_text(
    db: &Database,
    layout: &Layout,
    found: &[usize],
    sort: &[(u32, Order)],
    band: &Band,
    field: (u64, u64, u64),
    sums: &engine::Summaries,
) -> String {
    let sort: Vec<u32> = sort.iter().map(|(f, _)| *f).collect();
    let ctx = Ctx {
        db,
        layout,
        theme: None,
        found,
        sort: &sort,
        sums,
        placeholders: false,
    };
    let group = found.get(band.group.clone()).unwrap_or_default();
    let body = layout
        .parts
        .get(band.part)
        .is_some_and(|p| p.kind == part::BODY);
    ctx.field_text(field, band.record, group, body)
}

/// Whether the account may not see field object `field`'s value for
/// `record` of occurrence `from` (its first related record's, for a field
/// of another occurrence).
pub fn no_access(db: &Database, from: u32, field: (u64, u64, u64), record: Option<usize>) -> bool {
    let (to, f) = ((field.0 & 0xFFF) as u32, field.1 as u32);
    let Some(t) = db.table_of(to) else {
        return false;
    };
    let summary = t.field(f).is_some_and(|x| x.kind == FieldKind::Summary);
    if summary || db.field_access(t.id, f) == fmp12::security::NO_ACCESS {
        return db.field_access(t.id, f) == fmp12::security::NO_ACCESS;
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
    sort: &'a [u32],
    sums: &'a engine::Summaries,
    /// PRN-02 v1.6 §2.1a: empty fields draw their placeholder text.
    placeholders: bool,
}

impl Ctx<'_> {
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
    /// do not print), or drawn by its portal.
    fn skipped(&self, o: &LayoutObject) -> bool {
        if matches!(o.kind, 12 | 15 | 17) {
            return true;
        }
        let mut p = o.parent;
        while let Some(id) = p {
            let Some(a) = self.find(id) else { break };
            if matches!(a.kind, 9 | 15) {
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

    /// Text a field object shows for `record`, summary fields over `group`.
    fn field_text(
        &self,
        field: (u64, u64, u64),
        record: Option<usize>,
        group: &[usize],
        body: bool,
    ) -> String {
        if no_access(self.db, layout_to(self.layout), field, record) {
            return engine::NO_ACCESS_TEXT.into();
        }
        self.field_value(field, record, group, body)
            .map(|v| self.text(&v))
            .unwrap_or_default()
    }

    /// Value a field object shows for `record`, summary fields over `group`.
    fn field_value(
        &self,
        field: (u64, u64, u64),
        record: Option<usize>,
        group: &[usize],
        body: bool,
    ) -> Option<calc::Value> {
        let (to, fid) = ((field.0 & 0xFFF) as u32, field.1 as u32);
        let t = self.db.table_of(to)?;
        let f = t.field(fid)?;
        let from = layout_to(self.layout);
        if f.kind == FieldKind::Summary {
            return Some(match record {
                // Running summaries and fractions show the record's own value.
                Some(r) if to == from && body => {
                    self.sums.at(self.db, (t.id, fid), r, self.found, self.sort)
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
        engine::export::values_through(self.db, from, record?, to, fid, self.found)
            .into_iter()
            .next()
    }

    /// The record's stored text of a field object's value, which « as
    /// entered » shows (LAY-03 v1.11 §2.11.1).
    // ponytail: fields of the layout's own table only; a related field's
    // text is produced again from its value.
    fn field_stored(&self, field: Option<(u64, u64, u64)>, record: Option<usize>) -> Option<&str> {
        let (to, fid, _) = field?;
        let to = (to & 0xFFF) as u32;
        if to != layout_to(self.layout) {
            return None;
        }
        self.db
            .stored_rep(self.db.table_of(to)?.id, record?, fid as u32, 1)
    }

    /// APP-11: the style runs of a field object's value, as
    /// [`Self::field_stored`] finds it.
    fn field_styled(
        &self,
        field: Option<(u64, u64, u64)>,
        record: Option<usize>,
    ) -> Option<engine::Styled> {
        let (to, fid, _) = field?;
        let to = (to & 0xFFF) as u32;
        if to != layout_to(self.layout) {
            return None;
        }
        self.db
            .styled_rep(self.db.table_of(to)?.id, record?, fid as u32, 1)
    }

    /// `<<Field>>`, `<<TO::Field>>` and the `{{Symbol}}`s ([`symbols`]) in layout text.
    /// LAY-09 v1.6 §2.5 (P07): a merge field by name is looked up only when
    /// `by_name` ([`LayoutObject::merges_names`]); otherwise it prints as text.
    fn merge(
        &self,
        text: &str,
        calcs: &[Vec<u8>],
        record: Option<usize>,
        group: &[usize],
        body: bool,
        by_name: bool,
    ) -> String {
        let to = layout_to(self.layout);
        let found = engine::FoundSet {
            table: self.db.table_of(to).map_or(0, |t| t.id),
            records: self.found,
            sort: self.sort,
        };
        let text = layout_calcs(self.db, calcs, text, to, record, Some(found));
        let text = symbols(self.db, &text, to, record, Some(found));
        let mut out = String::new();
        let mut rest = text.as_str();
        while let Some(a) = rest.find("<<") {
            out.push_str(&rest[..a]);
            let Some(b) = rest[a..].find(">>") else {
                break;
            };
            let name = &rest[a + 2..a + b];
            let found = match fmp12::layouts::merge_ref(name) {
                None if !by_name && !name.starts_with("$$") => {
                    out.push_str(&rest[a..a + b + 2]);
                    None
                }
                None => self.db.merge_field(name, layout_to(self.layout)),
                r => r,
            };
            if let Some((to, f)) = found {
                out.push_str(&self.field_text((to as u64, f as u64, 1), record, group, body));
            }
            rest = &rest[a + b + 2..];
        }
        out.push_str(rest);
        out
    }
}

/// LAY-08 v1.2 §2.7: a checkbox or radio set item's box with the space
/// before its text. 🔸 Not measured: chosen with [`SET_GAP`] so the ten
/// vectors of §2.7 hold with 16 pt Helvetica widths.
pub const SET_BOX: f64 = 22.0;
/// LAY-08 v1.2 §2.7: the gap after a column's widest item (🔸 as
/// [`SET_BOX`]).
pub const SET_GAP: f64 = 8.0;

/// LAY-08 v1.2 §2.7: the row pitch of a set in `size` pt text, 24 pt at
/// 16 pt. 🔸 Other sizes: in proportion.
pub fn set_pitch(size: f64) -> f64 {
    size * 1.5
}

/// LAY-08 v1.2 §2.7: where the items of a set `w` × `h` points go, given
/// their text widths: (item, x, y) from the object's top-left corner. As
/// many rows as the height holds at `pitch` (at least one), down the
/// columns first, each column as wide as its widest item ([`SET_BOX`] +
/// text) plus [`SET_GAP`]; a column starting at or past `w` is left out.
/// The caller clips the rest at the object's right edge (no wrapping).
pub fn set_cells(w: f64, h: f64, pitch: f64, text_widths: &[f64]) -> Vec<(usize, f64, f64)> {
    let rows = ((h / pitch).floor() as usize).max(1);
    let mut out = Vec::new();
    let mut x = 0.0;
    for (c, col) in text_widths.chunks(rows).enumerate() {
        if x >= w {
            break;
        }
        out.extend((0..col.len()).map(|r| (c * rows + r, x, r as f64 * pitch)));
        x += SET_BOX + col.iter().copied().fold(0.0, f64::max) + SET_GAP;
    }
    out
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
    let table = db.table_of(to).map_or(0, |t| t.id);
    let scope = engine::Scope {
        found,
        self_value: None,
    };
    let mut out = String::new();
    let mut rest = text;
    while let Some(a) = rest.find("{{") {
        out.push_str(&rest[..a]);
        rest = &rest[a..];
        let Some(b) = rest[2..].find("}}") else {
            break;
        };
        let (symbol, after) = rest.split_at(b + 4);
        // LAY-09 §2.3: FileMaker stores the symbols it inserts as numbers.
        let name = symbol[2..b + 2]
            .parse()
            .ok()
            .and_then(fmp12::layouts::symbol_get)
            .unwrap_or(&symbol[2..b + 2]);
        let value = (!name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric()))
            .then(|| db.eval_source_in(&format!("Get ( {name} )"), table, to, record, &scope))
            .and_then(Result::ok);
        match value {
            Some(v) => out.push_str(&engine::stored_text(&v, &db.locale)),
            None => out.push_str(symbol),
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// LAY-09 v1.11 §2.1.4: each `<<ƒ:…>>` of `text`, in order, replaced by
/// the value of the layout calculation of the same rank (`calcs`, the
/// object's [`fmp12::layouts::LayoutObject::text_calcs`]) for `record`.
pub fn layout_calcs(
    db: &Database,
    calcs: &[Vec<u8>],
    text: &str,
    to: u32,
    record: Option<usize>,
    found: Option<engine::FoundSet>,
) -> String {
    if calcs.is_empty() {
        return text.to_string();
    }
    let table = db.table_of(to).map_or(0, |t| t.id);
    let scope = engine::Scope {
        found,
        self_value: None,
    };
    let mut i = 0;
    fmstore::merge::scan(text, |open, inner| {
        if open != '<' || !inner.starts_with('ƒ') {
            return None;
        }
        let t = calcs.get(i)?;
        i += 1;
        let v = db
            .eval_tokens_scoped(t, table, to, record, &scope, None)
            .unwrap_or_else(|_| calc::Value::text("?"));
        Some(engine::stored_text(&v, &db.locale))
    })
}

/// A live text object's placeholders but merge fields: its layout
/// calculations ([`layout_calcs`]), then its symbols ([`symbols`]).
pub fn placeholders(
    db: &Database,
    o: &fmp12::layouts::LayoutObject,
    text: &str,
    to: u32,
    record: Option<usize>,
    found: Option<engine::FoundSet>,
) -> String {
    let t = layout_calcs(db, &o.text_calcs, text, to, record, found);
    symbols(db, &t, to, record, found)
}

/// (x, y, width, height) on the page.
type Rect = (f64, f64, f64, f64);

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
struct FontFile {
    name: String,
    family: String,
    data: Vec<u8>,
    /// Ascent per point of size.
    ascent: f64,
    /// Descent per point of size, positive.
    descent: f64,
}

/// The pages drawn as `fmstore::pdf` shapes (a group per page in page
/// coordinates, and one per cut band, clipped to it), and the installed
/// fonts they use.
#[derive(Default)]
struct Out {
    pages: Vec<PdfPage>,
    fonts: Vec<FontFile>,
    /// (family list, bold, italic) → index into `fonts`.
    keys: std::collections::HashMap<(String, bool, bool), Option<usize>>,
}

impl Out {
    fn page(&mut self, paper: &Paper) {
        self.pages.push(PdfPage::default());
        self.group(bounds((0.0, 0.0, paper.width, paper.height)));
    }

    /// Starts a group on the current page: shapes after it are drawn
    /// from its top-left corner and clipped to it.
    fn group(&mut self, b: fmstore::layouts::Bounds) {
        if let Some(p) = self.pages.last_mut() {
            p.groups.push(fp::Group {
                bounds: b,
                shapes: Vec::new(),
                cut: None,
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

    fn shape(&mut self, s: Shape) {
        if let Some(g) = self.pages.last_mut().and_then(|p| p.groups.last_mut()) {
            g.shapes.push(s);
        }
    }

    fn fill_rect(&mut self, r: Rect, c: look::Color) {
        self.shape(Shape::Path {
            bounds: bounds(r),
            geometry: Geometry::Rect { radius: 0.0 },
            fill: Some(rgb(c)),
            stroke: None,
            dash: Dash::Solid,
        });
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
            Some((name, face.family, data))
        };
        // A CFF face: the default sans-serif font instead.
        let i = ttf(family)
            .or_else(|| ttf("sans-serif"))
            .or_else(|| Some(fonts::fallback(family)))
            .map(|(name, family, data)| {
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
                            data,
                            ascent,
                            descent,
                        });
                        self.fonts.len() - 1
                    })
            });
        self.keys.insert(key, i);
        i
    }

    /// A style run, `None` without a font to draw it.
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
    ) -> Option<Run> {
        Some(Run {
            rgb: rgb(c),
            face: face & RUN_FACES,
            ..Run::new(text, self.font(family, bold, italic)?, size)
        })
    }

    /// Lines of runs (each with its alignment and size) in `r` less the
    /// padding, aligned vertically as `lk` says, one text block per line.
    /// PRN-02 v1.7 §2.1a (F31–F32): each line is clipped across and at the
    /// bottom to the text box, a field's value and its placeholder alike.
    /// LAY-09 v1.7 §2.5 (P09): with `wrap`, each line is broken between
    /// words to the text box's width, and the lines after the first that
    /// pass the text box's bottom are not drawn.
    fn lines(&mut self, lk: &Look, r: Rect, lines: Vec<(Vec<Run>, Align, f64)>, wrap: bool) {
        let (x, y, w, h) = r;
        let [pt, pr, pb, pl] = lk.padding.map(f64::from);
        let (cx, cy, cw, ch) = (
            x + pl,
            y + pt,
            (w - pl - pr).max(0.0),
            (h - pt - pb).max(0.0),
        );
        let lines = if wrap {
            lines
                .into_iter()
                .flat_map(|l| self.wrapped(l, cw))
                .collect()
        } else {
            lines
        };
        let heights: Vec<f64> = lines.iter().map(|l| l.2 * fp::LEADING).collect();
        let block: f64 = heights.iter().sum();
        // PRN-02 v1.8 §2.1a (F33–F34): centre and bottom place one line in
        // a line box of the font's ascent and descent, each rounded up
        // (19 = 15 + 4 for Arial 16 pt), its baseline at the rounded
        // ascent; the block's top is where the drawn ascent puts it.
        // Several lines keep their pitch-high block (PRN-01 PR12–PR14).
        // ponytail: rounding up fits Arial 16 pt (F33); other fonts and
        // several lines 🔸.
        let (lbox, shift) = match lines.as_slice() {
            [one] => {
                let (a, d) = self.metrics(one);
                let (h, base) = fp::line_box(a, d);
                (h, base - a)
            }
            _ => (block, 0.0),
        };
        let mut top = match lk.valign {
            0 => cy,
            // Wrapped text that does not fit starts at the top (P09).
            _ if wrap && block > ch => cy,
            2 => cy + ch - lbox + shift,
            _ => cy + (ch - lbox) / 2.0 + shift,
        };
        let bottom = cy + ch;
        for (i, ((runs, align, _), lh)) in lines.into_iter().zip(heights).enumerate() {
            if wrap && i > 0 && top + lh > bottom + 1e-6 {
                break;
            }
            if !runs.is_empty() {
                self.shape(Shape::Block(fp::TextBlock {
                    bounds: bounds((cx, top, cw, (bottom - top).max(0.0))),
                    runs,
                    align,
                    wrap: false,
                }));
            }
            top += lh;
        }
    }

    /// The ascent and descent (points) of a line of runs: the largest of
    /// its runs', as the PDF block places its baseline; of its size when
    /// it has none.
    fn metrics(&self, (runs, _, size): &(Vec<Run>, Align, f64)) -> (f64, f64) {
        if runs.is_empty() {
            return (0.8 * size, 0.2 * size);
        }
        runs.iter()
            .filter_map(|r| {
                self.fonts
                    .get(r.font)
                    .map(|f| (f.ascent * r.size, f.descent * r.size))
            })
            .fold((0.0, 0.0), |(a, d), (x, y)| {
                (f64::max(a, x), f64::max(d, y))
            })
    }

    /// One line broken between words to `width` (`fmstore::pdf::wrap_runs`),
    /// measured in the embedded fonts.
    fn wrapped(
        &self,
        (runs, align, size): (Vec<Run>, Align, f64),
        width: f64,
    ) -> Vec<(Vec<Run>, Align, f64)> {
        let tts: Vec<Option<fp::TrueType>> = self
            .fonts
            .iter()
            .map(|f| fp::TrueType::parse(&f.data))
            .collect();
        let b = fp::TextBlock {
            bounds: bounds((0.0, 0.0, width, 0.0)),
            runs,
            align,
            wrap: true,
        };
        let adv = |r: &Run, c: char| {
            tts.get(r.font)
                .and_then(Option::as_ref)
                .map_or(0.0, |t| fp::run_advance(t, r, c))
        };
        fp::wrap_runs(&b, adv)
            .into_iter()
            .map(|row| {
                let mut out: Vec<(usize, String)> = vec![];
                for (i, c) in row {
                    match out.last_mut() {
                        Some((j, s)) if *j == i => s.push(c),
                        _ => out.push((i, c.to_string())),
                    }
                }
                let runs = out
                    .into_iter()
                    .map(|(i, text)| Run {
                        text,
                        ..b.runs[i].clone()
                    })
                    .collect();
                (runs, align, size)
            })
            .collect()
    }

    /// Text in `lk`'s font, size and colour, one line per `\r` / `\n`.
    fn text(&mut self, lk: &Look, r: Rect, text: &str) {
        self.text_wrapped(lk, r, text, false);
    }

    /// [`Self::text`], broken between words with `wrap` (LAY-09 P09).
    fn text_wrapped(&mut self, lk: &Look, r: Rect, text: &str, wrap: bool) {
        if text.is_empty() {
            return;
        }
        let size = f64::from(lk.font_size.max(4.0));
        let lines = text
            .split(['\r', '\n'])
            .map(|line| {
                let run = self.run(
                    lk.family.as_deref(),
                    lk.bold,
                    lk.italic,
                    line,
                    size,
                    lk.color,
                    0,
                );
                (run.into_iter().collect(), align(lk.align), size)
            })
            .collect();
        self.lines(lk, r, lines, wrap);
    }

    /// One line of chart text, its baseline at `y`, in the default font.
    fn chart_text(&mut self, x: f64, y: f64, size: f32, c: look::Color, text: &str) {
        let size = f64::from(size);
        let Some(run) = self.run(None, false, false, text, size, c, 0) else {
            return;
        };
        let top = y - self.fonts[run.font].ascent * size;
        // Laid out with Helvetica's widths: room for a wider font.
        let w = 2.0 * f64::from(chart::text_width(text, size as f32, false)) + size;
        self.shape(Shape::Block(fp::TextBlock {
            bounds: bounds((x, top, w, 2.0 * size)),
            runs: vec![run],
            align: Align::Left,
            wrap: false,
        }));
    }

    /// A picture file, as JPEG or PNG (others converted to PNG), at 1 pt
    /// per pixel centred in `r` (§2.8.2).
    fn image(&mut self, data: &[u8], r: Rect) {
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
        let kept = data.starts_with(&[0xFF, 0xD8]) || data.starts_with(b"\x89PNG");
        let Some(data) = (if kept { Some(data.to_vec()) } else { png(data) }) else {
            return;
        };
        self.shape(Shape::Image {
            bounds: bounds(r),
            data,
        });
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
                } => self.shape(Shape::Path {
                    bounds: bounds((*x, *y, *w, *h)),
                    geometry: Geometry::Rect { radius: 0.0 },
                    fill: (fill[3] > 0.0).then(|| rgb(*fill)),
                    stroke: stroke.map(|c| Stroke {
                        width: 0.5,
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
                    color,
                    text,
                } => {
                    let from = self.shape_count();
                    self.chart_text(*x, *y, *size, *color, text);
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
            margin: 0.0,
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

/// A rounded rectangle or an oval: its fill, its border (the first side
/// drawn) all round.
fn paint_shape(out: &mut Out, lk: &Look, r: Rect, oval: bool) {
    let side = lk.borders.iter().find(|s| s.0 > 0.0 && s.1[3] > 0.0);
    if lk.background.is_none() && side.is_none() {
        return;
    }
    out.shape(Shape::Path {
        bounds: bounds(r),
        geometry: if oval {
            Geometry::Ellipse
        } else {
            Geometry::Round(lk.radii.map(f64::from))
        },
        fill: lk.background.map(rgb),
        stroke: side.map(|s| Stroke {
            width: f64::from(s.0),
            rgb: rgb(s.1),
        }),
        dash: Dash::Solid,
    });
}

/// LAY-08 v1.2 §2.7: a checkbox set (circles for a radio set) of
/// `values` in `r`, laid out by [`set_cells`], the items in `checked`
/// (one per line) marked. What passes the right edge is cut: a box that
/// does not fit is left out, a text loses the characters that do not fit.
fn paint_set(out: &mut Out, lk: &Look, r: Rect, radio: bool, values: &[String], checked: &str) {
    let (x0, y0, w, h) = r;
    let size = f64::from(lk.font_size.max(4.0));
    let pitch = set_pitch(size);
    let tw = |s: &str| f64::from(chart::text_width(s, size as f32, lk.bold));
    let widths: Vec<f64> = values.iter().map(|v| tw(v)).collect();
    let on: Vec<&str> = checked.split(['\r', '\n']).collect();
    let mut plain = lk.clone();
    plain.background = None;
    plain.borders = [(0.0, [0.0; 4]); 4];
    plain.padding = [0.0; 4];
    plain.align = 0;
    plain.valign = 1;
    let side = (size * 0.75).round();
    let ink = Some(Stroke {
        width: 1.0,
        rgb: rgb(lk.color),
    });
    for (i, x, y) in set_cells(w, h, pitch, &widths) {
        let v = &values[i];
        let (bx, by) = (x0 + x + 2.0, y0 + y + (pitch - side) / 2.0);
        if x + 2.0 + side <= w {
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
            if on.contains(&v.as_str()) {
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
        let tx = x + SET_BOX;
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
        out.text(&plain, (x0 + tx, y0 + y, room, pitch), &shown);
    }
}

fn paint_box(out: &mut Out, lk: &Look, r: Rect) {
    let (x, y, w, h) = r;
    if let Some(bg) = lk.background {
        out.fill_rect(r, bg);
    }
    let [t, ri, b, le] = lk.borders;
    let mut side = |s: (f32, look::Color), a: (f64, f64), z: (f64, f64)| {
        if s.0 > 0.0 && s.1[3] > 0.0 {
            out.line(a, z, f64::from(s.0), s.1);
        }
    };
    side(t, (x, y), (x + w, y));
    side(ri, (x + w, y), (x + w, y + h));
    side(b, (x, y + h), (x + w, y + h));
    side(le, (x, y), (x, y + h));
}

/// Paints a text object's text with its style runs and paragraph
/// alignment (FORMAT.md §10), each piece of stored text passed through
/// `f` (merge fields resolved): pieces keep their font, size, colour,
/// bold, italic, underline and strikethrough.
fn paint_styled(out: &mut Out, lk: &Look, r: Rect, o: &LayoutObject, f: impl Fn(&str) -> String) {
    let text = o.text.as_deref().unwrap_or("");
    // LAY-09 v1.7 §2.5 (P09): bit 02 wraps; without a stored 7.1, one
    // line per paragraph as before.
    let wrap = o.wraps() == Some(true);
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
    wrap: bool,
    f: impl Fn(&str) -> String,
) {
    use fmp12::layouts::{CharStyle, face};
    if runs.is_empty() && aligns.iter().all(|a| *a == 0) {
        return out.text_wrapped(lk, r, &f(text), wrap);
    }
    let mut lines: Vec<Vec<(String, CharStyle)>> = vec![Vec::new()];
    for (piece, style) in fmp12::layouts::styled_pieces(text, runs) {
        for (i, s) in f(piece).split(['\r', '\n']).enumerate() {
            if i > 0 {
                lines.push(Vec::new());
            }
            if let Some(l) = lines.last_mut() {
                l.push((s.to_string(), style));
            }
        }
    }
    let size_of = |s: &CharStyle| f64::from(s.size.map_or(lk.font_size, f32::from).max(4.0));
    let face_of = |s: &CharStyle| {
        s.face.unwrap_or(
            if lk.bold { face::BOLD } else { 0 } | if lk.italic { face::ITALIC } else { 0 },
        )
    };
    let family_of = |s: &CharStyle| {
        s.font
            .and_then(|id| look::family(&lk.fonts, id as i64))
            .or_else(|| lk.family.clone())
    };
    let lines = lines
        .iter()
        .enumerate()
        .map(|(i, line)| {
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
                .filter_map(|(s, st)| {
                    let fc = face_of(st);
                    let color = st
                        .color
                        .map_or(lk.color, |[r, g, b, _]| look::rgb([r, g, b]));
                    out.run(
                        family_of(st).as_deref(),
                        fc & face::BOLD != 0,
                        fc & face::ITALIC != 0,
                        s,
                        size_of(st),
                        color,
                        fc,
                    )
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
    sort: &[(u32, Order)],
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

/// FileMaker's own print options (PRN-01 v1.9 §2.8, PRN-02 v1.2 §2.1a).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintOptions {
    /// « Numéroter les pages à partir de : » (1).
    pub first_page: usize,
    /// The fields' look; meant for a blank record.
    pub appearance: Appearance,
    /// PRN-02 v1.5 §2.1b: only the pages *From* to *To* (1-based
    /// positions in the output); `None`: all.
    pub pages: Option<(usize, usize)>,
}

impl Default for PrintOptions {
    fn default() -> Self {
        Self {
            first_page: 1,
            appearance: Appearance::AsFormatted,
            pages: None,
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
    sort: &[(u32, Order)],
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
    sort: &[(u32, Order)],
    paper: &Paper,
    print: &PrintOptions,
) -> Result<(Out, fp::PdfOptions, usize), String> {
    let layout = db
        .layouts
        .iter()
        .find(|l| l.id == layout_id)
        .ok_or_else(|| format!("no layout {layout_id}"))?;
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
    let mut pages = paginate(db, layout, found, sort, paper);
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
    let sort_fields: Vec<u32> = sort.iter().map(|(f, _)| *f).collect();
    let sums = engine::Summaries::default();
    let ctx = Ctx {
        db,
        layout,
        theme: db.themes.iter().find(|t| t.number == layout.theme),
        found,
        sort: &sort_fields,
        sums: &sums,
        placeholders: print.appearance == Appearance::Placeholder,
    };
    let looks: Vec<Look> = layout
        .objects
        .iter()
        .map(|o| {
            let mut lk = resolve(ctx.theme, &ObjectStyle::parse(&o.style_raw));
            // PRN-02 v1.2 §2.1a: a field object's box or underline.
            if o.field.is_some() && o.kind != 9 {
                match print.appearance {
                    Appearance::Boxes => {
                        lk.background = Some([1.0; 4]);
                        lk.borders = [BLANK_LINE; 4];
                    }
                    Appearance::Underlines => {
                        lk.background = None;
                        lk.borders = [(0.0, [0.0; 4]); 4];
                        lk.borders[2] = BLANK_LINE;
                    }
                    Appearance::AsFormatted | Appearance::Placeholder => {}
                }
            }
            lk
        })
        .collect();
    let mut out = Out::default();
    for page in &pages {
        // `{{NuméroPage}}`: the number printed on the page.
        calc::functions::set_page(page.number, Some(pages.len()));
        out.page(paper);
        for band in &page.bands {
            draw_band(&mut out, &ctx, &looks, Some(charts), band, paper);
        }
    }
    calc::functions::set_page(0, None);
    let t = db.table_of(layout_to(layout)).map_or(0, |t| t.id);
    let opts = fp::PdfOptions {
        date: pdf_date_in(db, t, layout_to(layout)),
        ..Default::default()
    };
    Ok((out, opts, pages.len()))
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
    let (db, layout, found) = (ctx.db, ctx.layout, ctx.found);
    let [mt, _, _, ml] = paper.margins;
    let p = &layout.parts[band.part];
    let group = &found[band.group.clone()];
    let body = p.kind == part::BODY;
    // PRN-01 v1.6 §2.7 (PR13): a cut band draws the whole part
    // moved up by `from`, in a group clipped to the piece (its
    // shapes from the group's top).
    let cut = band.cut(p);
    let oy = if cut { mt + band.y } else { 0.0 };
    if cut {
        out.group(bounds((0.0, oy, paper.width, band.clip)));
        if band.clip > band.height
            && let Some(g) = out.pages.last_mut().and_then(|p| p.groups.last_mut())
        {
            g.cut = Some(oy + band.height);
        }
    }
    let dy = mt + band.y - p.top - band.from - oy;
    let plook = resolve(ctx.theme, &ObjectStyle::parse(&p.style_raw));
    if let Some(bg) = plook.background {
        out.fill_rect(
            (ml, mt + band.y - oy, layout.width.max(1.0), band.height),
            bg,
        );
    }
    let at = printed(
        layout,
        layout.objects.iter().filter(|o| {
            let b = layout.absolute(o);
            band.meets(p, b.top, b.bottom) && !ctx.skipped(o)
        }),
        |o| o.field.map(|f| ctx.field_text(f, band.record, group, body)),
        |o, s| {
            let lk = layout
                .objects
                .iter()
                .position(|x| x.id == o.id)
                .map(|i| &looks[i]);
            lk.map_or(0.0, |lk| {
                f64::from(chart::text_width(s, lk.font_size, lk.bold))
            })
        },
    );
    // Objects are stored front to back: paint them in reverse.
    for (o, lk) in layout.objects.iter().zip(looks).rev() {
        let Some(ab) = at.get(&o.id) else {
            continue;
        };
        let r = (
            ml + ab.left,
            ab.top + dy,
            ab.right - ab.left,
            ab.bottom - ab.top,
        );
        let ours = charts.and_then(|m| m.get(&(layout.id, o.id)));
        if let Some(c) = ours.or(o.chart.as_deref()) {
            // PRN-01 v1.7 (PR16): at its place and scale, cut by the
            // band's clip like a box.
            if charts.is_some() {
                let d = chart::data(db, c, layout_to(layout), found, band.record);
                out.chart(&chart::shapes(c, &d, r));
            }
            continue;
        }
        // LAY-06 v1.7 §2.5: a rotated object is drawn in its unrotated
        // rectangle, then turned about the centre (a transform matrix).
        let tenths = fmstore::themes::style_rotation(&o.style_raw);
        let from = out.shape_count();
        let ur = bounds(r).unrotated(tenths);
        let fr = (ur.left, ur.top, ur.right - ur.left, ur.bottom - ur.top);
        draw(out, ctx, o, lk, fr, band.record, group, body);
        if o.kind == 9 {
            portal(out, ctx, o, looks, fr, band.record);
        }
        // An object turns by quarters only (LAY-06 v1.7).
        if !tenths.is_multiple_of(3600) && tenths.is_multiple_of(900) {
            out.turn_since(from, bounds(r), tenths);
        }
    }
    if cut {
        out.group(bounds((0.0, 0.0, paper.width, paper.height)));
    }
}

/// PRN-01 v1.7 (PR14): the text lines (top, bottom), from the part's top,
/// of layout part `part` showing `record`, laid out as [`pdf`] draws them
/// (one line per `\r` / `\n`, `LEADING` × size tall); charts left out.
fn text_lines(
    db: &Database,
    layout: &Layout,
    (found, sort, sums): (&[usize], &[u32], &engine::Summaries),
    paper: &Paper,
    part: usize,
    record: Option<usize>,
    group: Range<usize>,
) -> Vec<(f64, f64)> {
    let Some(p) = layout.parts.get(part) else {
        return Vec::new();
    };
    let ctx = Ctx {
        db,
        layout,
        theme: db.themes.iter().find(|t| t.number == layout.theme),
        found,
        sort,
        sums,
        placeholders: false,
    };
    let looks: Vec<Look> = layout
        .objects
        .iter()
        .map(|o| resolve(ctx.theme, &ObjectStyle::parse(&o.style_raw)))
        .collect();
    let band = Band {
        part,
        y: 0.0,
        from: 0.0,
        height: p.height,
        clip: p.height,
        record,
        group,
    };
    // The part alone at the page's top-left corner: shapes in part
    // coordinates.
    let flat = Paper {
        margins: [0.0; 4],
        ..*paper
    };
    let mut out = Out::default();
    out.page(&flat);
    draw_band(&mut out, &ctx, &looks, None, &band, &flat);
    out.pages
        .iter()
        .flat_map(|pg| &pg.groups)
        .flat_map(|g| &g.shapes)
        .filter_map(|s| match s {
            Shape::Block(b) => {
                let size = b.runs.iter().map(|r| r.size).fold(0.0, f64::max);
                Some((b.bounds.top, b.bounds.top + size * fp::LEADING))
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
    body: bool,
) {
    let t = ctx.db.table_of(layout_to(ctx.layout)).map_or(0, |t| t.id);
    let oc = objects::Context {
        table: t,
        to: layout_to(ctx.layout),
        record,
    };
    if objects::hidden(ctx.db, o, oc) {
        return;
    }
    if o.field
        .is_some_and(|f| no_access(ctx.db, layout_to(ctx.layout), f, record))
    {
        paint_box(out, lk, r);
        return out.text(lk, r, engine::NO_ACCESS_TEXT);
    }
    let value = o
        .field
        .and_then(|f| ctx.field_value(f, record, group, body));
    let shown = value
        .clone()
        .unwrap_or_else(|| calc::Value::text(o.text.clone().unwrap_or_default()));
    let cond;
    let lk = if o.conditions.is_empty() {
        lk
    } else {
        let style = objects::conditional_style(ctx.db, o, &shown, oc);
        cond = resolve(ctx.theme, &ObjectStyle::parse(&style));
        &cond
    };
    // LAY-14 §2.2: rectangles with rounded corners and ovals as paths.
    // ponytail: other objects' corners stay square in print.
    if o.kind == 7 || matches!(o.kind, 5 | 6) && lk.radii.iter().any(|r| *r > 0.0) {
        paint_shape(out, lk, r, o.kind == 7);
    } else {
        paint_box(out, lk, r);
    }
    if let Some(id) = o.picture
        && let Some(p) = ctx.db.pictures.get(&id)
    {
        out.image(p.data(), r);
    }
    if o.kind == fmp12::layouts::kind::EXTERNAL
        && let Some(u) = &o.url
    {
        // Web viewers print their address (no browser engine here).
        let url = ctx.db.eval_tokens(u, t, layout_to(ctx.layout), record);
        out.text(lk, r, &url.to_text());
        return;
    }
    if matches!(o.kind, 10 | 14)
        && let Some((i, data)) = svg::button_icon(o, &[&ctx.db.pictures])
    {
        let label = match &o.label {
            Some(l) => ctx
                .db
                .eval_tokens(l, t, layout_to(ctx.layout), record)
                .to_text(),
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
            out.text(lk, (d(lr[0]), d(lr[1]), d(lr[2]), d(lr[3])), &label);
        }
        return;
    }
    if matches!(o.display, 3 | 4)
        && o.field.is_some()
        && let Some(vl) = o.value_list
    {
        let checked = value.as_ref().map(|v| ctx.text(v)).unwrap_or_default();
        let values = ctx.db.value_list_values(vl);
        return paint_set(out, lk, r, o.display == 4, &values, &checked);
    }
    let text = if o.field.is_some() {
        match (&value, &o.format) {
            (Some(v), Some(f)) => {
                match format::apply_stored(f, v, ctx.field_stored(o.field, record), &ctx.db.locale)
                {
                    Some((s, Some(c))) => {
                        let mut red = lk.clone();
                        red.color = look::rgb(c);
                        out.text(&red, r, &s);
                        return;
                    }
                    Some((s, None)) => s,
                    None => ctx.text(v),
                }
            }
            (Some(v), None) => ctx.text(v),
            (None, _) => String::new(),
        }
    } else if let Some(l) = o.label.as_ref().filter(|_| matches!(o.kind, 10 | 14 | 18)) {
        ctx.db
            .eval_tokens(l, t, layout_to(ctx.layout), record)
            .to_text()
    } else if o.text.is_some() {
        // LAY-09 v1.5 §2.5: placeholders are replaced only with the bit.
        if !o.live_text() {
            return paint_styled(out, lk, r, o, str::to_string);
        }
        return paint_styled(out, lk, r, o, |t| {
            ctx.merge(t, &o.text_calcs, record, group, body, o.merges_names())
        });
    } else {
        return;
    };
    // PRN-02 v1.6 §2.1a (F30): with placeholder text, an empty field shows
    // its placeholder, evaluated now, in the field's font and size, light
    // grey, whatever its Find-mode setting.
    if text.is_empty()
        && ctx.placeholders
        && let Some(ph) = &o.placeholder
    {
        let s = ctx
            .db
            .eval_tokens(ph, t, layout_to(ctx.layout), record)
            .to_text();
        let mut grey = lk.clone();
        grey.color = look::rgb([0xCC; 3]);
        out.text(&grey, r, &s);
        return;
    }
    // APP-11: a styled value prints with its runs (shown as stored).
    if let Some(s) = ctx.field_styled(o.field, record).filter(|s| s.text == text) {
        let runs = fmp12::layouts::value_char_runs(&s);
        let aligns = fmp12::layouts::value_paragraph_aligns(&s);
        return paint_runs(out, lk, r, &text, (&runs, &aligns), false, str::to_string);
    }
    out.text(lk, r, &text);
}

/// Portal rows: the related records of `record`, one row each.
fn portal(
    out: &mut Out,
    ctx: &Ctx,
    o: &LayoutObject,
    looks: &[Look],
    r: Rect,
    record: Option<usize>,
) {
    let (Some((pto, rows, first)), Some(rec)) = (o.portal, record) else {
        return;
    };
    let pto = (pto & 0xFFF) as u32;
    let related = ctx.db.related(layout_to(ctx.layout), rec, pto);
    let rows = rows.max(1) as usize;
    let row_h = r.3 / rows as f64;
    for row in 0..rows {
        let Some(&rr) = related.get(first.saturating_sub(1) as usize + row) else {
            break;
        };
        for (c, lk) in ctx.layout.objects.iter().zip(looks).rev() {
            if c.parent != Some(o.id) {
                continue;
            }
            let cr = (
                r.0 + c.bounds.left,
                r.1 + row as f64 * row_h + c.bounds.top,
                c.bounds.right - c.bounds.left,
                c.bounds.bottom - c.bounds.top,
            );
            paint_box(out, lk, cr);
            if let Some((to, fid, _)) = c.field {
                let to = (to & 0xFFF) as u32;
                if let Some(t) = ctx.db.table_of(to) {
                    let v = ctx.db.shown_value(t.id, rr, fid as u32, 1, None);
                    let s = v.map_or(engine::NO_ACCESS_TEXT.into(), |v| ctx.text(&v));
                    out.text(lk, cr, &s);
                }
            } else if c.text.is_some() {
                paint_styled(out, lk, cr, c, str::to_string);
            }
        }
    }
}

#[cfg(test)]
mod tests;
