//! PRN-01 v1.2–1.4: a list report split into pages (preview and print).
//!
//! [`paginate`] stacks the parts from the top of the printable area: on
//! each page the header (page 1: the title header in its place when the
//! layout has one, v1.3 §2.6), then on page 1 the leading grand summary
//! once; then, in found-set order, each record's leading sub-summaries
//! (at a group's first record, only when the found set is sorted by their
//! field), its body, and its trailing sub-summaries (at a group's last
//! record); after the last record, the trailing grand summary once
//! (§2.4–2.6). Several leading sub-summaries print in sort order, not
//! layout order (v1.3); several trailing ones in reverse sort order, the
//! innermost first (v1.4 §2.7). A part is placed only when it fits
//! entirely above the footer (or the bottom of the printable area); it
//! may end exactly on that limit. A part that does not fit starts the
//! next page, after its header, unless it may break (below). The footer
//! sits at the bottom of every page (page 1: the title footer in its
//! place, even an empty one).
//!
//! Part options (field 2, v1.3 §2.6):
//! - « Saut de page avant chaque occurrence » (sub-summaries): a new page
//!   for each occurrence but the first;
//! - « Saut de page après *n* occurrence(s) »: after every *n*-th
//!   occurrence of the part, counted through the whole report, the next
//!   part starts a new page;
//! - « N° de page initial après chaque occurrence »: the page after a page
//!   holding an occurrence of the part is printed as page 1
//!   ([`Page::printed`]);
//! - « Autoriser le chevauchement sur deux pages » (64, v1.4 §2.7): a
//!   part that does not fit is cut at the limit and continues at the top
//!   of the next page, after its header ([`PlacedPart::from`]); with
//!   « Ne pas placer le reste sur la page suivante » (256) the rest is not
//!   placed at all. A part with no room left on the page is not cut. Any
//!   part with the option is cut, sub-summaries included (v1.5 PR11; 🔸
//!   grand summaries, never seen cut, are treated the same). Each piece
//!   draws the whole part moved up by [`PlacedPart::from`], clipped to the
//!   piece (v1.6 PR13): an object crossing the cut is drawn on both pages
//!   ([`PlacedPart::meets`]). No text line is split between two pages
//!   (v1.7 PR14): the cut is raised to the top of the highest line that
//!   crosses the limit, across the part's texts ([`paginate_lines`] gives
//!   them); a line is drawn on the page that holds its top, wholly: the
//!   first piece is clipped at the limit ([`PlacedPart::clip`]), not at
//!   the raised cut, and the next piece starts at the raised cut, so the
//!   band between them is drawn on both pages (v1.8 PR17: boxes show
//!   there twice; each text line is written once, on the page holding
//!   its top). 🔸 Lines of different heights follow the same rule.
//! - A part that can never fit (v1.8 PR18), without option 64: it first
//!   moves whole to a new page, then is cut there at the limit as if it
//!   had the option, the rest under the next page's header; nothing is
//!   placed past the limit (🔸 a part taller than the whole printable
//!   area, header included, likewise).
//!
//! [`report_parts`] maps a layout's parts (LAY-01 v1.4 §2.6) by type.
//! Navigation parts map to [`PartKind::Other`] and are skipped.
//!
//! [`print_objects`] is the object pass for one placed part: « Masquer à
//! l'impression » and « Glisser vers la gauche » (§2.5).

use std::ops::Range;

use fmfind::sort::FoundSet;
use fmfind::summary::{groups, sort_keys};
use fmfind::{RecordId, Table};

use crate::layouts::{
    Bounds, Object, PART_ALLOW_BREAK, PART_BODY, PART_DISCARD_REMAINDER, PART_FOOTER, PART_HEADER,
    PART_LEADING_SUMMARY, PART_PAGE_BREAK_AFTER, PART_PAGE_BREAK_BEFORE, PART_RESTART_PAGE_NUMBERS,
    PART_SUB_SUMMARY_ABOVE, PART_SUB_SUMMARY_BELOW, PART_TITLE_FOOTER, PART_TITLE_HEADER,
    PART_TRAILING_SUMMARY, Part,
};
use crate::scripts::FieldRef;

/// A part as the paginator sees it.
#[derive(Debug, Clone, PartialEq)]
pub enum PartKind {
    /// Type 0: the header of page 1.
    TitleHeader,
    Header,
    /// Type 2: once, after page 1's header.
    LeadingGrandSummary,
    Body,
    /// A sub-summary printed before its group, by this field (type 3).
    LeadingSubSummary(String),
    /// A sub-summary printed after its group, by this field (type 5).
    TrailingSubSummary(String),
    /// The trailing grand summary (type 6).
    GrandSummary,
    Footer,
    /// Type 8: the footer of page 1.
    TitleFooter,
    /// Any other part: not printed.
    Other(u64),
}

#[derive(Debug, Clone, PartialEq)]
pub struct ReportPart {
    pub kind: PartKind,
    pub height: f64,
    /// Field 2 (module notes).
    pub options: u64,
    /// Field 3: the *n* of « Saut de page après *n* occurrence(s) ».
    pub every: u64,
}

impl ReportPart {
    /// A part without options.
    pub fn new(kind: PartKind, height: f64) -> Self {
        Self {
            kind,
            height,
            options: 0,
            every: 0,
        }
    }

    /// « Saut de page avant chaque occurrence ».
    pub fn page_break_before(&self) -> bool {
        self.options & PART_PAGE_BREAK_BEFORE != 0
    }

    /// « Saut de page après *n* occurrence(s) »: *n*.
    pub fn break_after(&self) -> Option<u64> {
        (self.options & PART_PAGE_BREAK_AFTER != 0 && self.every > 0).then_some(self.every)
    }

    /// « N° de page initial après chaque occurrence ».
    pub fn restarts_page_numbers(&self) -> bool {
        self.options & PART_RESTART_PAGE_NUMBERS != 0
    }

    /// « Autoriser le chevauchement sur deux pages » (v1.4 §2.7).
    pub fn allows_break(&self) -> bool {
        self.options & PART_ALLOW_BREAK != 0
    }

    /// « Ne pas placer le reste sur la page suivante », with 64 (v1.4).
    pub fn discards_remainder(&self) -> bool {
        self.allows_break() && self.options & PART_DISCARD_REMAINDER != 0
    }
}

/// The page and its printable area, in points (y going down).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSetup {
    pub width: f64,
    pub height: f64,
    pub margin: f64,
}

impl Default for PageSetup {
    /// §2.3–2.4: A4 portrait, 12 points of margin on every side.
    fn default() -> Self {
        Self {
            width: 595.0,
            height: 842.0,
            margin: 12.0,
        }
    }
}

impl PageSetup {
    pub fn top(&self) -> f64 {
        self.margin
    }
    pub fn bottom(&self) -> f64 {
        self.height - self.margin
    }
}

/// What a placed part shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Placed {
    TitleHeader,
    Header,
    /// The leading grand summary (its fields show the found set's first
    /// record, v1.3).
    LeadingGrandSummary,
    Body(RecordId),
    /// A sub-summary by `field`, showing `record`: leading at its group's
    /// first record, trailing at its last (v1.3).
    SubSummary {
        field: String,
        record: RecordId,
        leading: bool,
    },
    GrandSummary,
    Footer,
    TitleFooter,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlacedPart {
    pub placed: Placed,
    /// Its top, from the top of the page.
    pub y: f64,
    /// The height printed: the part's, or a cut piece's (v1.4 §2.7).
    pub height: f64,
    /// Where the piece starts in the part, from its top: 0 unless it is
    /// the rest of a part cut on the page before.
    pub from: f64,
    /// The height of its clip: [`PlacedPart::height`], or down to the
    /// page's limit for a piece whose cut was raised to a line's top
    /// (v1.7 PR14), so that lines above the cut are drawn whole.
    pub clip: f64,
}

impl PlacedPart {
    /// Whether an object whose top is `top` points below the top of a
    /// part `part_height` tall prints in this piece (module notes).
    pub fn holds(&self, top: f64, part_height: f64) -> bool {
        let whole = self.from == 0.0 && self.height >= part_height;
        whole || (self.from..self.from + self.height).contains(&top)
    }

    /// Whether an object from `top` to `bottom` (part coordinates)
    /// reaches into this piece.
    pub fn meets(&self, top: f64, bottom: f64, part_height: f64) -> bool {
        self.holds(top, part_height) || (top < self.from + self.height && bottom > self.from)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// From 1, the page's place (`Get ( PageNumber )` in preview).
    pub number: usize,
    /// The number printed on it (`{{NuméroPage}}`): [`Page::number`]
    /// unless « N° de page initial après chaque occurrence » restarted it.
    pub printed: usize,
    pub parts: Vec<PlacedPart>,
}

impl Page {
    /// The records whose body is on this page.
    pub fn records(&self) -> Vec<RecordId> {
        self.parts
            .iter()
            .filter_map(|p| match p.placed {
                Placed::Body(r) => Some(r),
                _ => None,
            })
            .collect()
    }
}

/// A layout's parts, top to bottom, for [`paginate`], by type (LAY-01
/// v1.4 §2.6). `field` names a sub-summary's sort field; a sub-summary
/// without one is [`PartKind::Other`].
pub fn report_parts(parts: &[Part], field: impl Fn(FieldRef) -> Option<String>) -> Vec<ReportPart> {
    parts
        .iter()
        .map(|p| {
            let k = p.kind().unwrap_or(0);
            let sub = || p.sort_field().and_then(&field);
            let kind = match k {
                PART_TITLE_HEADER => PartKind::TitleHeader,
                PART_HEADER => PartKind::Header,
                PART_LEADING_SUMMARY => PartKind::LeadingGrandSummary,
                PART_BODY => PartKind::Body,
                PART_FOOTER => PartKind::Footer,
                PART_TITLE_FOOTER => PartKind::TitleFooter,
                PART_TRAILING_SUMMARY => PartKind::GrandSummary,
                PART_SUB_SUMMARY_ABOVE => {
                    sub().map_or(PartKind::Other(k), PartKind::LeadingSubSummary)
                }
                PART_SUB_SUMMARY_BELOW => {
                    sub().map_or(PartKind::Other(k), PartKind::TrailingSubSummary)
                }
                _ => PartKind::Other(k),
            };
            ReportPart {
                kind,
                height: p.height().unwrap_or(0.0),
                options: p.options(),
                every: p.every(),
            }
        })
        .collect()
}

/// A sub-summary to print, with the found set's groups by its field.
struct Sub<'a> {
    /// Its index in the parts.
    part: usize,
    field: &'a str,
    leading: bool,
    /// Its sort key's position.
    level: usize,
    groups: Vec<Range<usize>>,
}

/// The pages being filled.
struct Pages<'a> {
    parts: &'a [ReportPart],
    setup: &'a PageSetup,
    pages: Vec<Page>,
    /// Occurrences placed, by part index.
    count: Vec<u64>,
    /// « Saut de page après *n* »: the next part starts a page.
    pending: bool,
    /// Pages holding a part that restarts the numbering.
    restart: Vec<bool>,
    /// The text lines of a placed part ([`paginate_lines`]).
    lines: &'a dyn Fn(&Placed) -> Vec<(f64, f64)>,
}

impl Pages<'_> {
    fn part(&self, k: &PartKind) -> Option<usize> {
        self.parts.iter().position(|p| &p.kind == k)
    }

    /// The header of page `n`: page 1 has the title header when there is one.
    fn header(&self, n: usize) -> Option<(Placed, f64)> {
        match self.part(&PartKind::TitleHeader).filter(|_| n == 1) {
            Some(i) => Some((Placed::TitleHeader, self.parts[i].height)),
            None => Some((
                Placed::Header,
                self.parts[self.part(&PartKind::Header)?].height,
            )),
        }
    }

    /// The footer of page `n`, likewise.
    fn footer(&self, n: usize) -> Option<(Placed, f64)> {
        match self.part(&PartKind::TitleFooter).filter(|_| n == 1) {
            Some(i) => Some((Placed::TitleFooter, self.parts[i].height)),
            None => Some((
                Placed::Footer,
                self.parts[self.part(&PartKind::Footer)?].height,
            )),
        }
    }

    /// Where records stop on page `n`: above its footer.
    fn limit(&self, n: usize) -> f64 {
        self.setup.bottom() - self.footer(n).map_or(0.0, |f| f.1)
    }

    fn new_page(&mut self) {
        let number = self.pages.len() + 1;
        let parts = self
            .header(number)
            .map(|(placed, height)| PlacedPart {
                placed,
                y: self.setup.top(),
                height,
                from: 0.0,
                clip: height,
            })
            .into_iter()
            .collect();
        self.pages.push(Page {
            number,
            printed: number,
            parts,
        });
        self.restart.push(false);
    }

    /// Places an occurrence of part `i`; `brk` starts a new page unless
    /// this one is empty. A part allowed to break is cut at the limit
    /// (v1.4 §2.7), raised to the top of a line crossing it (v1.7).
    fn place(&mut self, placed: Placed, i: usize, brk: bool) {
        let p = &self.parts[i];
        let mut brk = brk || std::mem::take(&mut self.pending);
        let mut from = 0.0;
        loop {
            let Some(page) = self.pages.last() else {
                return;
            };
            let alone = page
                .parts
                .iter()
                .all(|x| matches!(x.placed, Placed::Header | Placed::TitleHeader));
            if std::mem::take(&mut brk) && !alone {
                self.new_page();
                continue;
            }
            let rest = p.height - from;
            let room = self.limit(page.number) - next_y(page, self.setup);
            // v1.8 PR18: a part that does not fit on a page holding only
            // its header is cut anyway, option 64 or not. A header that
            // leaves no room at all lets the part overflow instead of
            // looping (🔸).
            let height = if rest <= room || (alone && room <= 0.0) {
                rest
            } else if (p.allows_break() || alone) && room > 0.0 {
                let cut = from + room;
                (self.lines)(&placed)
                    .iter()
                    .filter(|&&(top, bottom)| top > from && top < cut && bottom > cut)
                    .fold(cut, |c, l| c.min(l.0))
                    - from
            } else {
                self.new_page();
                continue;
            };
            let Some(page) = self.pages.last_mut() else {
                return;
            };
            let y = next_y(page, self.setup);
            page.parts.push(PlacedPart {
                placed: placed.clone(),
                y,
                height,
                from,
                clip: if height < rest { room } else { height },
            });
            from += height;
            if from >= p.height || p.discards_remainder() {
                break;
            }
            self.new_page();
        }
        self.count[i] += 1;
        if p.break_after()
            .is_some_and(|n| self.count[i].is_multiple_of(n))
        {
            self.pending = true;
        }
        if p.restarts_page_numbers()
            && let Some(r) = self.restart.last_mut()
        {
            *r = true;
        }
    }

    /// The footers, and the printed numbers.
    fn finish(mut self) -> Vec<Page> {
        let footers: Vec<_> = self.pages.iter().map(|p| self.footer(p.number)).collect();
        for (p, f) in self.pages.iter_mut().zip(footers) {
            if let Some((placed, height)) = f {
                p.parts.push(PlacedPart {
                    placed,
                    y: self.setup.bottom() - height,
                    height,
                    from: 0.0,
                    clip: height,
                });
            }
        }
        for k in 1..self.pages.len() {
            self.pages[k].printed = if self.restart[k - 1] {
                1
            } else {
                self.pages[k - 1].printed + 1
            };
        }
        self.pages
    }
}

/// Splits `found` into pages (module notes). An empty found set gives one
/// page with its headers, grand summaries and footer (🔸). No text line
/// is known: a cut is never raised ([`paginate_lines`]).
pub fn paginate<T: Table + ?Sized>(
    parts: &[ReportPart],
    table: &T,
    found: &FoundSet,
    setup: &PageSetup,
) -> Vec<Page> {
    paginate_lines(parts, table, found, setup, &|_| Vec::new())
}

/// [`paginate`], `lines` giving the text lines (top, bottom) of a placed
/// part, from the part's top, as its texts are laid out (v1.7 PR14): a
/// cut is raised to the top of the highest line crossing it.
pub fn paginate_lines<T: Table + ?Sized>(
    parts: &[ReportPart],
    table: &T,
    found: &FoundSet,
    setup: &PageSetup,
    lines: &dyn Fn(&Placed) -> Vec<(f64, f64)>,
) -> Vec<Page> {
    let records = &found.records;
    // Sub-summaries with their groups; none when the found set is not
    // sorted by their field. In sort order (v1.3 §2.6).
    let keys = sort_keys(found);
    let mut subs: Vec<Sub> = parts
        .iter()
        .enumerate()
        .filter_map(|(part, p)| {
            let (field, leading) = match &p.kind {
                PartKind::LeadingSubSummary(f) => (f.as_str(), true),
                PartKind::TrailingSubSummary(f) => (f.as_str(), false),
                _ => return None,
            };
            Some(Sub {
                part,
                field,
                leading,
                level: keys.iter().position(|k| k.field == field)?,
                groups: groups(table, records, keys, field)?,
            })
        })
        .collect();
    subs.sort_by_key(|s| s.level);

    let mut pages = Pages {
        parts,
        setup,
        pages: Vec::new(),
        count: vec![0; parts.len()],
        pending: false,
        restart: Vec::new(),
        lines,
    };
    pages.new_page();
    if let Some(i) = pages.part(&PartKind::LeadingGrandSummary) {
        pages.place(Placed::LeadingGrandSummary, i, false);
    }
    // The sub-summaries on one side of record `i`.
    let place_subs = |i: usize, r: RecordId, leading: bool, pages: &mut Pages| {
        // v1.4 §2.7: trailing ones innermost first.
        let side = subs.iter().filter(|s| s.leading == leading);
        let order: Vec<&Sub> = if leading {
            side.collect()
        } else {
            side.rev().collect()
        };
        for s in order {
            let at = |g: &Range<usize>| if leading { g.start } else { g.end - 1 };
            if let Ok(n) = s.groups.binary_search_by_key(&i, at) {
                let placed = Placed::SubSummary {
                    field: s.field.to_string(),
                    record: r,
                    leading,
                };
                let brk = parts[s.part].page_break_before() && n > 0;
                pages.place(placed, s.part, brk);
            }
        }
    };
    let body = pages.part(&PartKind::Body);
    for (i, &r) in records.iter().enumerate() {
        place_subs(i, r, true, &mut pages);
        if let Some(b) = body {
            pages.place(Placed::Body(r), b, false);
        }
        place_subs(i, r, false, &mut pages);
    }
    if let Some(i) = pages.part(&PartKind::GrandSummary) {
        pages.place(Placed::GrandSummary, i, false);
    }
    pages.finish()
}

/// Where the next part goes: below the last one.
fn next_y(page: &Page, setup: &PageSetup) -> f64 {
    page.parts.last().map_or(setup.top(), |p| p.y + p.height)
}

/// Text widths for sliding: fonts are out of scope, so the caller
/// measures. Any `Fn(&str) -> f64` is one.
pub trait Measure {
    fn width(&self, text: &str) -> f64;
}

impl<F: Fn(&str) -> f64> Measure for F {
    fn width(&self, text: &str) -> f64 {
        self(text)
    }
}

/// An object as printed: its id and bounds, in layout coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Drawn {
    pub id: u32,
    pub bounds: Bounds,
}

/// The objects of one placed part as printed (§2.5), in input order:
/// - one hidden when printing is not drawn, and keeps its place: the
///   others do not slide into its space (🔸, as observed);
/// - one that slides left shrinks to its content's width (`content`,
///   measured by `measure`, never wider than it was; unchanged when
///   `content` gives `None`), and moves with its nearest left neighbour
///   (vertically overlapping) keeping the original gap.
///
/// Objects without bounds are skipped.
pub fn print_objects<'a>(
    objects: impl IntoIterator<Item = &'a Object>,
    content: impl Fn(&Object) -> Option<String>,
    measure: &dyn Measure,
) -> Vec<Drawn> {
    let objs: Vec<(&Object, Bounds)> = objects
        .into_iter()
        .filter_map(|o| Some((o, o.bounds?)))
        .collect();
    let mut order: Vec<usize> = (0..objs.len()).collect();
    order.sort_by(|&a, &b| objs[a].1.left.total_cmp(&objs[b].1.left));
    let mut new: Vec<Bounds> = objs.iter().map(|o| o.1).collect();
    for (k, &i) in order.iter().enumerate() {
        let (o, orig) = objs[i];
        if !o.slides_left() || o.hidden_when_printing() {
            continue;
        }
        let mut b = orig;
        if let Some(t) = content(o) {
            b.right = b.left + measure.width(&t).min(orig.right - orig.left);
        }
        // ponytail: O(n²) neighbour scan; a part holds a few objects.
        let left = order[..k]
            .iter()
            .filter(|&&j| {
                let n = objs[j].1;
                n.right <= orig.left && n.top < orig.bottom && orig.top < n.bottom
            })
            .max_by(|&&a, &&b| objs[a].1.right.total_cmp(&objs[b].1.right));
        if let Some(&j) = left {
            let dx = new[j].right - objs[j].1.right;
            b.left += dx;
            b.right += dx;
        }
        new[i] = b;
    }
    objs.iter()
        .zip(new)
        .filter(|(o, _)| !o.0.hidden_when_printing())
        .map(|(o, bounds)| Drawn { id: o.0.id, bounds })
        .collect()
}
