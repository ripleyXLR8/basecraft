//! STO-03b v1.1: key order, index pages, lookup, and building a tree.
//!
//! - Full keys are [`FullKey`]s; their `Ord` is the §2.1 rule. Leaf
//!   *items* (values and node markers, STO-03c §2.1) are ordered by
//!   [`ItemKey`].
//! - [`index_entries`]: an index page as (start, child page) entries
//!   (§2.3); an index that pops with `40` is refused (STO-03c rule 4);
//!   [`lookup`]: the §2.6 descent from page 1 to a leaf;
//!   [`scan`] / [`scan_items`]: every leaf entry or item in ascending
//!   order, from the lowest leaf named by the index (§2.2, STO-03c §2.3).
//! - [`check_root`] and [`referenced_pages`]: the opening checks used by
//!   [`crate::header::Header::open`] (§2.7 answers 5 and 6).
//! - [`build`] / [`build_items`]: a whole file from sorted entries or
//!   items, written with the STO-03c rules ([`crate::update`]).
//!
//! Choices where the spec is silent are marked "spec silent".

use crate::header::{Damage, Header, HeaderError};
use crate::pages::{KIND_LEAF, Page, ROOT_PAGE, ascending_from, page_count};
use crate::stream::{
    EncodeError, Event, FileError, FullKey, Instr, Key, decode, decode_index, encode_event,
};
use crate::update::Layout;

/// Sentinel mode `01`: from the start of the current path.
pub const SENTINEL_FROM: u8 = 0x01;
/// Sentinel mode `FF` 🔸: after the end of the current path.
pub const SENTINEL_AFTER: u8 = 0xFF;

/// What a leaf item is (STO-03c §2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ItemKind {
    /// A node marker `80`: declares the node at its path.
    Marker,
    /// A value instruction.
    Value,
}

/// The place of a leaf item in key order (STO-03c §2.1): a value's full
/// key, or a marker's path, then the kind. A marker at path P sorts before
/// every entry and sub-node of P; spec silent on a value whose full key is
/// P itself, chosen: the marker first, so that the sentinel separator on P
/// (rule 1, "the smallest full key that starts with P") stays ≤ that value.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ItemKey {
    pub full: FullKey,
    pub kind: ItemKind,
}

impl ItemKey {
    pub fn value(full: FullKey) -> Self {
        Self {
            full,
            kind: ItemKind::Value,
        }
    }

    pub fn marker(path: Vec<Key>) -> Self {
        Self {
            full: path,
            kind: ItemKind::Marker,
        }
    }

    /// The path the item sits in: a value's path, or a marker's own path.
    pub fn path(&self) -> &[Key] {
        match self.kind {
            ItemKind::Marker => &self.full,
            ItemKind::Value => self.full.split_last().map_or(&[], |(_, p)| p),
        }
    }

    /// The separator of a page whose first item this is (STO-03c rule 1):
    /// an exact key for a value, a `01` sentinel on P for a marker at P.
    pub fn start(&self) -> Start {
        match self.kind {
            ItemKind::Value => Start::Key(self.full.clone()),
            ItemKind::Marker => Start::Sentinel {
                path: self.full.clone(),
                mode: SENTINEL_FROM,
            },
        }
    }
}

/// A leaf item: its key and, for a value, its bytes (empty for a marker).
pub type Item = (ItemKey, Vec<u8>);

/// Where an index entry's child starts (§2.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// A real key: the child's first full key.
    Key(FullKey),
    /// A sentinel on `path`, mode [`SENTINEL_FROM`] or [`SENTINEL_AFTER`].
    Sentinel { path: Vec<Key>, mode: u8 },
}

impl Start {
    /// The empty sentinel `1B 00 01` on the empty path: the first entry of
    /// page 1 and of the lowest page of every index level (STO-03c rule 3).
    pub const LOWEST: Start = Start::Sentinel {
        path: Vec::new(),
        mode: SENTINEL_FROM,
    };

    /// True when this start is ≤ `k` (§2.6 step 3). A `01` sentinel on P
    /// stands for P itself, the smallest full key that starts with P; an
    /// `FF` sentinel (🔸 reading) is ≤ every key above all keys starting
    /// with P.
    pub fn le(&self, k: &[Key]) -> bool {
        match self {
            Self::Key(s) => s.as_slice() <= k,
            Self::Sentinel { path, mode } if *mode == SENTINEL_FROM => path.as_slice() <= k,
            Self::Sentinel { path, .. } => k > path.as_slice() && !k.starts_with(path),
        }
    }

    /// [`Start::le`] for an item: a real key stands for the value with that
    /// full key, a `01` sentinel on P for the marker at P.
    pub fn le_item(&self, item: &ItemKey) -> bool {
        match self {
            Self::Key(s) => (s.as_slice(), ItemKind::Value) <= (item.full.as_slice(), item.kind),
            _ => self.le(&item.full),
        }
    }

    /// The full key, or the sentinel's path.
    pub fn key(&self) -> &[Key] {
        match self {
            Self::Key(k) | Self::Sentinel { path: k, .. } => k,
        }
    }
}

/// One child entry of an index page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    pub start: Start,
    pub child: u32,
    /// Offset of the instruction in the page's data.
    pub offset: usize,
}

/// Decodes index page `page` (kind ≥ 1) into its child entries, in stream
/// order: each 4-byte value is a child page number, each sentinel too
/// (§2.3). Any other value, or a sentinel mode other than `01`/`FF`, is
/// damage (spec silent: "all index entries hold a page number"). A `40`
/// pop is refused with [`FileError::IndexPop`] (STO-03c rule 4, T1: this
/// replaces v1.0's "accept both"); a `80` is ignored.
pub fn index_entries(page: &Page<'_>) -> Result<Vec<IndexEntry>, FileError> {
    entries_of(page, false)
}

/// [`index_entries`], accepting `40` pops when `pops` is set (for
/// [`crate::update::check_layout`], which reports them).
pub(crate) fn entries_of(page: &Page<'_>, pops: bool) -> Result<Vec<IndexEntry>, FileError> {
    let n = page.number();
    let instrs = decode_index(page.data()).map_err(|error| FileError::Stream { page: n, error })?;
    let mut out = Vec::new();
    for i in instrs {
        let bad = FileError::Entry {
            page: n,
            offset: i.offset,
        };
        let (start, child) = match i.event {
            Event::Value { key, value, .. } => {
                let b: [u8; 4] = value.as_slice().try_into().map_err(|_| bad)?;
                let mut full = i.path;
                full.push(key);
                (Start::Key(full), u32::from_be_bytes(b))
            }
            Event::Sentinel { mode, page, .. } => {
                if mode != SENTINEL_FROM && mode != SENTINEL_AFTER {
                    return Err(bad);
                }
                (Start::Sentinel { path: i.path, mode }, page)
            }
            Event::Pop if !pops => {
                return Err(FileError::IndexPop {
                    page: n,
                    offset: i.offset,
                });
            }
            _ => continue,
        };
        out.push(IndexEntry {
            start,
            child,
            offset: i.offset,
        });
    }
    Ok(out)
}

/// A leaf page's entries: (full key, value), in stream order.
pub fn leaf_entries(page: &Page<'_>) -> Result<Vec<(FullKey, Vec<u8>)>, FileError> {
    Ok(leaf_items(page)?
        .into_iter()
        .filter(|(k, _)| k.kind == ItemKind::Value)
        .map(|(k, v)| (k.full, v))
        .collect())
}

/// A leaf page's items (STO-03c §2.1): its values and node markers, in
/// stream order. Flags on leaf values are ignored (spec silent).
pub fn leaf_items(page: &Page<'_>) -> Result<Vec<Item>, FileError> {
    let instrs = decode(page.data()).map_err(|error| FileError::Stream {
        page: page.number(),
        error,
    })?;
    // The decoded stream is not kept: its paths and values move.
    Ok(instrs
        .into_iter()
        .filter_map(|i| match i.event {
            Event::Value { key, value, .. } => {
                let mut full = i.path;
                full.push(key);
                Some((ItemKey::value(full), value))
            }
            Event::Marker => Some((ItemKey::marker(i.path), Vec::new())),
            _ => None,
        })
        .collect())
}

/// The items of a decoded leaf stream ([`leaf_items`]).
pub(crate) fn stream_items(instrs: &[Instr]) -> Vec<Item> {
    instrs
        .iter()
        .filter_map(|i| match &i.event {
            Event::Value { key, value, .. } => {
                let mut full = i.path.clone();
                full.push(key.clone());
                Some((ItemKey::value(full), value.clone()))
            }
            Event::Marker => Some((ItemKey::marker(i.path.clone()), Vec::new())),
            _ => None,
        })
        .collect()
}

/// The index entries that name the leaves, in key order: page 1's, or
/// those of the index pages below it down to level 1 (§2.3, §2.4).
pub fn leaf_starts(file: &[u8]) -> Result<Vec<(Start, u32)>, FileError> {
    let root = Page::read(file, ROOT_PAGE)?;
    let mut kind = root.kind();
    let mut pages = vec![root];
    let mut seen = vec![false; page_count(file)];
    loop {
        let mut level = Vec::new();
        for p in &pages {
            level.extend(index_entries(p)?.into_iter().map(|e| (e.start, e.child)));
        }
        if kind <= 1 {
            return Ok(level);
        }
        kind -= 1;
        pages = Vec::new();
        for &(_, c) in &level {
            let p = Page::read(file, c)?;
            if p.kind() != kind {
                return Err(FileError::Level {
                    page: c,
                    kind: p.kind(),
                    expected: kind,
                });
            }
            // Named twice, its entries would double at each level.
            if std::mem::replace(&mut seen[c as usize], true) {
                return Err(FileError::Shared { page: c });
            }
            pages.push(p);
        }
    }
}

/// The items under `prefix` (its marker, its values and every sub-node),
/// in ascending order: the §2.6 descent to the leaf that would hold the
/// marker at `prefix`, then the leaf chain upwards while items start with
/// it. Reads only those leaves, not the whole file.
pub fn scan_under(file: &[u8], prefix: &[Key]) -> Result<Vec<Item>, FileError> {
    let first = ItemKey::marker(prefix.to_vec());
    let mut page = Page::read(file, ROOT_PAGE)?;
    while page.kind() != KIND_LEAF {
        let entries = index_entries(&page)?;
        let e = entries
            .iter()
            .rev()
            .find(|e| e.start.le_item(&first))
            .or(entries.first())
            .ok_or(FileError::Entry {
                page: page.number(),
                offset: 0,
            })?;
        page = child_page(file, &page, e.child)?;
    }
    let mut out = Vec::new();
    for p in ascending_from(file, page.number(), KIND_LEAF) {
        for (k, v) in leaf_items(&Page::read(file, p.number())?)? {
            if k.full.starts_with(prefix) {
                out.push((k, v));
            } else if k > first {
                return Ok(out);
            }
        }
    }
    Ok(out)
}

/// [`scan_under`] for each of `prefixes`, in one pass: the same items, and
/// the same error, as calling it for each, but every index page and leaf
/// is decoded once for the whole batch rather than once per prefix (a
/// save of many records reads the same few leaves for neighbouring
/// records).
///
/// ponytail: the leaf cache is dropped past 256 leaves; prefixes in key
/// order (records by id) hit it best.
pub fn scan_under_each(file: &[u8], prefixes: &[Vec<Key>]) -> Result<Vec<Vec<Item>>, FileError> {
    use std::collections::HashMap;
    let mut index: HashMap<u32, Vec<IndexEntry>> = HashMap::new();
    let mut leaves: HashMap<u32, Vec<Item>> = HashMap::new();
    let mut out = Vec::with_capacity(prefixes.len());
    for prefix in prefixes {
        let first = ItemKey::marker(prefix.clone());
        let mut page = Page::read(file, ROOT_PAGE)?;
        while page.kind() != KIND_LEAF {
            let entries = match index.entry(page.number()) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => e.insert(index_entries(&page)?),
            };
            let e = entries
                .iter()
                .rev()
                .find(|e| e.start.le_item(&first))
                .or(entries.first())
                .ok_or(FileError::Entry {
                    page: page.number(),
                    offset: 0,
                })?;
            page = child_page(file, &page, e.child)?;
        }
        let mut found = Vec::new();
        'chain: for p in ascending_from(file, page.number(), KIND_LEAF) {
            let n = p.number();
            if !leaves.contains_key(&n) {
                if leaves.len() >= 256 {
                    leaves.clear();
                }
                leaves.insert(n, leaf_items(&Page::read(file, n)?)?);
            }
            for (k, v) in &leaves[&n] {
                if k.full.starts_with(prefix) {
                    found.push((k.clone(), v.clone()));
                } else if *k > first {
                    break 'chain;
                }
            }
        }
        out.push(found);
    }
    Ok(out)
}

/// Reads `child` as a child of `parent`: it must have the parent's kind
/// minus 1 (§2.3).
pub(crate) fn child_page<'a>(
    file: &'a [u8],
    parent: &Page<'_>,
    child: u32,
) -> Result<Page<'a>, FileError> {
    let c = Page::read(file, child)?;
    if c.kind().checked_add(1) != Some(parent.kind()) {
        return Err(FileError::Level {
            page: c.number(),
            kind: c.kind(),
            expected: parent.kind().saturating_sub(1),
        });
    }
    Ok(c)
}

/// The §2.6 lookup: from page 1, take the last index entry whose start is
/// ≤ (path, key), down to a leaf, then search the leaf. Every page on the
/// way is checked with [`Page::read`], and each child must have its
/// parent's kind minus 1 (§2.3). `Ok(None)` when the key is absent.
pub fn lookup(file: &[u8], path: &[Key], key: &[u8]) -> Result<Option<Vec<u8>>, FileError> {
    let mut full = path.to_vec();
    full.push(key.to_vec());
    let mut page = Page::read(file, ROOT_PAGE)?;
    while page.kind() != KIND_LEAF {
        let entries = index_entries(&page)?;
        let Some(e) = entries.iter().rev().find(|e| e.start.le(&full)) else {
            return Ok(None);
        };
        page = child_page(file, &page, e.child)?;
    }
    Ok(leaf_entries(&page)?
        .into_iter()
        .find(|(k, _)| *k == full)
        .map(|(_, v)| v))
}

/// The leaf with the lowest keys: from page 1, the first entry of each
/// index page down to a leaf. Any page may be that leaf (STO-03c §2.3).
pub fn lowest_leaf(file: &[u8]) -> Result<u32, FileError> {
    let mut page = Page::read(file, ROOT_PAGE)?;
    while page.kind() != KIND_LEAF {
        let first = index_entries(&page)?.first().map(|e| e.child);
        let child = first.ok_or(FileError::Entry {
            page: page.number(),
            offset: 0,
        })?;
        page = child_page(file, &page, child)?;
    }
    Ok(page.number())
}

/// Every leaf entry in ascending key order: the lowest leaf, then the
/// previous links (§2.2), each page checked with [`Page::read`].
pub fn scan(file: &[u8]) -> Result<Vec<(FullKey, Vec<u8>)>, FileError> {
    Ok(scan_items(file)?
        .into_iter()
        .filter(|(k, _)| k.kind == ItemKind::Value)
        .map(|(k, v)| (k.full, v))
        .collect())
}

/// [`scan`] with the node markers (STO-03c §2.1).
pub fn scan_items(file: &[u8]) -> Result<Vec<Item>, FileError> {
    let mut out = Vec::new();
    for page in ascending_from(file, lowest_leaf(file)?, KIND_LEAF) {
        out.extend(leaf_items(&Page::read(file, page.number())?)?);
    }
    Ok(out)
}

/// Every child page named by the index, from page 1 down through the
/// index pages (§2.7 answer 5), possibly with pages that do not exist.
/// The children of a page of kind ≥ 2 are index pages and are read in
/// turn (§2.3); a missing one is listed, not read. Pages are read
/// unchecked (`Page::at`): only a stream that cannot be decoded, or a `40`
/// pop (STO-03c rule 4), is an error.
pub fn referenced_pages(file: &[u8]) -> Result<Vec<u32>, FileError> {
    let (mut out, mut todo, mut seen) = (Vec::new(), vec![ROOT_PAGE], vec![ROOT_PAGE]);
    while let Some(p) = todo.pop() {
        let Some(page) = Page::at(file, p) else {
            continue;
        };
        for e in index_entries(&page)? {
            out.push(e.child);
            if page.kind() >= 2 && !seen.contains(&e.child) {
                seen.push(e.child);
                todo.push(e.child);
            }
        }
    }
    Ok(out)
}

impl From<FileError> for HeaderError {
    /// A missing page, or an index that pops with `40` (STO-03c T1), is
    /// *access permissions*; any other damage is *needs recovery* (STO-02
    /// §2.5).
    fn from(e: FileError) -> Self {
        match e {
            FileError::Page(e) => e.into(),
            FileError::IndexPop { .. } => Self::Damaged(Damage::AccessPermissions),
            _ => Self::Damaged(Damage::NeedsRecovery),
        }
    }
}

/// The page-1 check of §2.7 answer 6, after STO-01/STO-02's own checks:
/// page 1 must decode as an index whose first instruction is a `01`
/// sentinel on the empty path (Z1), and that sentinel must name the page
/// with the lowest keys (Z3). The spec (v1.1) does not know which check
/// fails in Z3 and finds these consistent with it: the named page must
/// have kind (page 1's kind − 1), must decode, and its last item must be
/// below page 1's second entry. A named page that is missing is left to the
/// missing-pages check. The other entries are not checked (Z2). An index
/// that pops with `40` is *access permissions* (STO-03c rule 4).
pub fn check_root(file: &[u8]) -> Result<(), HeaderError> {
    let recover = HeaderError::Damaged(Damage::NeedsRecovery);
    let root = Page::at(file, ROOT_PAGE).ok_or(recover)?;
    let entries = index_entries(&root)?;
    let first = entries.first().ok_or(recover)?;
    if first.offset != 0 || first.start != Start::LOWEST {
        return Err(recover);
    }
    let Some(child) = Page::at(file, first.child) else {
        return Ok(());
    };
    if child.kind().checked_add(1) != Some(root.kind()) {
        return Err(recover);
    }
    let last = if child.kind() == KIND_LEAF {
        leaf_items(&child).map_err(|_| recover)?.pop().map(|e| e.0)
    } else {
        let e = index_entries(&child)?;
        e.last().map(|e| match &e.start {
            Start::Key(k) => ItemKey::value(k.clone()),
            Start::Sentinel { path, .. } => ItemKey::marker(path.clone()),
        })
    };
    match (entries.get(1), last) {
        (Some(next), Some(last)) if next.start.le_item(&last) => Err(recover),
        _ => Ok(()),
    }
}

pub(crate) fn lcp(a: &[Key], b: &[Key]) -> usize {
    a.iter().zip(b).take_while(|(x, y)| x == y).count()
}

pub(crate) fn push(out: &mut Vec<u8>, key: &[u8], flags: u8) -> Result<(), EncodeError> {
    encode_event(
        out,
        &Event::Push {
            key: key.to_vec(),
            flags,
        },
    )
}

/// One entry to write in an index page: the path, the key (`None` for a
/// sentinel of mode `mode`) and the child page.
struct IndexItem<'a> {
    path: &'a [Key],
    key: Option<&'a Key>,
    mode: u8,
    child: u32,
}

impl IndexItem<'_> {
    fn instr(&self, flags: u8) -> Result<Vec<u8>, EncodeError> {
        let mut out = Vec::new();
        let e = match self.key {
            None => Event::Sentinel {
                mode: self.mode,
                page: self.child,
                flags,
            },
            Some(k) => Event::Value {
                key: k.clone(),
                value: self.child.to_be_bytes().to_vec(),
                flags,
            },
        };
        encode_event(&mut out, &e)?;
        Ok(out)
    }
}

fn items_of(entries: &[(Start, u32)]) -> Result<Vec<IndexItem<'_>>, EncodeError> {
    let mut items = Vec::new();
    for (i, (start, child)) in entries.iter().enumerate() {
        items.push(match start {
            Start::Key(k) => {
                let (key, path) = k.split_last().ok_or(EncodeError::BadEntry(i))?;
                if key.is_empty() {
                    return Err(EncodeError::EmptyIndexKey);
                }
                IndexItem {
                    path,
                    key: Some(key),
                    mode: 0,
                    child: *child,
                }
            }
            Start::Sentinel { path, mode } => IndexItem {
                path,
                key: None,
                mode: *mode,
                child: *child,
            },
        });
    }
    Ok(items)
}

/// Index page data for `items`, popping with flags only (§2.3, STO-03c
/// rule 4: no `40`, no `80`): after each entry the path drops to its common
/// prefix with the next entry's path, and to empty after the last entry
/// (spec silent; the page-1 example of §2.3 pops to empty). A key is
/// pushed with flags when, at the entry where it is popped, its parent is
/// popped too.
///
/// ponytail: O(n²) in the entries of one page (≤ a few hundred).
fn encode_index(items: &[IndexItem<'_>]) -> Result<Vec<u8>, EncodeError> {
    let n = items.len();
    let t: Vec<usize> = (0..n)
        .map(|i| items.get(i + 1).map_or(0, |b| lcp(items[i].path, b.path)))
        .collect();
    let mut out = Vec::new();
    for (i, item) in items.iter().enumerate() {
        let from = if i == 0 { 0 } else { t[i - 1] };
        for (j, k) in item.path.iter().enumerate().skip(from) {
            let m = (i..n).find(|&m| t[m] <= j).unwrap_or(n - 1);
            push(&mut out, k, if t[m] < j { 0xC0 } else { 0 })?;
        }
        let flags = if item.path.len() > t[i] { 0xC0 } else { 0 };
        out.extend_from_slice(&item.instr(flags)?);
    }
    Ok(out)
}

/// One index page's data for `entries` (start, child page), written as
/// [`build`] writes index pages: flags only, the path popped to empty at
/// the end.
pub fn encode_entries(entries: &[(Start, u32)]) -> Result<Vec<u8>, EncodeError> {
    encode_index(&items_of(entries)?)
}

/// [`encode_entries`] for decoded entries. The §2.3 example of page 1 is
/// written this way, so `encode_index_page(&index_entries(&p)?)` gives
/// back such a page.
pub fn encode_index_page(entries: &[IndexEntry]) -> Result<Vec<u8>, EncodeError> {
    let e: Vec<(Start, u32)> = entries.iter().map(|e| (e.start.clone(), e.child)).collect();
    encode_entries(&e)
}

/// Greedy split of index entries into pages of at most `cap` bytes; a page
/// with a single entry may use the whole data area. Sizes do not depend on
/// flags or child numbers.
pub(crate) fn split_entries(
    entries: &[(Start, u32)],
    cap: usize,
) -> Result<Vec<std::ops::Range<usize>>, EncodeError> {
    let items = items_of(entries)?;
    let mut ranges: Vec<std::ops::Range<usize>> = Vec::new();
    let mut used = 0;
    for (i, item) in items.iter().enumerate() {
        let size = |from: &[Key]| -> Result<usize, EncodeError> {
            let mut b = Vec::new();
            for k in &item.path[lcp(from, item.path)..] {
                push(&mut b, k, 0)?;
            }
            Ok(b.len() + item.instr(0)?.len())
        };
        if let Some(r) = ranges.last_mut() {
            let s = size(items[i - 1].path)?;
            if used + s <= cap {
                used += s;
                r.end = i + 1;
                continue;
            }
        }
        used = size(&[])?;
        if used > crate::pages::DATA_LEN {
            return Err(EncodeError::DoesNotFit);
        }
        ranges.push(i..i + 1);
    }
    Ok(ranges)
}

/// Builds a whole file from `entries` (full key, value), which must be
/// strictly increasing under §2.1, with no empty full key: [`build_items`]
/// with values only and full pages.
pub fn build(header: Header, entries: &[(FullKey, Vec<u8>)]) -> Result<Vec<u8>, EncodeError> {
    let items: Vec<Item> = entries
        .iter()
        .map(|(k, v)| (ItemKey::value(k.clone()), v.clone()))
        .collect();
    build_items(header, &items, Layout::default())
}

/// Builds a whole file from `items`, strictly increasing under [`ItemKey`],
/// markers with empty values, values with a non-empty full key. Values
/// longer than a page must be sliced first ([`crate::stream::slice_value`]).
///
/// Layout (STO-03c §2.2 rules 1–5; spec silent on the rest, STO-03c §2.3):
/// - leaves filled greedily up to `layout.leaf` bytes, lowest keys in page
///   2, then pages 3, 4, … in ascending order; an empty file gets one empty
///   leaf. Each leaf restates the path of its first item and ends with the
///   pops down to the common prefix with the next leaf's path (rule 2);
/// - each index level: one entry per child, its first item's separator
///   (rule 1), except the empty sentinel for the lowest child (rule 3);
///   pages filled greedily up to `layout.index` bytes and numbered after
///   the level below; levels are added until one page holds them all, and
///   that page is page 1, with kind = its level (§2.3);
/// - each level's chain in descending order, the lowest page last (§2.5);
///   page 1 outside any chain, its 0x08 field N − 1 (STO-02 §2.2);
/// - every page stamped with the next value of `header`'s counter, in
///   page order, and page 0 written with the final counter and flag `AC`.
pub fn build_items(header: Header, items: &[Item], layout: Layout) -> Result<Vec<u8>, EncodeError> {
    crate::update::build(header, items, layout)
}
