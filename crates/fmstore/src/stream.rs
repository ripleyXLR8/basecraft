//! STO-03a v1.2: the instruction stream of a page's data area.
//!
//! - [`decode`] (leaf pages) / [`decode_index`] (index pages, which add the
//!   7-byte sentinel): bytes → [`Instr`]s (event, byte offset and the path).
//!   Never panics; bad input gives a [`StreamError`] with the offset of the
//!   instruction.
//! - [`encode`] / [`encode_pages`]: events → bytes, always in the shortest
//!   form (STO-03b §2.7 answer 1), each page restating its path (§2.5).
//! - [`slice_value`] / [`reassemble`]: values stored as a node, a header
//!   under key `00` (12 or 8 bytes for text, 4 for binary, STO-04 §2.4) and
//!   1000-byte slices under keys 1, 2, …, with no empty last slice
//!   (STO-03b §2.7 answer 4, STO-03c X9).
//!
//! Flags are implicit pops (STO-03b §2.3); the decoder applies them in
//! every page. Values are raw bytes: text is not de-obfuscated (STO-04).
//! Choices where the spec is silent are marked "spec silent".

use std::collections::BTreeMap;
use std::fmt;

use crate::pages::PageError;

/// A key: 1, 2 or 3 bytes, or any length 0 … 255 in the length-prefixed
/// form (§2.3). Compared as bytes.
pub type Key = Vec<u8>;

/// A full key (STO-03b §2.1): the path followed by the value's own key.
/// `Vec<Key>`'s `Ord` is exactly the §2.1 rule: segment by segment,
/// unsigned bytes, a prefix before what it prefixes.
pub type FullKey = Vec<Key>;

/// Size of one slice of a large value (STO-03b §2.7 answer 4).
pub const SLICE_LEN: usize = 1000;

/// One instruction's effect (§2.2). `flags` is `op AND C0`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// Append `key` to the path. With flags, the key is the last child of
    /// its parent (STO-03b §2.3).
    Push { key: Key, flags: u8 },
    /// `40`: remove the last key; a no-op on an empty path (§2.5).
    Pop,
    /// `80`: node marker. Declares a node at the current path, even an
    /// empty one, without changing the path (v1.2, STO-03c §2.1).
    Marker,
    /// Store `value` under `key` inside the current path. With flags, the
    /// path is then popped (STO-03b §2.3).
    Value { key: Key, value: Vec<u8>, flags: u8 },
    /// Index pages only: `1B 00 mode PPPPPPPP` (STO-03b §2.3), child page
    /// `page`; mode `01` = from the start of the current path, `FF` 🔸 =
    /// after its end. Flags pop as for a value.
    Sentinel { mode: u8, page: u32, flags: u8 },
}

/// A decoded instruction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Instr {
    /// Offset of the op byte in the buffer given to the decoder.
    pub offset: usize,
    /// The op byte as read.
    pub op: u8,
    pub event: Event,
    /// For a value or sentinel, the path it is stored inside (before any
    /// implicit pop); for a push, the path including the new key; for a
    /// pop or marker, the path after it.
    pub path: Vec<Key>,
}

/// Value length of a §2.4 cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Len {
    Fixed(u8),
    L1,
    L2,
}
use Len::{Fixed, L1, L2};

/// §2.4 v1.1: one table for all four key forms, indexed by the low bits.
const LENGTHS: [Len; 8] = [
    Fixed(0),
    Fixed(1),
    Fixed(2),
    Fixed(4),
    Fixed(6),
    Fixed(8),
    L1,
    L2,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StreamErrorKind {
    /// A push op whose 3 low bits are not 0 (§2.2): an unknown base.
    UnknownOp(u8),
    /// The key or value runs past the end of the data (§2.7 step 5).
    Truncated,
    /// A path deeper than [`MAX_DEPTH`].
    TooDeep,
}

/// 🔸 Our own limit: the specs give no maximum, and the deepest path seen
/// is 8 (STO-03b). Every item holds its whole path, so without a limit one
/// damaged page would decode to about 100 MB.
pub const MAX_DEPTH: usize = 64;

/// *Damaged, needs recovery* (§2.7 step 5, STO-02 §2.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StreamError {
    /// Offset of the instruction's op byte.
    pub offset: usize,
    pub kind: StreamErrorKind,
}

impl fmt::Display for StreamError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "page stream at byte {}: {:?}", self.offset, self.kind)
    }
}

impl std::error::Error for StreamError {}

/// The current path, with each key's push flag (STO-03b §2.3).
#[derive(Debug, Clone, Default)]
struct PathState(Vec<(Key, u8)>);

impl PathState {
    fn apply(&mut self, e: &Event) {
        match e {
            Event::Push { key, flags } => self.0.push((key.clone(), *flags)),
            Event::Pop => {
                self.0.pop();
            }
            Event::Value { flags, .. } | Event::Sentinel { flags, .. } if *flags != 0 => {
                // Pop one key, and keep popping while the popped key was
                // pushed with flags.
                while let Some((_, f)) = self.0.pop() {
                    if f == 0 {
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    fn keys(&self) -> Vec<Key> {
        self.0.iter().map(|(k, _)| k.clone()).collect()
    }
}

/// The path after the whole of `instrs`, replayed with §2.2 and the
/// implicit pops of STO-03b §2.3.
pub fn end_path(instrs: &[Instr]) -> Vec<Key> {
    let mut path = PathState::default();
    for i in instrs {
        path.apply(&i.event);
    }
    path.keys()
}

/// The path a page restates: the keys of its leading pushes (§2.5).
pub fn restated_path(instrs: &[Instr]) -> Vec<Key> {
    instrs
        .iter()
        .map_while(|i| match &i.event {
            Event::Push { key, .. } => Some(key.clone()),
            _ => None,
        })
        .collect()
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        let s = self.buf.get(self.pos..self.pos.checked_add(n)?)?;
        self.pos += n;
        Some(s)
    }
    fn byte(&mut self) -> Option<u8> {
        self.take(1).map(|s| s[0])
    }
    fn key(&mut self, form: u8) -> Option<Key> {
        let n = match form {
            0 => 1,
            1 => 2,
            2 => 3,
            _ => usize::from(self.byte()?),
        };
        self.take(n).map(<[u8]>::to_vec)
    }
    fn value(&mut self, len: Len) -> Option<Vec<u8>> {
        let n = match len {
            Fixed(n) => usize::from(n),
            L1 => usize::from(self.byte()?),
            L2 => usize::from(u16::from_be_bytes([self.byte()?, self.byte()?])),
        };
        self.take(n).map(<[u8]>::to_vec)
    }
}

/// Decodes a leaf page's stream (kind 0), starting with an empty path
/// (§2.7 reader). `1B 00 …` reads as an empty key with a 4-byte value.
pub fn decode(stream: &[u8]) -> Result<Vec<Instr>, StreamError> {
    decode_with(stream, false)
}

/// Decodes an index page's stream (kind ≥ 1, page 1 included): as
/// [`decode`], plus the 7-byte sentinel `1B 00 xx PPPPPPPP` (§2.4), which
/// is an ordinary instruction (§2.5, V16).
pub fn decode_index(stream: &[u8]) -> Result<Vec<Instr>, StreamError> {
    decode_with(stream, true)
}

fn decode_with(stream: &[u8], index: bool) -> Result<Vec<Instr>, StreamError> {
    let mut r = Reader {
        buf: stream,
        pos: 0,
    };
    let mut path = PathState::default();
    let mut out = Vec::new();
    while r.pos < stream.len() {
        let offset = r.pos;
        let err = |kind| StreamError { offset, kind };
        let op = stream[r.pos];
        r.pos += 1;
        let (b, flags) = (op & 0x3F, op & 0xC0);
        let form = (b >> 3) & 3;
        let event = match op {
            0x40 => Event::Pop,
            0x80 => Event::Marker,
            _ if b & 0x20 != 0 => {
                if b & 7 != 0 {
                    return Err(err(StreamErrorKind::UnknownOp(op)));
                }
                if path.0.len() >= MAX_DEPTH {
                    return Err(err(StreamErrorKind::TooDeep));
                }
                let key = r.key(form).ok_or(err(StreamErrorKind::Truncated))?;
                Event::Push { key, flags }
            }
            _ if index && b == 0x1B && stream.get(r.pos) == Some(&0) => {
                let s = r.take(6).ok_or(err(StreamErrorKind::Truncated))?;
                Event::Sentinel {
                    mode: s[1],
                    page: u32::from_be_bytes([s[2], s[3], s[4], s[5]]),
                    flags,
                }
            }
            _ => {
                let key = r.key(form).ok_or(err(StreamErrorKind::Truncated))?;
                let value = r
                    .value(LENGTHS[usize::from(b & 7)])
                    .ok_or(err(StreamErrorKind::Truncated))?;
                Event::Value { key, value, flags }
            }
        };
        let stored = matches!(event, Event::Value { .. } | Event::Sentinel { .. });
        if stored {
            out.push(Instr {
                offset,
                op,
                event: event.clone(),
                path: path.keys(),
            });
        }
        path.apply(&event);
        if !stored {
            out.push(Instr {
                offset,
                op,
                event,
                path: path.keys(),
            });
        }
    }
    Ok(out)
}

/// Why an event cannot be encoded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EncodeError {
    /// A key longer than 255 bytes.
    KeyTooLong(usize),
    /// A value longer than 65 535 bytes (use [`slice_value`]).
    ValueTooLong(usize),
    /// Flags other than `00`, `40`, `80`, `C0`, or flags on a base-`00`
    /// value (STO-03b §2.7 answer 2: it would read as pop or marker).
    BadFlags(u8),
    /// One instruction, with the restated path, does not fit in a page.
    DoesNotFit,
    /// [`slice_value`]: more slices than the 2-byte slice keys can number.
    KeyOverflow,
    /// [`crate::tree::build`]: entry `i` has an empty full key or is not
    /// strictly above entry `i − 1` (STO-03b §2.6 writer).
    BadEntry(usize),
    /// [`crate::tree::build`]: a page would start with an entry whose own
    /// key is empty; its index entry `1B 00 …` would read as a sentinel.
    EmptyIndexKey,
    /// A leaf value with an empty key and 4 bytes: it would be written
    /// `1B 00 …`, the sentinel form, which never occurs in a leaf (STO-03c
    /// rule 5).
    SentinelInLeaf,
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "cannot encode: {self:?}")
    }
}

impl std::error::Error for EncodeError {}

/// Key form: the fixed form for 1–3 bytes, else length-prefixed.
fn key_form(key: &[u8]) -> Result<u8, EncodeError> {
    match key.len() {
        1 => Ok(0),
        2 => Ok(1),
        3 => Ok(2),
        n if n <= 255 => Ok(3),
        n => Err(EncodeError::KeyTooLong(n)),
    }
}

fn put_key(out: &mut Vec<u8>, form: u8, key: &[u8]) {
    if form == 3 {
        out.push(key.len() as u8); // ≤ 255, checked by key_form
    }
    out.extend_from_slice(key);
}

/// The shortest form (STO-03b §2.7 answer 1): fixed for 0, 1, 2, 4, 6, 8
/// bytes, L1 up to 255, L2 beyond.
fn low_bits(len: usize) -> Result<u8, EncodeError> {
    Ok(match len {
        0 => 0,
        1 => 1,
        2 => 2,
        4 => 3,
        6 => 4,
        8 => 5,
        3 | 5 | 7 | 9..=0xFF => 6,
        0x100..=0xFFFF => 7,
        n => return Err(EncodeError::ValueTooLong(n)),
    })
}

pub(crate) fn encode_event(out: &mut Vec<u8>, e: &Event) -> Result<(), EncodeError> {
    match e {
        Event::Pop => out.push(0x40),
        Event::Marker => out.push(0x80),
        Event::Push { key, flags } => {
            check_flags(*flags)?;
            let form = key_form(key)?;
            out.push(flags | 0x20 | (form << 3));
            put_key(out, form, key);
        }
        Event::Sentinel { mode, page, flags } => {
            check_flags(*flags)?;
            out.extend_from_slice(&[flags | 0x1B, 0, *mode]);
            out.extend_from_slice(&page.to_be_bytes());
        }
        Event::Value { key, value, flags } => {
            check_flags(*flags)?;
            let form = key_form(key)?;
            let low = low_bits(value.len())?;
            let base = (form << 3) | low;
            if base == 0 && *flags != 0 {
                return Err(EncodeError::BadFlags(*flags));
            }
            out.push(flags | base);
            put_key(out, form, key);
            match LENGTHS[usize::from(low)] {
                Fixed(_) => {}
                L1 => out.push(value.len() as u8),
                L2 => out.extend_from_slice(&(value.len() as u16).to_be_bytes()),
            }
            out.extend_from_slice(value);
        }
    }
    Ok(())
}

fn check_flags(flags: u8) -> Result<(), EncodeError> {
    if flags & 0x3F == 0 {
        Ok(())
    } else {
        Err(EncodeError::BadFlags(flags))
    }
}

/// Encodes events as one stream in the shortest forms. `decode(&encode(e)?)`
/// gives back the same events, except that a value with an empty key and
/// 4 bytes reads as a sentinel under [`decode_index`].
pub fn encode(events: &[Event]) -> Result<Vec<u8>, EncodeError> {
    let mut out = Vec::new();
    for e in events {
        encode_event(&mut out, e)?;
    }
    Ok(out)
}

/// Splits events into page data of at most `capacity` bytes each (4076
/// for a page, STO-02). Every page after the first starts with pushes
/// restating the path in effect, each key with its original flags (§2.5);
/// no instruction crosses a page. Pages do not pop back to an empty path
/// at their end (STO-03b §2.7 answer 3).
pub fn encode_pages(events: &[Event], capacity: usize) -> Result<Vec<Vec<u8>>, EncodeError> {
    let mut pages = vec![Vec::new()];
    let mut path = PathState::default();
    for e in events {
        let mut instr = Vec::new();
        encode_event(&mut instr, e)?;
        let last = pages.len() - 1;
        if pages[last].len() + instr.len() > capacity {
            let mut page = Vec::new();
            for (key, flags) in &path.0 {
                encode_event(
                    &mut page,
                    &Event::Push {
                        key: key.clone(),
                        flags: *flags,
                    },
                )?;
            }
            if page.len() + instr.len() > capacity {
                return Err(EncodeError::DoesNotFit);
            }
            pages.push(page);
        }
        let last = pages.len() - 1;
        pages[last].extend_from_slice(&instr);
        path.apply(e);
    }
    Ok(pages)
}

/// The key of slice `n` (STO-03b §2.7 answer 4): `00` is the header, 1 …
/// 127 one byte, 128 and above `8000 + (n − 128)` on two bytes.
pub fn slice_key(n: usize) -> Result<Key, EncodeError> {
    match n {
        0..=127 => Ok(vec![n as u8]),
        _ => match u16::try_from(n - 128) {
            Ok(v) if v <= 0x7FFF => Ok((0x8000 | v).to_be_bytes().to_vec()),
            _ => Err(EncodeError::KeyOverflow),
        },
    }
}

/// The header form of a value stored as a node (STO-03c §2.4, STO-04
/// §2.4). Integers are big-endian; the header is not XORed (STO-03b §2.7
/// observed it raw).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SliceHeader {
    /// 12 bytes: the byte length, the character count (UTF-16 units),
    /// then `00 00 00 04`: long texts (STO-04 §2.4).
    Text { chars: u32 },
    /// 8 bytes: the byte length and the character count: texts of at most
    /// 1 000 bytes whose byte length is not their character count.
    ShortText { chars: u32 },
    /// 4 bytes: the byte length alone: binary values (STO-04 §2.4).
    Length,
}

fn slice_header(len: u32, form: SliceHeader) -> Vec<u8> {
    let mut h = len.to_be_bytes().to_vec();
    match form {
        SliceHeader::Text { chars } => {
            h.extend_from_slice(&chars.to_be_bytes());
            h.extend_from_slice(&[0, 0, 0, 4]);
        }
        SliceHeader::ShortText { chars } => h.extend_from_slice(&chars.to_be_bytes()),
        SliceHeader::Length => {}
    }
    h
}

/// The header `v` as (byte length, header form), if it has one of the
/// three forms. A reader accepts either text form for any length (STO-04
/// §2.4: `ÿĀ`, 3 bytes, had the 12-byte form).
pub fn parse_header(v: &[u8]) -> Option<(usize, SliceHeader)> {
    let be = |i: usize| u32::from_be_bytes([v[i], v[i + 1], v[i + 2], v[i + 3]]);
    let form = match v.len() {
        4 => SliceHeader::Length,
        8 => SliceHeader::ShortText { chars: be(4) },
        12 if v[8..] == [0, 0, 0, 4] => SliceHeader::Text { chars: be(4) },
        _ => return None,
    };
    Some((be(0) as usize, form))
}

/// Splits a large value into value events, all in the same path: the
/// header under key `00`, then [`SLICE_LEN`]-byte slices under keys 1, 2,
/// …, the last one holding the remainder. A length that is a multiple of
/// 1000 gets no empty last slice (STO-03c X9). Spec silent, chosen: an
/// empty value is the header alone. Which values FileMaker slices, and
/// with which header, is left to the caller.
pub fn slice_value(value: &[u8], header: SliceHeader) -> Result<Vec<Event>, EncodeError> {
    let len = u32::try_from(value.len()).map_err(|_| EncodeError::ValueTooLong(value.len()))?;
    let mut out = vec![Event::Value {
        key: vec![0],
        value: slice_header(len, header),
        flags: 0,
    }];
    for (i, chunk) in value.chunks(SLICE_LEN).enumerate() {
        out.push(Event::Value {
            key: slice_key(i + 1)?,
            value: chunk.to_vec(),
            flags: 0,
        });
    }
    Ok(out)
}

/// A page that could not be read by a file-level walk.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileError {
    Page(PageError),
    Stream {
        page: u32,
        error: StreamError,
    },
    /// An index page's child whose kind is not the parent's minus 1
    /// (STO-03b §2.3).
    Level {
        page: u32,
        kind: u16,
        expected: u16,
    },
    /// An index page instruction at `offset` that is not a child entry: a
    /// value that is not 4 bytes, or a sentinel mode other than `01`/`FF`.
    Entry {
        page: u32,
        offset: usize,
    },
    /// An index page that pops with `40` (STO-03c rule 4, test T1): refused
    /// with the *access permissions* message.
    IndexPop {
        page: u32,
        offset: usize,
    },
    /// A page named by two index entries ([`crate::update`] needs a tree).
    Shared {
        page: u32,
    },
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Page(e) => e.fmt(f),
            Self::Stream { page, error } => write!(f, "page {page}: {error}"),
            Self::Level {
                page,
                kind,
                expected,
            } => write!(f, "page {page} has kind {kind}, expected {expected}"),
            Self::Entry { page, offset } => {
                write!(f, "page {page}: no child entry at byte {offset}")
            }
            Self::IndexPop { page, offset } => {
                write!(f, "index page {page}: pop `40` at byte {offset}")
            }
            Self::Shared { page } => write!(f, "page {page} is named twice by the index"),
        }
    }
}

impl std::error::Error for FileError {}

impl From<PageError> for FileError {
    fn from(e: PageError) -> Self {
        Self::Page(e)
    }
}

/// Full key → value view.
pub type View = BTreeMap<FullKey, Vec<u8>>;

/// Every entry of the leaf pages, in ascending order ([`crate::tree::scan`]),
/// with sliced values joined by [`join_slices`].
pub fn reassemble(file: &[u8]) -> Result<View, FileError> {
    let mut view: View = crate::tree::scan(file)?.into_iter().collect();
    join_slices(&mut view);
    Ok(view)
}

/// Joins sliced values in `view`: a header under key `00` (any
/// [`SliceHeader`] form) followed in the same path by slices 1 … n, each of
/// [`SLICE_LEN`] bytes except the last (1 … 1000 bytes: no empty last
/// slice), with no slice n + 1, adding up to exactly its byte length, is
/// replaced by the joined value (still under key `00`), and the slices are
/// dropped. Returns the full keys of the joined headers. Spec silent,
/// chosen: anything else, including a zero total or a header whose slices
/// do not add up, is kept as stored; a full key seen twice keeps the last.
pub fn join_slices(view: &mut View) -> Vec<FullKey> {
    let heads: Vec<(FullKey, usize)> = view
        .iter()
        .filter(|(k, _)| k.last() == Some(&vec![0]))
        .filter_map(|(k, v)| Some((k.clone(), parse_header(v)?.0)))
        .filter(|(_, total)| *total > 0)
        .collect();
    let mut done = Vec::new();
    for (head, total) in heads {
        let at = |n| -> Option<FullKey> {
            let mut full = head[..head.len() - 1].to_vec();
            full.push(slice_key(n).ok()?);
            Some(full)
        };
        let (mut joined, mut slices) = (Vec::new(), Vec::new());
        let mut n = 1;
        while joined.len() < total {
            let Some(full) = at(n) else { break };
            let Some(v) = view.get(&full) else { break };
            if v.is_empty() || v.len() > SLICE_LEN || joined.len() % SLICE_LEN != 0 {
                break;
            }
            joined.extend_from_slice(v);
            slices.push(full);
            n += 1;
        }
        let more = at(n).is_some_and(|k| view.contains_key(&k));
        if joined.len() == total && !more {
            for k in &slices {
                view.remove(k);
            }
            view.insert(head.clone(), joined);
            done.push(head);
        }
    }
    done
}
