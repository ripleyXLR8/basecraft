//! APP-11 v1.3 §2.3: styled field values.
//!
//! A value with at least one style attribute is a node under its field
//! key: `00` the 12-byte STO-04 header whose third word is 1 (character runs)
//! + 2 (paragraph runs) + 4 for a simple text ([`Styled::flags`]), `01`… the text (XOR-5A, unchanged by the
//!   style), and the sub-node `FF`: `01` the character runs, `02` the
//!   paragraph runs. A run table is R, R × (first character, style index),
//!   S, S × (use count, record length, record), all big-endian.
//!
//! - [`Styled`]: a text and its runs, one style per run (the tables are
//!   built on writing: styles in order of first use, with their counts).
//! - [`Styled::items`] / [`read`]: the node's leaf items, and back.
//! - Editing: [`Styled::apply_chars`], [`Styled::apply_paras`],
//!   [`Styled::splice`], [`Styled::fit`]. Character positions are counted
//!   in `char`s (🔸 FileMaker may count UTF-16 units; same in the BMP).

use std::ops::Range;
use std::sync::{Mutex, PoisonError};

use crate::stream::{EncodeError, FullKey, Key, SLICE_LEN, View, slice_at, slice_key};
use crate::tree::{Item, ItemKey};

/// The sub-node of the runs.
pub const RUNS: u8 = 0xFF;
/// Record length of a character style.
pub const CHAR_LEN: usize = 13;
/// Record length of a paragraph style without tab stops (APP-D3 R5: 9 bytes
/// more for each).
pub const PARA_LEN: usize = 36;

/// Mask bits of a character style (§2.3): which attributes it sets.
pub mod mask {
    pub const FONT: u16 = 0x0001;
    pub const SIZE: u16 = 0x0002;
    pub const COLOR: u16 = 0x0004;
    pub const BOLD: u16 = 0x0010;
    pub const ITALIC: u16 = 0x0020;
    pub const HIGHLIGHT: u16 = 0x0080;
    pub const UNDERLINE: u16 = 0x0100;
    pub const STRIKE: u16 = 0x0400;
    pub const UPPER: u16 = 0x1000;
    pub const SUPER: u16 = 0x2000;
    pub const SMALL_CAPS: u16 = 0x0800;
    /// *Condensé* / *Etendu* (v1.2).
    pub const WIDTH: u16 = 0x0200;
}

/// Face bits, the two face bytes read big-endian (§2.3: bold `01 00`,
/// strike-through `00 01`). The case is a 2-bit value (upper `10`, lower
/// `20`, title `30`); word and double underline do not set `04 00`.
pub mod face {
    pub const BOLD: u16 = 0x0100;
    pub const ITALIC: u16 = 0x0200;
    pub const UNDERLINE: u16 = 0x0400;
    pub const HIGHLIGHT: u16 = 0x1000;
    pub const STRIKE: u16 = 0x0001;
    pub const SUPER: u16 = 0x0004;
    pub const UPPER: u16 = 0x0010;
    // v1.2: the other commands of *Format › Style*, equal to CAL-11
    // §2.3's style constants bit for bit.
    pub const SMALL_CAPS: u16 = 0x0002;
    pub const SUB: u16 = 0x0008;
    pub const LOWER: u16 = 0x0020;
    pub const TITLE: u16 = 0x0030;
    pub const WORD_UNDERLINE: u16 = 0x0040;
    pub const DOUBLE_UNDERLINE: u16 = 0x0080;
    pub const CONDENSE: u16 = 0x2000;
    pub const EXTEND: u16 = 0x4000;
}

/// A face attribute, one command of *Format › Style*: its mask bit, its
/// face bits, and the face bits of its group (the choices that exclude
/// each other: the underlines, the cases, super- and subscript, condense
/// and extend), which share the mask bit (§2.3 v1.2).
///
/// 🔸 A record holding both members of a pair: not read (FileMaker's menu
/// sets one at a time); [`CharStyle::has_attr`] sees neither.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Attr {
    pub mask: u16,
    pub face: u16,
    pub group: u16,
}

/// The face attributes ([`Attr`]).
pub mod attr {
    use super::{Attr, face, mask};
    const UL: u16 = face::UNDERLINE | face::WORD_UNDERLINE | face::DOUBLE_UNDERLINE;
    const CASE: u16 = face::TITLE;
    const SCRIPT: u16 = face::SUPER | face::SUB;
    const WIDTH: u16 = face::CONDENSE | face::EXTEND;
    const fn a(mask: u16, face: u16, group: u16) -> Attr {
        Attr { mask, face, group }
    }
    pub const BOLD: Attr = a(mask::BOLD, face::BOLD, face::BOLD);
    pub const ITALIC: Attr = a(mask::ITALIC, face::ITALIC, face::ITALIC);
    pub const UNDERLINE: Attr = a(mask::UNDERLINE, face::UNDERLINE, UL);
    pub const WORD_UNDERLINE: Attr = a(mask::UNDERLINE, face::WORD_UNDERLINE, UL);
    pub const DOUBLE_UNDERLINE: Attr = a(mask::UNDERLINE, face::DOUBLE_UNDERLINE, UL);
    pub const CONDENSE: Attr = a(mask::WIDTH, face::CONDENSE, WIDTH);
    pub const EXTEND: Attr = a(mask::WIDTH, face::EXTEND, WIDTH);
    pub const STRIKE: Attr = a(mask::STRIKE, face::STRIKE, face::STRIKE);
    pub const SMALL_CAPS: Attr = a(mask::SMALL_CAPS, face::SMALL_CAPS, face::SMALL_CAPS);
    pub const HIGHLIGHT: Attr = a(mask::HIGHLIGHT, face::HIGHLIGHT, face::HIGHLIGHT);
    pub const UPPER: Attr = a(mask::UPPER, face::UPPER, CASE);
    pub const LOWER: Attr = a(mask::UPPER, face::LOWER, CASE);
    pub const TITLE: Attr = a(mask::UPPER, face::TITLE, CASE);
    pub const SUPER: Attr = a(mask::SUPER, face::SUPER, SCRIPT);
    pub const SUB: Attr = a(mask::SUPER, face::SUB, SCRIPT);
    /// Every attribute; the first of each mask bit is the one
    /// [`super::CharStyle::set_face_attr`] sets.
    pub const ALL: [Attr; 15] = [
        BOLD,
        ITALIC,
        UNDERLINE,
        WORD_UNDERLINE,
        DOUBLE_UNDERLINE,
        CONDENSE,
        EXTEND,
        STRIKE,
        SMALL_CAPS,
        HIGHLIGHT,
        UPPER,
        LOWER,
        TITLE,
        SUPER,
        SUB,
    ];
}

/// Each face mask bit and the face bits it governs.
pub const FACES: [(u16, u16); 9] = [
    (mask::BOLD, face::BOLD),
    (mask::ITALIC, face::ITALIC),
    (mask::UNDERLINE, attr::UNDERLINE.group),
    (mask::HIGHLIGHT, face::HIGHLIGHT),
    (mask::STRIKE, face::STRIKE),
    (mask::SUPER, attr::SUPER.group),
    (mask::UPPER, attr::UPPER.group),
    (mask::SMALL_CAPS, face::SMALL_CAPS),
    (mask::WIDTH, attr::CONDENSE.group),
];

/// Mask bits of a paragraph style.
pub mod para {
    pub const SPACING: u16 = 0x0008;
    pub const ALIGN: u16 = 0x0080;
}

/// Paragraph alignments (byte 29): left, centre, right, justified (v1.2).
pub mod align {
    pub const LEFT: u8 = 1;
    pub const CENTER: u8 = 2;
    pub const RIGHT: u8 = 3;
    pub const JUSTIFY: u8 = 4;
}

fn word(b: &[u8], i: usize) -> u16 {
    u16::from_be_bytes([b[i], b[i + 1]])
}

/// A 13-byte character style record: mask, font (a key of the file's font
/// table `19/05`), face, size in points, RGBA, `00`. Size and colour are
/// always filled, with the context's values when their mask bit is clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct CharStyle(pub [u8; CHAR_LEN]);

impl CharStyle {
    pub fn new(mask: u16, font: u16, face: u16, size: u16, rgba: [u8; 4]) -> Self {
        let mut r = [0u8; CHAR_LEN];
        for (i, w) in [mask, font, face, size].into_iter().enumerate() {
            r[2 * i..2 * i + 2].copy_from_slice(&w.to_be_bytes());
        }
        r[8..12].copy_from_slice(&rgba);
        Self(r)
    }
    /// No attribute set, size and colour those of the context.
    pub fn plain(size: u16, rgba: [u8; 4]) -> Self {
        Self::new(0, 0, 0, size, rgba)
    }
    pub fn mask(&self) -> u16 {
        word(&self.0, 0)
    }
    pub fn font(&self) -> u16 {
        word(&self.0, 2)
    }
    pub fn face(&self) -> u16 {
        word(&self.0, 4)
    }
    pub fn size(&self) -> u16 {
        word(&self.0, 6)
    }
    pub fn rgba(&self) -> [u8; 4] {
        [self.0[8], self.0[9], self.0[10], self.0[11]]
    }
    fn set(&mut self, i: usize, w: u16) {
        self.0[i..i + 2].copy_from_slice(&w.to_be_bytes());
    }
    pub fn set_mask(&mut self, m: u16) {
        self.set(0, m);
    }
    pub fn set_font(&mut self, f: u16) {
        self.set(2, f);
    }
    pub fn set_face(&mut self, f: u16) {
        self.set(4, f);
    }
    pub fn set_size(&mut self, s: u16) {
        self.set(6, s);
    }
    pub fn set_rgba(&mut self, c: [u8; 4]) {
        self.0[8..12].copy_from_slice(&c);
    }
    /// Whether attribute `m` (a [`mask`] bit) is set.
    pub fn has(&self, m: u16) -> bool {
        self.mask() & m != 0
    }
    /// The face bits whose attribute is set (only the mask counts, §4).
    pub fn faces(&self) -> u16 {
        FACES
            .iter()
            .filter(|(m, _)| self.has(*m))
            .fold(0, |f, (_, b)| f | (self.face() & b))
    }
    /// Sets (`on`) or clears face attribute `m` (a mask bit: the first
    /// [`attr::ALL`] entry of it).
    pub fn set_face_attr(&mut self, m: u16, on: bool) {
        if let Some(a) = attr::ALL.iter().find(|a| a.mask == m) {
            self.set_attr(*a, on);
        }
    }
    /// Whether attribute `a` is on: its mask bit set and its group's face
    /// bits equal to its own.
    pub fn has_attr(&self, a: Attr) -> bool {
        self.has(a.mask) && self.face() & a.group == a.face
    }
    /// Sets attribute `a` (replacing the others of its group), or clears
    /// it when it is on.
    pub fn set_attr(&mut self, a: Attr, on: bool) {
        let (mk, fc) = (self.mask(), self.face());
        if on {
            self.set_mask(mk | a.mask);
            self.set_face((fc & !a.group) | a.face);
        } else if self.has_attr(a) {
            self.set_mask(mk & !a.mask);
            self.set_face(fc & !a.group);
        }
    }
    /// *Texte brut*: every attribute cleared, the context's size and colour.
    pub fn clear(&mut self, base: CharStyle) {
        *self = CharStyle::plain(base.size(), base.rgba());
    }
}

/// A 36-byte paragraph style record: mask at 0, line spacing (lines, an
/// f32) at 14, alignment at 29, `01` at 35 (🔸 `00` in calculation copies),
/// every other byte `00`. With tab stops (their count at 30), 31–34 hold
/// not their size but a number that stands for them ([`TABS`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParaStyle(pub [u8; PARA_LEN]);

impl ParaStyle {
    pub fn new(mask: u16, spacing: f32, align: u8) -> Self {
        let mut r = [0u8; PARA_LEN];
        r[0..2].copy_from_slice(&mask.to_be_bytes());
        r[14..18].copy_from_slice(&spacing.to_be_bytes());
        r[29] = align;
        r[35] = 1;
        Self(r)
    }
    pub fn mask(&self) -> u16 {
        word(&self.0, 0)
    }
    pub fn spacing(&self) -> f32 {
        f32::from_be_bytes([self.0[14], self.0[15], self.0[16], self.0[17]])
    }
    pub fn align(&self) -> u8 {
        self.0[29]
    }
    pub fn set_mask(&mut self, m: u16) {
        self.0[0..2].copy_from_slice(&m.to_be_bytes());
    }
    pub fn set_spacing(&mut self, s: f32) {
        self.0[14..18].copy_from_slice(&s.to_be_bytes());
        self.set_mask(self.mask() | para::SPACING);
    }
    pub fn set_align(&mut self, a: u8) {
        self.0[29] = a;
        self.set_mask(self.mask() | para::ALIGN);
    }
}

/// A field value with style runs: each run's first character and style,
/// in order, the first at 0. No runs of a kind: none stored.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Styled {
    pub text: String,
    pub chars: Vec<(u32, CharStyle)>,
    pub paras: Vec<(u32, ParaStyle)>,
}

/// The tab stops of the paragraph styles read so far: what a record holds
/// from byte 31 to before its last (their size, then them; APP-D3 R5). A
/// [`ParaStyle`] has the index here, so that a style keeps its tab stops
/// wherever it goes, and two styles are equal when theirs are.
/// ponytail: never emptied; one entry for each different set of stops.
static TABS: Mutex<Vec<Vec<u8>>> = Mutex::new(Vec::new());

/// A stored style record as its `N` bytes here; `None` when it is too
/// short. APP-D3 R2: a character record without its last byte, the text
/// direction, is read, and what follows it skipped.
fn record_in<const N: usize>(rec: &[u8]) -> Option<[u8; N]> {
    let mut out = [0; N];
    if N == CHAR_LEN && rec.len() == CHAR_LEN - 1 {
        out[..rec.len()].copy_from_slice(rec);
        return Some(out);
    }
    out.copy_from_slice(rec.get(..N)?);
    if N == PARA_LEN {
        let (last, rest) = rec.split_last()?;
        out[35] = *last;
        if rec[30] != 0 {
            let mut all = TABS.lock().unwrap_or_else(PoisonError::into_inner);
            let i = all.iter().position(|t| *t == rest[31..]);
            let i = i.unwrap_or_else(|| {
                all.push(rest[31..].to_vec());
                all.len() - 1
            });
            out[31..35].copy_from_slice(&u32::try_from(i).ok()?.to_be_bytes());
        }
    }
    Some(out)
}

/// Inverse of [`record_in`].
fn record_out(rec: &[u8]) -> Vec<u8> {
    if rec.len() != PARA_LEN || rec[30] == 0 {
        return rec.to_vec();
    }
    let i = u32::from_be_bytes([rec[31], rec[32], rec[33], rec[34]]);
    let all = TABS.lock().unwrap_or_else(PoisonError::into_inner);
    match all.get(i as usize) {
        Some(t) => [&rec[..31], t, &rec[35..]].concat(),
        None => rec.to_vec(),
    }
}

/// A run table: R, R × (start, index), S, S × (count, length, record),
/// styles in order of first use.
pub fn encode_runs<const N: usize>(runs: &[(u32, [u8; N])]) -> Vec<u8> {
    let mut styles: Vec<([u8; N], u32)> = Vec::new();
    let mut v = (runs.len() as u32).to_be_bytes().to_vec();
    for (start, s) in runs {
        let i = match styles.iter().position(|x| x.0 == *s) {
            Some(i) => i,
            None => {
                styles.push((*s, 0));
                styles.len() - 1
            }
        };
        styles[i].1 += 1;
        v.extend(start.to_be_bytes());
        v.extend((i as u32).to_be_bytes());
    }
    v.extend((styles.len() as u32).to_be_bytes());
    for (s, n) in &styles {
        let rec = record_out(s);
        v.extend(n.to_be_bytes());
        v.extend((rec.len() as u32).to_be_bytes());
        v.extend(rec);
    }
    v
}

/// Inverse of [`encode_runs`]: `None` unless every record reads
/// ([`record_in`]), every index names one and nothing is left over. The use
/// counts are not checked. APP-D3 R1: a run of index `FFFFFFFF` is
/// skipped, and a table without styles has no runs.
pub fn decode_runs<const N: usize>(b: &[u8]) -> Option<Vec<(u32, [u8; N])>> {
    fn take<'a, const K: usize>(r: &mut &'a [u8]) -> Option<&'a [u8; K]> {
        let (w, rest) = r.split_first_chunk::<K>()?;
        *r = rest;
        Some(w)
    }
    let mut r = b;
    let word = |r: &mut &[u8]| take::<4>(r).map(|w| u32::from_be_bytes(*w));
    let n = word(&mut r)?;
    let pairs = (0..n)
        .map(|_| Some((word(&mut r)?, word(&mut r)?)))
        .collect::<Option<Vec<_>>>()?;
    let s = word(&mut r)?;
    let mut styles = Vec::new();
    for _ in 0..s {
        let (_count, len) = (word(&mut r)?, word(&mut r)?);
        let (rec, rest) = r.split_at_checked(len as usize)?;
        r = rest;
        styles.push(record_in(rec)?);
    }
    if !r.is_empty() {
        return None;
    }
    if styles.is_empty() {
        return Some(Vec::new());
    }
    pairs
        .into_iter()
        .filter(|(_, i)| *i != u32::MAX)
        .map(|(c, i)| Some((c, *styles.get(i as usize)?)))
        .collect()
}

/// The (byte length, flags) of a styled node's header: 12 bytes, third
/// word 1, 2 or 3, + 4 or not.
pub fn styled_header(h: &[u8]) -> Option<(usize, u32)> {
    let be = |i: usize| u32::from_be_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
    (h.len() == 12 && matches!(be(8), 1..=3 | 5..=7)).then(|| (be(0) as usize, be(8)))
}

fn join(at: &[Key], rest: &[&[u8]]) -> FullKey {
    at.iter()
        .cloned()
        .chain(rest.iter().map(|k| k.to_vec()))
        .collect()
}

/// The items of run table `b` at `at`: whole up to [`SLICE_LEN`] bytes, else
/// cut: its length (4 bytes) under key 0, then its pieces. FileMaker Pro
/// 26.0.1 stores it so, and reads 1 000 bytes of a longer one stored whole:
/// the text then has no style.
fn table_items(at: FullKey, b: Vec<u8>) -> Result<Vec<Item>, EncodeError> {
    if b.len() <= SLICE_LEN {
        return Ok(vec![(ItemKey::value(at), b)]);
    }
    let len = u32::try_from(b.len()).map_err(|_| EncodeError::ValueTooLong(b.len()))?;
    let head = ItemKey::value(join(&at, &[&[0]]));
    let mut out = vec![
        (ItemKey::marker(at.clone()), Vec::new()),
        (head, len.to_be_bytes().to_vec()),
    ];
    for (i, c) in b.chunks(SLICE_LEN).enumerate() {
        out.push((ItemKey::value(join(&at, &[&slice_key(i + 1)?])), c.to_vec()));
    }
    Ok(out)
}

/// Run table `kind` of the value at `at`, in either form of [`table_items`].
/// Its keys go to `used`.
fn table(view: &View, at: &[Key], kind: u8, used: &mut Vec<FullKey>) -> Option<Vec<u8>> {
    let at = join(at, &[&[RUNS], &[kind]]);
    if let Some(v) = view.get(&at) {
        used.push(at);
        return Some(v.clone());
    }
    let head = join(&at, &[&[0]]);
    let len = <[u8; 4]>::try_from(view.get(&head)?.as_slice()).ok()?;
    used.push(head);
    pieces(view, &at, u32::from_be_bytes(len) as usize, used)
}

/// The `len` bytes cut into pieces under `at` (keys 1, 2, …), `None` when
/// they are not as many. The keys go to `used`.
fn pieces(view: &View, at: &[Key], len: usize, used: &mut Vec<FullKey>) -> Option<Vec<u8>> {
    let mut data = Vec::new();
    for n in 1.. {
        let Some(k) = slice_at(view, at, n).filter(|_| data.len() < len) else {
            break;
        };
        data.extend_from_slice(&view[&k]);
        used.push(k);
    }
    (data.len() == len).then_some(data)
}

/// The styled value at `at` in `view` (full keys → values; markers not
/// needed), and the keys it was read from. `None` when `at/00` is not a
/// styled header or the text does not read. Without a run table that reads,
/// the text has no style, as in FileMaker Pro 26.0.1.
pub fn read(view: &View, at: &[Key]) -> Option<(Styled, Vec<FullKey>)> {
    let hk = join(at, &[&[0]]);
    let (len, _) = styled_header(view.get(&hk)?)?;
    let mut used = vec![hk];
    let text = crate::text::decode_text(&pieces(view, at, len, &mut used)?).ok()?;
    let chars = table(view, at, 1, &mut used).and_then(|b| decode_runs::<CHAR_LEN>(&b));
    let paras = table(view, at, 2, &mut used).and_then(|b| decode_runs::<PARA_LEN>(&b));
    let (chars, paras) = (chars.unwrap_or_default(), paras.unwrap_or_default());
    let s = Styled {
        text,
        chars: chars.into_iter().map(|(c, r)| (c, CharStyle(r))).collect(),
        paras: paras.into_iter().map(|(c, r)| (c, ParaStyle(r))).collect(),
    };
    Some((s, used))
}

impl Styled {
    /// `text` with no style.
    pub fn plain(text: &str) -> Self {
        Self {
            text: text.to_string(),
            ..Default::default()
        }
    }

    /// `text` (a formatted number or date, §2.4) in the style of this
    /// value's first character and first paragraph.
    pub fn whole(&self, text: &str) -> Styled {
        Styled {
            text: text.to_string(),
            chars: self.chars.first().map(|r| (0, r.1)).into_iter().collect(),
            paras: self.paras.first().map(|r| (0, r.1)).into_iter().collect(),
        }
    }

    /// No style attribute: stored as a plain value (§4, T15).
    pub fn is_plain(&self) -> bool {
        self.chars.iter().all(|(_, s)| s.mask() == 0)
            && self.paras.iter().all(|(_, s)| s.mask() == 0)
    }

    /// The header's third word: 1 with character runs, + 2 with paragraph
    /// runs, + 4 when every character is below U+01AA and none is a line
    /// feed (STO-D2 R5, R6; APP-11 v1.3 saw `prix 10 €` bold with 1).
    pub fn flags(&self) -> u32 {
        let simple = |c: char| c < '\u{1AA}' && c != '\n';
        4 * u32::from(self.text.chars().all(simple))
            + u32::from(!self.chars.is_empty())
            + 2 * u32::from(!self.paras.is_empty())
    }

    /// The leaf items of the value at full key `at`: the plain text's
    /// (STO-04, [`crate::text::text_items`]) when [`Self::is_plain`], else
    /// the node: marker, header, text slices, marker `FF`, runs.
    pub fn items(&self, at: &[Key]) -> Result<Vec<Item>, EncodeError> {
        if self.is_plain() {
            return crate::text::text_items(at, &self.text);
        }
        let b = crate::text::encode_text(&self.text);
        let chars = crate::text::char_count(&self.text);
        let len = u32::try_from(b.len()).map_err(|_| EncodeError::ValueTooLong(b.len()))?;
        let chars = u32::try_from(chars).map_err(|_| EncodeError::ValueTooLong(b.len()))?;
        let h = [len, chars, self.flags()]
            .iter()
            .flat_map(|w| w.to_be_bytes())
            .collect();
        let mut out = vec![
            (ItemKey::marker(at.to_vec()), Vec::new()),
            (ItemKey::value(join(at, &[&[0]])), h),
        ];
        for (i, c) in b.chunks(SLICE_LEN).enumerate() {
            out.push((ItemKey::value(join(at, &[&slice_key(i + 1)?])), c.to_vec()));
        }
        out.push((ItemKey::marker(join(at, &[&[RUNS]])), Vec::new()));
        if !self.chars.is_empty() {
            let r: Vec<(u32, [u8; CHAR_LEN])> = self.chars.iter().map(|(c, s)| (*c, s.0)).collect();
            out.extend(table_items(join(at, &[&[RUNS], &[1]]), encode_runs(&r))?);
        }
        if !self.paras.is_empty() {
            let r: Vec<(u32, [u8; PARA_LEN])> = self.paras.iter().map(|(c, s)| (*c, s.0)).collect();
            out.extend(table_items(join(at, &[&[RUNS], &[2]]), encode_runs(&r))?);
        }
        Ok(out)
    }

    fn len(&self) -> usize {
        self.text.chars().count()
    }

    /// The style of every character, `base` where no run covers it.
    pub fn per_char(&self, base: CharStyle) -> Vec<CharStyle> {
        let n = self.len();
        let mut out = vec![base; n];
        for (k, (start, s)) in self.chars.iter().enumerate() {
            let end = self.chars.get(k + 1).map_or(n, |r| r.0 as usize).min(n);
            for c in out.iter_mut().take(end).skip(*start as usize) {
                *c = *s;
            }
        }
        out
    }

    /// The character runs of `per` (one style per character): equal
    /// neighbours merged; none when no character has an attribute.
    pub fn set_chars(&mut self, per: &[CharStyle]) {
        self.chars.clear();
        if per.iter().all(|s| s.mask() == 0) {
            return;
        }
        for (i, s) in per.iter().enumerate() {
            if self.chars.last().is_none_or(|l| l.1 != *s) {
                self.chars.push((i as u32, *s));
            }
        }
    }

    /// The first character of each paragraph (after `\r` or `\n`).
    pub fn para_starts(&self) -> Vec<usize> {
        std::iter::once(0)
            .chain(
                self.text
                    .chars()
                    .enumerate()
                    .filter(|(_, c)| matches!(c, '\r' | '\n'))
                    .map(|(i, _)| i + 1),
            )
            .collect()
    }

    /// The style of each paragraph, `base` where no run covers it.
    pub fn per_para(&self, base: ParaStyle) -> Vec<ParaStyle> {
        self.para_starts()
            .into_iter()
            .map(|p| {
                self.paras
                    .iter()
                    .rev()
                    .find(|r| r.0 as usize <= p)
                    .map_or(base, |r| r.1)
            })
            .collect()
    }

    /// The paragraph runs of `per` (one style per paragraph); none when
    /// no paragraph has an attribute.
    pub fn set_paras(&mut self, per: &[ParaStyle]) {
        self.paras.clear();
        if per.iter().all(|s| s.mask() == 0) {
            return;
        }
        for (p, s) in self.para_starts().into_iter().zip(per) {
            if self.paras.last().is_none_or(|l| l.1 != *s) {
                self.paras.push((p as u32, *s));
            }
        }
    }

    /// Applies `f` to the characters of `range` (characters out of the
    /// text ignored); `base` is the style of a character no run covers.
    pub fn apply_chars(
        &mut self,
        range: Range<usize>,
        base: CharStyle,
        mut f: impl FnMut(&mut CharStyle),
    ) {
        let mut per = self.per_char(base);
        let end = range.end.min(per.len());
        for s in per.iter_mut().take(end).skip(range.start) {
            f(s);
        }
        self.set_chars(&per);
    }

    /// Applies `f` to the paragraphs `range` touches (the one holding the
    /// insertion point when it is empty).
    pub fn apply_paras(
        &mut self,
        range: Range<usize>,
        base: ParaStyle,
        mut f: impl FnMut(&mut ParaStyle),
    ) {
        let starts = self.para_starts();
        let mut per = self.per_para(base);
        for (i, s) in per.iter_mut().enumerate() {
            let a = starts[i];
            let b = starts.get(i + 1).map_or(usize::MAX, |n| n - 1);
            if (a < range.end || a <= range.start) && range.start <= b {
                f(s);
            }
        }
        self.set_paras(&per);
    }

    /// The text's characters `del` replaced by `ins` others (the text
    /// itself is the caller's): runs after it move; the new characters
    /// take the style of the first one replaced, or of the one before
    /// them when nothing is replaced (typing).
    pub fn splice(&mut self, del: Range<usize>, ins: usize) {
        if !self.chars.is_empty() {
            let base = self.chars[0].1;
            let per = self.per_char(base);
            let del = del.start.min(per.len())..del.end.min(per.len());
            let like = per
                .get(del.start)
                .filter(|_| !del.is_empty())
                .or_else(|| del.start.checked_sub(1).and_then(|i| per.get(i)))
                .or(per.first())
                .copied()
                .unwrap_or(base);
            let mut out = per[..del.start].to_vec();
            out.extend(std::iter::repeat_n(like, ins));
            out.extend_from_slice(&per[del.end..]);
            // `set_chars` drops all-plain runs; keep the runs as they are.
            self.chars.clear();
            for (i, s) in out.iter().enumerate() {
                if self.chars.last().is_none_or(|l| l.1 != *s) {
                    self.chars.push((i as u32, *s));
                }
            }
        }
        let shift = |p: u32| -> u32 {
            let p = p as usize;
            let q = if del.is_empty() && p == del.start {
                // Inserted at the start of a paragraph: still its first.
                p
            } else if p >= del.end {
                p - del.len() + ins
            } else if p > del.start {
                del.start + ins
            } else {
                p
            };
            q as u32
        };
        let mut paras: Vec<(u32, ParaStyle)> = Vec::new();
        for (p, s) in self.paras.drain(..) {
            let p = shift(p);
            match paras.last_mut() {
                Some(l) if l.0 == p => l.1 = s,
                _ => paras.push((p, s)),
            }
        }
        self.paras = paras;
    }

    /// These styles over `text`, a later form of [`Self::text`]: the
    /// common start and end kept, what changed in between as
    /// [`Self::splice`] has it. `None` when nothing is in common (the
    /// value was replaced as a whole): no style is kept.
    pub fn fit(&self, text: &str) -> Option<Styled> {
        if self.text == text {
            return Some(self.clone());
        }
        let a: Vec<char> = self.text.chars().collect();
        let b: Vec<char> = text.chars().collect();
        let mut p = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
        let room = a.len().min(b.len()) - p;
        let mut s = a
            .iter()
            .rev()
            .zip(b.iter().rev())
            .take(room)
            .take_while(|(x, y)| x == y)
            .count();
        if p == 0 && s == 0 {
            return None;
        }
        // A line inserted between two paragraphs follows the first: the
        // second one keeps its style where it now starts.
        let end = |c: Option<&char>| matches!(c, Some('\r' | '\n'));
        if p > 0 && p + s == a.len() && end(a.get(p - 1)) && end(b.get(b.len() - s - 1)) {
            (p, s) = (p - 1, s + 1);
        }
        let mut out = self.clone();
        out.splice(p..a.len() - s, b.len() - p - s);
        out.text = text.to_string();
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::tree::ItemKind;

    const GREY: [u8; 4] = [0x28, 0x28, 0x28, 0xFF];

    fn bold() -> CharStyle {
        CharStyle::new(mask::BOLD | mask::FONT, 7, face::BOLD, 16, GREY)
    }

    #[test]
    fn apply_and_plain_again() {
        let base = CharStyle::plain(16, GREY);
        let mut s = Styled::plain("abcd");
        s.apply_chars(1..3, base, |c| *c = bold());
        assert_eq!(s.chars, vec![(0, base), (1, bold()), (3, base)]);
        s.apply_chars(0..4, base, |c| c.clear(base));
        assert!(s.chars.is_empty() && s.is_plain());
    }

    #[test]
    fn typing_and_replacing_keep_runs() {
        let base = CharStyle::plain(16, GREY);
        let mut s = Styled::plain("abcd");
        s.apply_chars(1..3, base, |c| *c = bold());
        // Typing after the bold `c`: bold too.
        let t = s.fit("abcXd").unwrap();
        assert_eq!(t.chars, vec![(0, base), (1, bold()), (4, base)]);
        // `bc` replaced by `xyz`: the replaced run's style.
        let mut r = s.clone();
        r.splice(1..3, 3);
        assert_eq!(r.chars, vec![(0, base), (1, bold()), (4, base)]);
        // Nothing in common: no style kept.
        assert!(s.fit("zz").is_none());
    }

    /// Run tables over 1 000 bytes go out in pieces and come back whole. One
    /// that FileMaker shortened leaves the text, without its styles.
    #[test]
    fn long_run_tables_are_cut() {
        let base = CharStyle::plain(16, GREY);
        let sides = [align::CENTER, align::RIGHT].map(|a| ParaStyle::new(para::ALIGN, 1.0, a));
        let mut s = Styled::plain(&"ab\r".repeat(200));
        for i in 0..200 {
            s.chars.extend([(3 * i, base), (3 * i + 1, bold())]);
            s.paras.push((3 * i, sides[i as usize % 2]));
        }
        let at: Vec<Key> = vec![vec![5], vec![1]];
        let items = s.items(&at).unwrap();
        let values = items.iter().filter(|(k, _)| k.kind == ItemKind::Value);
        let mut view: View = values.map(|(k, v)| (k.full.clone(), v.clone())).collect();
        let (back, used) = read(&view, &at).unwrap();
        assert_eq!((&back, used.len()), (&s, view.len()));
        let runs = join(&at, &[&[RUNS]]);
        for (kind, len) in [(1, 3250_u32), (2, 1696)] {
            let node = join(&runs, &[&[kind]]);
            assert!(items.contains(&(ItemKey::marker(node.clone()), vec![])));
            assert_eq!(view[&join(&node, &[&[0]])], len.to_be_bytes());
            let pieces = (1..).map_while(|n| view.get(&join(&node, &[&[n]])));
            let long: Vec<usize> = pieces.map(Vec::len).collect();
            assert!(long.iter().all(|n| *n <= SLICE_LEN), "{long:?}");
            assert_eq!(long.iter().sum::<usize>(), len as usize);
        }
        // FileMaker Pro 26.0.1 keeps 1 000 bytes of a table stored whole.
        let first = view[&join(&runs, &[&[1], &[1]])].clone();
        view.retain(|k, _| !k.starts_with(&runs));
        view.insert(join(&runs, &[&[1]]), first);
        assert_eq!(read(&view, &at).unwrap().0, Styled::plain(&s.text));
    }

    /// APP-11 v1.2 §2.3: every attribute is written, mixed with bold.
    #[test]
    fn unread_attributes_not_written() {
        let base = CharStyle::plain(16, GREY);
        let mut s = Styled::plain("abcd");
        s.apply_chars(0..2, base, |c| c.set_attr(attr::WORD_UNDERLINE, true));
        s.apply_chars(2..4, base, |c| c.set_attr(attr::BOLD, true));
        let (mut wu, mut bold) = (base, base);
        wu.set_attr(attr::WORD_UNDERLINE, true);
        bold.set_attr(attr::BOLD, true);
        assert_eq!(s.chars, vec![(0, wu), (2, bold)]);
        let at: Vec<Key> = vec![vec![5], vec![1]];
        let back = |s: &Styled| {
            let items = s.items(&at).unwrap();
            let get = |k: &[Key]| {
                items
                    .iter()
                    .find(|(key, _)| key.full.ends_with(k))
                    .map(|(_, v)| v.clone())
            };
            let h = get(&[vec![0]]).unwrap();
            (h[8..12].to_vec(), get(&[vec![RUNS], vec![1]]))
        };
        let (h, c) = back(&s);
        assert_eq!(h, [0, 0, 0, 5]);
        assert_eq!(decode_runs::<CHAR_LEN>(&c.unwrap()).unwrap().len(), 2);
        let mut w = Styled::plain("ab");
        w.apply_chars(0..2, base, |c| c.set_attr(attr::TITLE, true));
        w.apply_paras(0..0, ParaStyle::new(0, 1.0, align::LEFT), |p| {
            p.set_align(align::JUSTIFY)
        });
        assert!(!w.is_plain());
        assert_eq!(back(&w).0, [0, 0, 0, 7]);
    }

    /// APP-11 v1.2 §2.3: each command on all of a text, the stored record
    /// (mask, font, face). Bold is the control row.
    #[test]
    fn style_record_vectors() {
        let base = CharStyle::plain(16, GREY);
        let rows: [(Attr, [u8; 6]); 11] = [
            (attr::BOLD, [0x00, 0x10, 0, 0, 0x01, 0x00]),
            (attr::WORD_UNDERLINE, [0x01, 0x00, 0, 0, 0x00, 0x40]),
            (attr::DOUBLE_UNDERLINE, [0x01, 0x00, 0, 0, 0x00, 0x80]),
            (attr::CONDENSE, [0x02, 0x00, 0, 0, 0x20, 0x00]),
            (attr::EXTEND, [0x02, 0x00, 0, 0, 0x40, 0x00]),
            (attr::SMALL_CAPS, [0x08, 0x00, 0, 0, 0x00, 0x02]),
            (attr::UPPER, [0x10, 0x00, 0, 0, 0x00, 0x10]),
            (attr::LOWER, [0x10, 0x00, 0, 0, 0x00, 0x20]),
            (attr::TITLE, [0x10, 0x00, 0, 0, 0x00, 0x30]),
            (attr::SUB, [0x20, 0x00, 0, 0, 0x00, 0x08]),
            (attr::HIGHLIGHT, [0x00, 0x80, 0, 0, 0x10, 0x00]),
        ];
        let at: Vec<Key> = vec![vec![5], vec![1]];
        for (a, want) in rows {
            let mut s = Styled::plain("m1");
            s.apply_chars(0..2, base, |c| c.set_attr(a, true));
            let items = s.items(&at).unwrap();
            let get = |k: &[Key]| {
                items
                    .iter()
                    .find(|(key, _)| key.full.ends_with(k))
                    .map(|(_, v)| v.clone())
                    .unwrap()
            };
            assert_eq!(get(&[vec![0]])[8..12], [0, 0, 0, 5], "{a:?}");
            let runs = get(&[vec![RUNS], vec![1]]);
            let rec = &runs[runs.len() - CHAR_LEN..];
            assert_eq!(rec[..6], want, "{a:?}");
            assert_eq!(rec[6..], [0x00, 0x10, 0x28, 0x28, 0x28, 0xFF, 0], "{a:?}");
            // Read back: the attribute is on.
            let r = decode_runs::<CHAR_LEN>(&runs).unwrap();
            assert!(CharStyle(r[0].1).has_attr(a), "{a:?}");
        }
        // Justify: paragraph runs only, mask 0080, 1.0, alignment 04.
        let mut s = Styled::plain("m2");
        s.apply_paras(0..0, ParaStyle::new(0, 1.0, align::LEFT), |p| {
            p.set_align(align::JUSTIFY)
        });
        let items = s.items(&at).unwrap();
        let get = |k: &[Key]| {
            items
                .iter()
                .find(|(key, _)| key.full.ends_with(k))
                .map(|(_, v)| v.clone())
                .unwrap()
        };
        assert_eq!(get(&[vec![0]])[8..12], [0, 0, 0, 6]);
        let runs = get(&[vec![RUNS], vec![2]]);
        let rec = &runs[runs.len() - PARA_LEN..];
        let mut want = [0u8; PARA_LEN];
        want[1] = 0x80;
        want[14..18].copy_from_slice(&[0x3F, 0x80, 0, 0]);
        want[29] = 4;
        want[35] = 1;
        assert_eq!(rec, want);
    }

    #[test]
    fn paragraphs() {
        let mut s = Styled::plain("ab\rcd\ref");
        let base = ParaStyle::new(0, 1.0, align::LEFT);
        s.apply_paras(4..4, base, |p| p.set_align(align::CENTER));
        let c = {
            let mut p = base;
            p.set_align(align::CENTER);
            p
        };
        assert_eq!(s.paras, vec![(0, base), (3, c), (6, base)]);
        // Typed at the start of the centred paragraph, and before the text.
        s.text = "ab\rcd\ref".into();
        assert_eq!(
            s.fit("ab\rXcd\ref").unwrap().paras,
            [(0, base), (3, c), (7, base)]
        );
        assert_eq!(
            s.fit("Xab\rcd\ref").unwrap().paras,
            [(0, base), (4, c), (7, base)]
        );
        // A return at the end of the first one.
        assert_eq!(
            s.fit("ab\r\rcd\ref").unwrap().paras,
            [(0, base), (4, c), (7, base)]
        );
        s.apply_paras(0..9, base, |p| *p = base);
        assert!(s.paras.is_empty());
        // A selection ending with a return does not touch the next one.
        s.apply_paras(0..3, base, |p| p.set_align(align::CENTER));
        assert_eq!(s.paras, [(0, c), (3, base)]);
        assert_eq!(s.fit("Xab\rcd\ref").unwrap().paras, [(0, c), (4, base)]);
    }
}
