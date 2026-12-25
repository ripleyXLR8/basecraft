//! REC-03a v1.0: text index keys, index languages, and a field's index.
//!
//! - The index of field *f* of table *t* is `t/01/f` (§2.1): sub-index
//!   `00` ([`Sub::Whole`]) has one key per line of a value (REC-05 v1.2
//!   §2.6), spaces included;
//!   `01` ([`Sub::Words`]) one key per word ([`words`]).
//! - Under a key node, an entry is a record id with an empty value, or a
//!   base (a multiple of 32) with n × 4 bytes of bitmap words, as in
//!   `t/0D` (§2.2): [`read_set`] / [`set_entries`].
//! - [`index_key`]: the keys of REC-03c, from [`fmcollate`]: `01` +
//!   UTF-16BE for [`Lang::Unicode`]; `01` + the weights of every
//!   character (root and the language's tailoring, ignorables skipped,
//!   the Danish / Norwegian `aa` contraction) for the 53 weighted
//!   languages of the W3 codes; [`Lang::Default`] adds `0000` and the
//!   secondary bytes. A text of ignorable characters only has no key.
//!   A character the tables do not cover (🔸 above U+FFFF, other than
//!   emoji and mathematical letters, REC-03c v1.1 §2.4b) is
//!   [`KeyError::UnknownWeight`]: no weight is invented (REC-03b).
//! - The text is keyed in NFC form (REC-03c v1.1 §2.4a): `e` + U+0301 =
//!   `é` in every language, *Par défaut* included, and `a` + U+0308 = `ä`
//!   where `ä` is tailored.
//! - Keys hold at most [`KEY_MAX`] bytes; in the weighted languages a
//!   record with a truncated key is also listed under [`TRUNCATED`]
//!   (`FF80`). 🔸 [`Lang::Default`]: the whole key, secondaries included,
//!   is cut at 219 bytes.
//! - The headers `t/01/f` keys `10` / `11` are REC-05's counters,
//!   rewritten on every write ([`crate::postings`]). The node
//!   `t/01/f/00/01` (REC-03a's opaque node) is [`EMPTY_KEY`], the records
//!   whose value is empty (REC-05 v1.1 §2.1), as for REC-04 fields.
//! - [`verify_index`]: a stored index against a rebuild (diagnostic only,
//!   never called on open: REC-03b §2.1).
//! - [`read_index`] / [`build_index`]: read, or rebuild from the records.
//!   The index language is the caller's, or W3 of the definition
//!   (SCH-03, [`crate::records::FieldInfo::from_catalog`]).
//!
//! REC-04 v1.0, number, date, time and timestamp fields ([`key_type`]):
//! - only the value index `t/01/f/00/K` exists, whatever the index
//!   language; [`number_key`], [`date_key`], [`time_key`],
//!   [`timestamp_key`]; an entry as typed by [`typed_keys`] (CAL-02 for
//!   numbers, CAL-15 for dates and times, two-digit years completed);
//!   no number / no valid date gives [`INVALID_KEY`] (`FE FF`);
//! - key [`EMPTY_KEY`] (`01`) is the set of the records whose field is
//!   empty;
//! - one key per record, that of the value written last
//!   ([`record_keys`]);
//! - « Afficher l'index »: [`index_lines`].

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use crate::fields::DataType;
use crate::record::record_of;
use crate::record::{field_key, parse_field_key};
use crate::records::RECORDS;
use crate::relations::{Typed, typed};
use crate::stream::{EncodeError, FileError, FullKey, Key};
use crate::tables::{Items, TABLES, commit, items, join, key_number, marker, parse_key_number};
use crate::tree::{ItemKey, ItemKind};
use crate::update::{Layout, UpdateError};

/// The indexes' node under the table (`t/01`).
pub const INDEXES: u8 = 0x01;
/// Longest key, in bytes: `01` + 109 weights or code units (§2.4).
pub const KEY_MAX: usize = 219;
/// The extra key of the records whose key was truncated (§2.4).
pub const TRUNCATED: [u8; 2] = [0xFF, 0x80];
/// An index language (REC-03c §2.1): every W3 code, *Par défaut*
/// ([`Lang::Default`]) and *Unicode* ([`Lang::Unicode`]).
pub use fmcollate::Language as Lang;

/// A sub-index (§2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Sub {
    /// `00`: the whole value as one key.
    Whole,
    /// `01`: one key per word.
    Words,
}

impl Sub {
    pub fn byte(self) -> u8 {
        match self {
            Self::Whole => 0x00,
            Self::Words => 0x01,
        }
    }

    fn from_key(k: &[u8]) -> Option<Self> {
        match k {
            [0x00] => Some(Self::Whole),
            [0x01] => Some(Self::Words),
            _ => None,
        }
    }
}

/// Why a text has no key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyError {
    /// The character is not in the REC-03c tables (🔸 above U+FFFF,
    /// outside §2.4b).
    UnknownWeight(char),
}

impl fmt::Display for KeyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownWeight(c) => write!(f, "no observed weight for U+{:04X}", u32::from(*c)),
        }
    }
}

impl std::error::Error for KeyError {}

/// One index key, and whether it was cut at [`KEY_MAX`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct IndexKey {
    pub key: Vec<u8>,
    pub truncated: bool,
}

/// The weighted key of `text` without the `01` prefix and untruncated
/// (empty when the text has no key).
pub(crate) fn weight_bytes(text: &str, lang: Lang) -> Result<Vec<u8>, KeyError> {
    Ok(key_bytes(text, lang)?
        .map(|mut k| k.split_off(1))
        .unwrap_or_default())
}

/// [`fmcollate::index_key`]: `None` when the text has no key.
fn key_bytes(text: &str, lang: Lang) -> Result<Option<Vec<u8>>, KeyError> {
    fmcollate::index_key(lang, text).map_err(|e| KeyError::UnknownWeight(e.0))
}

/// The key of one string (a whole value or one word), truncated; `None`
/// when it has none (ignorable characters only, REC-03c §2.2).
fn key_of(text: &str, lang: Lang) -> Result<Option<IndexKey>, KeyError> {
    Ok(key_bytes(text, lang)?.map(|mut key| {
        let truncated = key.len() > KEY_MAX;
        key.truncate(KEY_MAX);
        IndexKey { key, truncated }
    }))
}

/// The words of `text` (§2.4).
///
/// - [`Lang::Unicode`]: split on spaces (U+0020) only; 🔸 other white
///   space is not a separator.
/// - Weighted languages: the words `WordCount` counts, French having its own
///   rule (seen in the indexes FileMaker 26 wrote for fields in English and
///   in French): `06-01`, `12:30`, `7,5` and `7/8` are one word, `a-b` two,
///   `-3` is `3`; `1.5` and `l'eau` are one word in English, two in French.
///   🔸 The other languages follow English.
pub fn words(text: &str, lang: Lang) -> Vec<&str> {
    if !lang.weighted() {
        return text.split(' ').filter(|w| !w.is_empty()).collect();
    }
    cal01::words(text, lang == Lang::French)
        .into_iter()
        .map(|(a, b)| &text[a..b])
        .collect()
}

/// The keys of `text` in sub-index `sub`, in order, repeats kept:
/// - [`Sub::Whole`]: one per line (REC-05 v1.2 §2.6: the value is split
///   at each return, U+000D, and no key holds the return); none for an
///   empty text. 🔸 Empty lines (`a¶¶b`, a trailing return) give no key,
///   a repeated line (`a¶a`) gives one posting ([`value_keys`] is a set),
///   and each line is cut at [`KEY_MAX`] on its own, as a whole value;
/// - [`Sub::Words`]: one per [`words`] entry of every line (the return
///   separates words in [`Lang::Unicode`] too). 🔸 A value of returns
///   only has no key, as one of ignorable characters.
pub fn index_key(text: &str, lang: Lang, sub: Sub) -> Result<Vec<IndexKey>, KeyError> {
    let lines = text.split('\r').filter(|l| !l.is_empty());
    match sub {
        Sub::Whole => lines.filter_map(|l| key_of(l, lang).transpose()).collect(),
        Sub::Words => lines
            .flat_map(|l| words(l, lang))
            .filter_map(|w| key_of(w, lang).transpose())
            .collect(),
    }
}

/// A field's index: (sub-index, key) → record ids.
pub type Index = BTreeMap<(Sub, Key), BTreeSet<u32>>;

/// The (sub-index, key) pairs a record whose value is `text` is listed
/// under, [`TRUNCATED`] included; an empty text, [`EMPTY_KEY`] of the
/// value index only (REC-05 v1.1 §2.1).
pub fn value_keys(text: &str, lang: Lang) -> Result<BTreeSet<(Sub, Key)>, KeyError> {
    let mut out = BTreeSet::new();
    if text.is_empty() {
        out.insert((Sub::Whole, EMPTY_KEY.to_vec()));
        return Ok(out);
    }
    for sub in [Sub::Whole, Sub::Words] {
        for k in index_key(text, lang, sub)? {
            if k.truncated && lang.weighted() {
                out.insert((sub, TRUNCATED.to_vec()));
            }
            out.insert((sub, k.key));
        }
    }
    Ok(out)
}

/// The record ids of bitmap words `words` (4-byte big-endian) starting at
/// id `base`: word *j*, bit *i* = `base + 32 j + i`. `None` when the length
/// is not a multiple of 4.
pub fn bitmap_ids(base: u32, words: &[u8]) -> Option<Vec<u32>> {
    let (chunks, rest) = words.as_chunks::<4>();
    if !rest.is_empty() {
        return None;
    }
    let mut out = Vec::new();
    for (j, w) in chunks.iter().enumerate() {
        let w = u32::from_be_bytes(*w);
        let at = base + 32 * j as u32;
        out.extend((0..32).filter(|i| w >> i & 1 == 1).map(|i| at + i));
    }
    Some(out)
}

/// The bitmap words of `ids` from `base` (a multiple of 32, ≤ every id),
/// up to the word of the highest id.
pub fn bitmap_words(base: u32, ids: &BTreeSet<u32>) -> Vec<u8> {
    let Some(&max) = ids.last() else {
        return Vec::new();
    };
    let mut out = vec![0u8; ((max - base) / 32 + 1) as usize * 4];
    for &id in ids {
        let off = id - base;
        out[(off / 32 * 4 + 3 - off % 32 / 8) as usize] |= 1 << (off % 8);
    }
    out
}

/// The record set of a key node's entries (entry key → value).
pub fn read_set<'a>(
    entries: impl IntoIterator<Item = (&'a Key, &'a Vec<u8>)>,
) -> Option<BTreeSet<u32>> {
    let mut out = BTreeSet::new();
    for (k, v) in entries {
        let n = parse_key_number(k)?;
        if v.is_empty() {
            out.insert(n);
        } else if n.is_multiple_of(32) {
            out.extend(bitmap_ids(n, v)?);
        } else {
            return None;
        }
    }
    Some(out)
}

/// The entries of a record set: REC-05 §2.2, [`crate::postings`].
pub use crate::postings::set_entries;

/// Why an index operation failed. The file is unchanged, except after
/// [`IndexError::Update`] (🔸 STO-05).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexError {
    NoTable(u32),
    /// A value of this record has no key.
    Key(u32, KeyError),
    /// An index entry REC-03a does not describe.
    BadEntry(FullKey),
    File(FileError),
    Encode(EncodeError),
    Update(UpdateError),
}

impl fmt::Display for IndexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoTable(t) => write!(f, "no table {t}"),
            Self::Key(r, e) => write!(f, "record {r}: {e}"),
            Self::BadEntry(k) => write!(f, "unexpected index entry at {k:02X?}"),
            Self::File(e) => e.fmt(f),
            Self::Encode(e) => e.fmt(f),
            Self::Update(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for IndexError {}

impl From<FileError> for IndexError {
    fn from(e: FileError) -> Self {
        Self::File(e)
    }
}

impl From<EncodeError> for IndexError {
    fn from(e: EncodeError) -> Self {
        Self::Encode(e)
    }
}

impl From<UpdateError> for IndexError {
    fn from(e: UpdateError) -> Self {
        Self::Update(e)
    }
}

/// The key of `table`, checked against the table catalog in `m` (one
/// scan of the file serves both).
fn table_key(m: &Items, table: u32) -> Result<Key, IndexError> {
    let known = crate::tables::read_cat(m, &crate::tables::base(&TABLES))
        .entries
        .contains_key(&table);
    match (known, key_number(table)) {
        (true, Some(k)) => Ok(k),
        _ => Err(IndexError::NoTable(table)),
    }
}

/// `t/01/f`.
pub(crate) fn field_node(t: &Key, field: u16) -> Result<FullKey, EncodeError> {
    Ok(vec![t.clone(), vec![INDEXES], field_key(field, 1)?])
}

/// The key-node items of index `node`.
fn key_items<'a>(
    m: &'a Items,
    node: &'a [Key],
) -> impl Iterator<Item = (&'a ItemKey, &'a Vec<u8>)> {
    m.range(ItemKey::marker(node.to_vec())..)
        .take_while(move |(k, _)| k.full.starts_with(node))
        .filter(move |(k, _)| {
            k.full.len() > node.len() + 1 && Sub::from_key(&k.full[node.len()]).is_some()
        })
}

/// The index at `node`.
pub(crate) fn read_from(m: &Items, node: &[Key]) -> Result<Index, IndexError> {
    let mut raw: BTreeMap<(Sub, Key), BTreeMap<Key, Vec<u8>>> = BTreeMap::new();
    for (k, v) in key_items(m, node) {
        let rel = &k.full[node.len()..];
        let sub = Sub::from_key(&rel[0]).ok_or_else(|| IndexError::BadEntry(k.full.clone()))?;
        match (k.kind, rel.len()) {
            (ItemKind::Marker, 2) => {
                raw.entry((sub, rel[1].clone())).or_default();
            }
            (ItemKind::Value, 3) => {
                raw.entry((sub, rel[1].clone()))
                    .or_default()
                    .insert(rel[2].clone(), v.clone());
            }
            _ => return Err(IndexError::BadEntry(k.full.clone())),
        }
    }
    raw.into_iter()
        .map(|((sub, key), entries)| {
            let full = join(node, &[&[sub.byte()], &key]);
            let set = read_set(&entries).ok_or(IndexError::BadEntry(full))?;
            Ok(((sub, key), set))
        })
        .filter(|r| !matches!(r, Ok((_, s)) if s.is_empty()))
        .collect()
}

/// Replaces the key nodes of index `node` in `m` by `idx` and rewrites
/// the counters `10` / `11` (REC-05, [`crate::postings`]; `10` only when
/// `keyed`, a REC-04 field). With no pair left the whole subtree goes
/// (REC-05 V8). Every node gets its marker.
pub(crate) fn write_to(m: &mut Items, node: &[Key], idx: &Index, keyed: bool) {
    if crate::postings::is_empty(idx) {
        crate::tables::remove_under(m, node);
        return;
    }
    let doomed: Vec<ItemKey> = key_items(m, node).map(|(k, _)| k.clone()).collect();
    doomed.iter().for_each(|k| {
        m.remove(k);
    });
    crate::postings::write_counters(m, node, idx, keyed);
    for p in 1..=node.len() {
        marker(m, &node[..p]);
    }
    for ((sub, key), ids) in idx.iter().filter(|(_, s)| !s.is_empty()) {
        let s = join(node, &[&[sub.byte()]]);
        marker(m, &s);
        let at = join(&s, &[key]);
        marker(m, &at);
        for (ek, v) in set_entries(ids) {
            m.insert(ItemKey::value(join(&at, &[&ek])), v);
        }
    }
}

/// Whether `m` holds anything at `node`.
pub(crate) fn exists(m: &Items, node: &[Key]) -> bool {
    m.keys().any(|k| k.full.starts_with(node))
}

/// REC-04 §2.4, REC-05 v1.1 §2.1: the value-index key of the records
/// whose field is empty, whatever its type.
pub const EMPTY_KEY: [u8; 1] = [0x01];
/// REC-04 §2.2–2.3: the key of an entry that gives no number or no valid
/// date, time or timestamp.
pub const INVALID_KEY: [u8; 2] = [0xFE, 0xFF];
/// REC-04 §2.2 rule 4: the largest E and the most digits kept.
const DIGITS_MAX: usize = 200;
/// The locale the record writer reads typed values in. ponytail: fr-FR
/// (the specs' files), pass the file's locale when fmstore reads it.
const KEY_LOCALE: cal02::Locale = cal02::Locale::FR_FR;

/// REC-04 §2.2: the key of a number. 🔸 Below 1E-200 the leading zeros
/// count towards the 200 digits (not observed).
pub fn number_key(v: &cal02::Decimal) -> Vec<u8> {
    if v.is_zero() {
        return vec![0x80, 0x00];
    }
    let (sig, exp) = v.digits();
    // Digits before the point (≤ 0 below 1).
    let int = sig.len() as i64 + exp;
    let cap = |n: i64| usize::try_from(n).unwrap_or(0).min(DIGITS_MAX);
    let mut ds = if int > 0 {
        sig + &"0".repeat(cap(exp))
    } else {
        "0".repeat(cap(-int)) + &sig
    };
    ds.truncate(DIGITS_MAX);
    let mut key = vec![0x80, cap(int) as u8];
    let nib = |d: u8| d - b'0' + 1;
    key.extend(
        ds.as_bytes()
            .chunks(2)
            .map(|p| nib(p[0]) << 4 | p.get(1).map_or(0, |&d| nib(d))),
    );
    if v.is_negative() {
        if ds.len() % 2 == 0 {
            key.push(0);
        }
        key.iter_mut().for_each(|b| *b = !*b);
    }
    key
}

/// The number key of `micros` microseconds, in seconds.
fn seconds_key(micros: i128) -> Vec<u8> {
    let d = cal02::Decimal::from_digits(micros < 0, &micros.unsigned_abs().to_string(), -6);
    number_key(&d)
}

/// REC-04 §2.3: `0x800000 + year × 1024 + month × 64 + day` of a CAL-15
/// day serial, 3 bytes big-endian.
pub fn date_part(serial: i64) -> [u8; 3] {
    let (y, m, d) = cal15::cal::ymd(serial);
    let v = (0x80_0000 + y * 1024 + m * 64 + d) as u32;
    let [_, a, b, c] = v.to_be_bytes();
    [a, b, c]
}

/// A date (CAL-15 day serial): its date part, then `80 00`.
pub fn date_key(serial: i64) -> Vec<u8> {
    [&date_part(serial)[..], &[0x80, 0x00]].concat()
}

/// A time (signed microseconds, any length): `80 00 00`, then the number
/// key of its seconds.
pub fn time_key(micros: i128) -> Vec<u8> {
    [&[0x80, 0x00, 0x00][..], &seconds_key(micros)].concat()
}

/// A timestamp (microseconds since 01/01/0001 00:00:00, CAL-15): its date
/// part, then the number key of the seconds of the day.
pub fn timestamp_key(micros: i128) -> Vec<u8> {
    let day = cal15::cal::DAY_MICROS;
    let serial = i64::try_from(micros.div_euclid(day) + 1).unwrap_or(0);
    [&date_part(serial)[..], &seconds_key(micros.rem_euclid(day))].concat()
}

/// Whether a field of type `ty` takes REC-04 keys.
fn is_keyed(ty: DataType) -> bool {
    matches!(
        ty,
        DataType::Number | DataType::Date | DataType::Time | DataType::Timestamp
    )
}

/// The type of `field` when it takes REC-04 keys (number, date, time,
/// timestamp; a calculation by its result type, 🔸 §1).
pub(crate) fn key_type(m: &Items, t: &Key, field: u16) -> Option<DataType> {
    crate::fields::data_type_at(m, t, u32::from(field)).filter(|&ty| is_keyed(ty))
}

/// The keys of an entry `text` of a `ty` field read in locale `l`: one,
/// [`EMPTY_KEY`] for an empty text, [`INVALID_KEY`] when it does not
/// convert (`abc`, `29/02/2001`, a year after 4000), or for any type
/// that takes no REC-04 key. 🔸 A timestamp whose time is invalid
/// (`01/01/2000 25:00:00`) also gets its date's key (§2.3).
pub fn typed_keys(text: &str, ty: DataType, l: &cal02::Locale) -> Vec<Key> {
    if text.is_empty() {
        return vec![EMPTY_KEY.to_vec()];
    }
    let key = match (typed(text, ty, l), ty) {
        (Some(Typed::Num(n)), _) => number_key(n.value()),
        (Some(Typed::Int(s)), DataType::Date) => date_key(i64::try_from(s).unwrap_or(0)),
        (Some(Typed::Int(us)), DataType::Time) => time_key(us),
        (Some(Typed::Int(us)), DataType::Timestamp) => timestamp_key(us),
        _ => {
            let mut out = vec![INVALID_KEY.to_vec()];
            if let (DataType::Timestamp, Some(Typed::Int(s))) = (ty, typed(text, DataType::Date, l))
            {
                out.push(date_key(i64::try_from(s).unwrap_or(0)));
            }
            return out;
        }
    };
    vec![key]
}

/// REC-04 §2.5: the keys of a record whose `ty` field goes from
/// repetitions `old` to `new` (repetition → text). The value written
/// last wins: 🔸 within one write, the highest changed repetition with a
/// value; when the write only clears, the highest repetition left;
/// [`EMPTY_KEY`] when none is left. With `old` = `new` (a rebuild) this
/// is the highest repetition with a value (🔸 untested in §2.5).
pub fn record_keys(
    old: Option<&BTreeMap<u16, String>>,
    new: Option<&BTreeMap<u16, String>>,
    ty: DataType,
) -> Vec<Key> {
    let none = BTreeMap::new();
    let (old, new) = (old.unwrap_or(&none), new.unwrap_or(&none));
    let filled = || new.iter().filter(|(_, v)| !v.is_empty());
    let written = filled().rfind(|(r, v)| old.get(r) != Some(v));
    match written.or_else(|| filled().next_back()) {
        Some((_, v)) => typed_keys(v, ty, &KEY_LOCALE),
        None => vec![EMPTY_KEY.to_vec()],
    }
}

/// « Afficher l'index » of a `ty` field (§2.4): one line per key in key
/// order, written as the first of `entries` that gave it, `?` for
/// [`INVALID_KEY`]; empty entries are not listed.
pub fn index_lines<'a>(
    entries: impl IntoIterator<Item = &'a str>,
    ty: DataType,
    l: &cal02::Locale,
) -> Vec<String> {
    let mut by_key: BTreeMap<Key, &str> = BTreeMap::new();
    for e in entries.into_iter().filter(|e| !e.is_empty()) {
        for k in typed_keys(e, ty, l) {
            by_key.entry(k).or_insert(e);
        }
    }
    by_key
        .into_iter()
        .map(|(k, e)| {
            if k == INVALID_KEY {
                "?".into()
            } else {
                e.into()
            }
        })
        .collect()
}

/// The index of `values` (record id → texts) in `lang`.
pub(crate) fn index_of<'a>(
    values: impl IntoIterator<Item = (u32, &'a str)>,
    lang: Lang,
) -> Result<Index, IndexError> {
    let mut idx = Index::new();
    for (id, text) in values {
        for k in value_keys(text, lang).map_err(|e| IndexError::Key(id, e))? {
            idx.entry(k).or_default().insert(id);
        }
    }
    Ok(idx)
}

/// Reads the index of `field` in `table`: (sub-index, key) → records.
/// Empty when the field has no index.
pub fn read_index(file: &[u8], table: u32, field: u16) -> Result<Index, IndexError> {
    let m = items(file)?;
    let t = table_key(&m, table)?;
    read_from(&m, &field_node(&t, field)?)
}

/// The texts of one record's field to index: its non-empty repetitions,
/// or one empty text (REC-05 v1.1: the record goes under [`EMPTY_KEY`]).
pub(crate) fn texts_or_empty(reps: Option<&BTreeMap<u16, String>>) -> Vec<&str> {
    let texts: Vec<&str> = reps
        .into_iter()
        .flat_map(|r| r.values())
        .map(String::as_str)
        .filter(|s| !s.is_empty())
        .collect();
    if texts.is_empty() { vec![""] } else { texts }
}

/// The index of `field` rebuilt from the records' values in `m` (every
/// repetition), in `lang`; a REC-04 field ([`key_type`]) by
/// [`record_keys`], its empty records under [`EMPTY_KEY`].
pub(crate) fn rebuild(m: &Items, t: &Key, field: u16, lang: Lang) -> Result<Index, IndexError> {
    let recs = join(std::slice::from_ref(t), &[&[RECORDS]]);
    let ids: BTreeSet<u32> = m
        .keys()
        .filter(|k| k.full.len() > recs.len() && k.full.starts_with(&recs))
        .filter_map(|k| parse_key_number(&k.full[recs.len()]))
        .collect();
    if let Some(ty) = key_type(m, t, field) {
        let mut idx = Index::new();
        for id in ids {
            let path = join(&recs, &[&key_number(id).unwrap_or_default()]);
            let reps = record_of(m, &path).fields.remove(&field);
            for k in record_keys(reps.as_ref(), reps.as_ref(), ty) {
                idx.entry((Sub::Whole, k)).or_default().insert(id);
            }
        }
        return Ok(idx);
    }
    let mut texts: Vec<(u32, String)> = Vec::new();
    for id in ids {
        let path = join(&recs, &[&key_number(id).unwrap_or_default()]);
        let reps = record_of(m, &path).fields.remove(&field);
        texts.extend(
            texts_or_empty(reps.as_ref())
                .into_iter()
                .map(|s| (id, s.to_string())),
        );
    }
    index_of(texts.iter().map(|(i, s)| (*i, s.as_str())), lang)
}

/// Rebuilds the index of `field` in `table` from the records' values (every
/// repetition), in `lang`. A value without a key ([`KeyError`]) is
/// refused and nothing is written. The full rebuild of REC-05 §2.4: the
/// counters `10` / `11` are rewritten, and an index left with no pair is
/// removed; W4 is not touched (the caller's [`crate::fields::set_options`]).
pub fn build_index(
    file: &mut Vec<u8>,
    table: u32,
    field: u16,
    lang: Lang,
    layout: Layout,
) -> Result<(), IndexError> {
    let before = items(file)?;
    let t = table_key(&before, table)?;
    let node = field_node(&t, field)?;
    let idx = rebuild(&before, &t, field, lang)?;
    let mut m = before.clone();
    write_to(&mut m, &node, &idx, key_type(&before, &t, field).is_some());
    commit(file, &before, &m, layout)?;
    Ok(())
}

/// What [`verify_index`] found, as (sub-index, key) → record ids.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IndexDiff {
    /// In a rebuild, not stored: a whole missing key (absent from the
    /// stored index), or the ids missing under a stored key.
    pub missing: Index,
    /// Stored, not in a rebuild: a whole extra key, or extra ids.
    pub extra: Index,
}

impl IndexDiff {
    pub fn is_empty(&self) -> bool {
        self.missing.is_empty() && self.extra.is_empty()
    }
}

/// Keeps only the sub-indexes `subs` of `idx` (W4 flags them: a word-only
/// index, as FileMaker Pro rebuilds in REC-03b I3, gets no `00`); all of
/// them when `subs` is empty (an index on disk with no flag).
pub(crate) fn keep_subs(idx: &mut Index, subs: &[Sub]) {
    if !subs.is_empty() {
        idx.retain(|(s, _), _| subs.contains(s));
    }
}

/// `a` − `b`, key by key; keys left with no id are dropped.
fn minus(a: &Index, b: &Index) -> Index {
    a.iter()
        .map(|(k, ids)| (k.clone(), b.get(k).map_or_else(|| ids.clone(), |o| ids - o)))
        .filter(|(_, s)| !s.is_empty())
        .collect()
}

/// Diagnostic for tests and tools only: the stored index of `field`
/// against a rebuild in `lang`. REC-03b §2.1: FileMaker Pro never checks
/// an index against the data, and neither does the reader: nothing calls
/// this on open. A field without an index on disk reads as empty, so
/// every rebuilt key is missing. A value without a key is
/// [`IndexError::Key`].
pub fn verify_index(
    file: &[u8],
    table: u32,
    field: u16,
    lang: Lang,
) -> Result<IndexDiff, IndexError> {
    let m = items(file)?;
    let t = table_key(&m, table)?;
    let stored = read_from(&m, &field_node(&t, field)?)?;
    let mut built = rebuild(&m, &t, field, lang)?;
    keep_subs(
        &mut built,
        &crate::fields::flagged_subs(&m, &t, u32::from(field)),
    );
    Ok(IndexDiff {
        missing: minus(&built, &stored),
        extra: minus(&stored, &built),
    })
}

/// The fields of `table` that have an index on disk whose language
/// `langs` does not give (an [`crate::options::IndexLang::Other`] code, or
/// a field the caller left out). The record writer drops such an index
/// when it changes one of the field's values (REC-03b §2.2,
/// [`crate::records`]); every given language is maintained, exactly or
/// by dropping.
pub fn unmaintained_indexes(
    file: &[u8],
    table: u32,
    langs: &BTreeMap<u16, Lang>,
) -> Result<Vec<u16>, IndexError> {
    let m = items(file)?;
    let t = table_key(&m, table)?;
    Ok(indexed_fields(&m, &t)
        .into_iter()
        .filter(|f| !langs.contains_key(f))
        .collect())
}

/// The fields with anything under `t/01`.
pub(crate) fn indexed_fields(m: &Items, t: &Key) -> BTreeSet<u16> {
    let pre = vec![t.clone(), vec![INDEXES]];
    m.keys()
        .filter(|k| k.full.len() > pre.len() && k.full.starts_with(&pre))
        .filter_map(|k| parse_field_key(&k.full[pre.len()]))
        .filter(|&(_, rep)| rep == 1)
        .map(|(f, _)| f)
        .collect()
}

/// The fields [`rebuild_indexes`] visits: an index on disk or W4 index
/// bits in the definition.
fn rebuilt_fields(m: &Items, t: &Key) -> BTreeSet<u16> {
    let mut fields = indexed_fields(m, t);
    fields.extend(
        crate::fields::read_fc(m, t)
            .fields
            .keys()
            .filter(|&&f| !crate::fields::flagged_subs(m, t, f).is_empty())
            .filter_map(|&f| u16::try_from(f).ok()),
    );
    fields
}

/// Whether [`rebuild_indexes`] has a field of `table` to rebuild.
pub fn has_indexes(file: &[u8], table: u32) -> Result<bool, IndexError> {
    let m = items(file)?;
    Ok(!rebuilt_fields(&m, &table_key(&m, table)?).is_empty())
}

/// Every index of `table` rebuilt from the records in one commit: the
/// full rebuild of REC-05 §2.4, as the application runs it when it saves.
/// Visited: the fields with an index on disk or W4 index bits.
/// - Number, date, time and timestamp fields (REC-04): as [`build_index`].
/// - Text fields, in their W3 language, as [`build_index`]: only the
///   sub-indexes W4 flags (all when none is, as [`verify_index`]).
/// - A text field with no language (an
///   [`crate::options::IndexLang::Other`] code) or with a value that has
///   no key is dropped (REC-03b §2.2: subtree removed, W4 `8000` /
///   `2000` cleared): never left stale.
///
/// Returns the dropped fields.
///
/// [`has_indexes`] tells, on any image holding the table's catalog
/// entry, definitions and indexes (records not needed), whether there is
/// anything to rebuild.
pub fn rebuild_indexes(
    file: &mut Vec<u8>,
    table: u32,
    layout: Layout,
) -> Result<Vec<u16>, IndexError> {
    use crate::fields::{drop_index, flagged_subs, read_fc};
    let before = items(file)?;
    let t = table_key(&before, table)?;
    let fc = read_fc(&before, &t);
    let fields = rebuilt_fields(&before, &t);
    // No index: nothing to write (a large file's copy and comparison
    // cost seconds).
    if fields.is_empty() {
        return Ok(Vec::new());
    }
    let mut m = before.clone();
    let mut dropped = Vec::new();
    for f in fields {
        let node = field_node(&t, f)?;
        if key_type(&before, &t, f).is_some() {
            write_to(
                &mut m,
                &node,
                &rebuild(&before, &t, f, Lang::Unicode)?,
                true,
            );
            continue;
        }
        let lang = fc
            .fields
            .get(&u32::from(f))
            .and_then(|d| d.definition)
            .and_then(|d| d.options().index_lang().lang());
        match lang.map(|l| rebuild(&before, &t, f, l)) {
            Some(Ok(mut idx)) => {
                keep_subs(&mut idx, &flagged_subs(&before, &t, u32::from(f)));
                write_to(&mut m, &node, &idx, false);
            }
            None | Some(Err(IndexError::Key(..))) => {
                drop_index(&mut m, &t, u32::from(f))?;
                dropped.push(f);
            }
            Some(Err(e)) => return Err(e),
        }
    }
    commit(file, &before, &m, layout)?;
    Ok(dropped)
}

/// [`rebuild_indexes`] after a change of the records `records` of
/// `table` only (REC-05 §2.3: the index follows each change): every key
/// of each index loses those records, then gets back the ones still in
/// the file under their current values' keys; the counters are
/// rewritten. Reads the table catalog, the table's field catalog and
/// indexes and those records, not the whole file. When a field has W4
/// index bits but no index on disk, every index is rebuilt in full
/// ([`rebuild_indexes`]). Returns the dropped fields.
pub fn update_indexes(
    file: &mut Vec<u8>,
    table: u32,
    records: &BTreeSet<u32>,
    layout: Layout,
) -> Result<Vec<u16>, IndexError> {
    use crate::fields::{drop_index, flagged_subs, read_fc};
    let t = key_number(table).ok_or(IndexError::NoTable(table))?;
    let mut prefixes = vec![
        crate::tables::base(&TABLES),
        crate::fields::base(&t),
        vec![t.clone(), vec![INDEXES]],
    ];
    for &r in records {
        prefixes.push(vec![
            t.clone(),
            vec![RECORDS],
            key_number(r).ok_or(IndexError::NoTable(table))?,
        ]);
    }
    // The catalogs first: with no index to rebuild, the records are not
    // read (they do not change which fields are).
    let mut before = Items::new();
    for items in crate::tree::scan_under_each(file, &prefixes[..3])? {
        before.extend(items);
    }
    let t = table_key(&before, table)?;
    let fields = rebuilt_fields(&before, &t);
    if fields.is_empty() {
        return Ok(Vec::new());
    }
    for items in crate::tree::scan_under_each(file, &prefixes[3..])? {
        before.extend(items);
    }
    let stored = indexed_fields(&before, &t);
    if !fields.is_subset(&stored) {
        return rebuild_indexes(file, table, layout);
    }
    let fc = read_fc(&before, &t);
    // The stored index without `records`, plus `fresh` (built from those
    // records alone: `before` holds no other).
    let merged = |node: &[Key], fresh: Index| -> Result<Index, IndexError> {
        let mut idx = read_from(&before, node)?;
        for ids in idx.values_mut() {
            ids.retain(|id| !records.contains(id));
        }
        for (k, ids) in fresh {
            idx.entry(k).or_default().extend(ids);
        }
        idx.retain(|_, ids| !ids.is_empty());
        Ok(idx)
    };
    let mut m = before.clone();
    let mut dropped = Vec::new();
    for f in fields {
        let node = field_node(&t, f)?;
        if key_type(&before, &t, f).is_some() {
            let idx = merged(&node, rebuild(&before, &t, f, Lang::Unicode)?)?;
            write_to(&mut m, &node, &idx, true);
            continue;
        }
        let lang = fc
            .fields
            .get(&u32::from(f))
            .and_then(|d| d.definition)
            .and_then(|d| d.options().index_lang().lang());
        match lang.map(|l| rebuild(&before, &t, f, l)) {
            Some(Ok(fresh)) => {
                let mut idx = merged(&node, fresh)?;
                keep_subs(&mut idx, &flagged_subs(&before, &t, u32::from(f)));
                write_to(&mut m, &node, &idx, false);
            }
            None | Some(Err(IndexError::Key(..))) => {
                drop_index(&mut m, &t, u32::from(f))?;
                dropped.push(f);
            }
            Some(Err(e)) => return Err(e),
        }
    }
    commit(file, &before, &m, layout)?;
    Ok(dropped)
}

/// Writes `idx` as the index of `field` in `table` with REC-05's writer
/// (shortest record sets, counters `10` / `11`, `10` only for a REC-04
/// field; the subtree removed when no pair is left). W4 is not touched.
pub fn write_index(
    file: &mut Vec<u8>,
    table: u32,
    field: u16,
    idx: &Index,
    layout: Layout,
) -> Result<(), IndexError> {
    let before = items(file)?;
    let t = table_key(&before, table)?;
    let mut m = before.clone();
    let keyed = key_type(&before, &t, field).is_some();
    write_to(&mut m, &field_node(&t, field)?, idx, keyed);
    commit(file, &before, &m, layout)?;
    Ok(())
}
