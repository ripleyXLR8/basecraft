//! REC-08 v1.3: container fields.
//!
//! - [`create_container_field`]: a container field (§2.1), embedded or
//!   with open external storage (definition byte 10 = `30`, key `26`,
//!   node `27` holding the path as a text-constant calculation, CAL-42a).
//! - The record value (§2.2) is a text ([`Value`]): the store entry's
//!   number in two digits plus [`MARKER`] (stored in the SCH-02 §2.8 node
//!   form by [`crate::text`]), or the two reference lines. Callers put
//!   [`Value::text`] into the record like any other text.
//! - IO-06 §2.2: a picture imported from a folder by reference,
//!   [`Value::Picture`], `image:` + the absolute path
//!   (`image:/C:/…/imp/a.png`). 🔸 IO-06 gives only what `GetAsText`
//!   begins with and the file name, not the stored form: the record text
//!   is taken to be that text, its first line read as the path (any
//!   further line is dropped).
//! - The store `t/1F` (§2.3): [`insert`] (sharing identical contents,
//!   §2.4), [`release`], [`read`], [`get_as_text`] (§2.6);
//!   [`embed_external`] for STO-07 v1.1 §2.3.1 (self-contained copy).
//! - External files (§2.5) go through a [`Disk`]: [`DirDisk`] on the file
//!   system, [`MemDisk`] in memory.
//!
//! - SEC-04 v1.0, secure storage: [`insert_secure`], [`secure_path`],
//!   [`encrypt_secure`] / [`decrypt_secure`]; [`read`], [`release`] and
//!   [`get_as_text`] take secure entries too.
//!
//! Choices where the spec is silent, each marked "chosen":
//! - (v1.3) sharing is by key `04`, [`entry_md5`] (name, kind, bytes,
//!   size + MD5, folder): the store has no field key, so two fields of a
//!   table with the same form share too (🔸 §2.4);
//! - an entry whose reference count falls to 0 is removed, with its
//!   external file (🔸 §5); header `00` keeps the last id;
//! - (v1.1) `REMO` and the remote stream's name are raw UTF-8, not XOR-5A;
//!   `FNAM` is SCSU XOR-5A with a 2-byte *character* count;
//! - header `08` values and `00` use the catalog id form (`01 01`);
//! - an id above `FF` is written with all its hex digits (🔸 §5);
//! - SEC-04: an image keeps its image streams (`SIZE`, `DPI_`, `pngF`) as
//!   in open storage (🔸 not observed); a secure file is decrypted to
//!   the plain size stated in its remote stream, padding not checked
//!   (§2.5: a damaged file gives no alert).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;

use crate::fields::{self, DataType, FieldError, NewField};
use crate::stream::{EncodeError, Event, FileError, FullKey, Key, SliceHeader, View, join_slices};
use crate::tables::{
    self, Author, Items, Name, commit, get, id_value, join, key_number, marker, parse_id_value,
    parse_key_number, remove_under,
};
use crate::text::{char_count, decode_text, encode_text};
use crate::tree::{ItemKey, ItemKind};
use crate::update::{Layout, UpdateError};

/// The container store under the table subtree (`t/1F`).
pub const STORE: u8 = 0x1F;
/// The marker after the entry number in a record value (§2.2): SCSU
/// `1B 68 80` = U+E000 (v1.1: window code `68` is offset E000).
pub const MARKER: char = '\u{E000}';
/// The base-directory catalogue (v1.3 §2.1).
const BASE_DIRECTORIES: u8 = 38;
/// The entry key `D8` (v1.4 §2.3).
const D8: u8 = 0xD8;
/// The entry key `FC` and its `FC01`–`FC03`.
const FC: u8 = 0xFC;
/// Definition byte 10 of a field with open external storage.
pub const EXTERNAL_BYTE: u8 = 0x30;

const HEADER: u8 = 0x01;
const ENTRIES: u8 = 0x05;
const LAST_ID: u8 = 0x00;
const COUNT: u8 = 0x04;
const PRESENT: u8 = 0x07;
const BY_UID: u8 = 0x08;
const DIRECTORY: u8 = 0x02;
const UID: u8 = 0x04;
const REFS: u8 = 0x12;
const KEY_26: u8 = 0x26;
const PATH_NODE: u8 = 0x27;

pub const FILE: [u8; 4] = *b"FILE";
pub const PNGF: [u8; 4] = *b"PNGf";
pub const SIZE: [u8; 4] = *b"SIZE";
pub const FNAM: [u8; 4] = *b"FNAM";
pub const REMO: [u8; 4] = *b"REMO";
/// SEC-04 §2.2: 32 random bytes, the first 16 the AES-128 key.
pub const ENCR: [u8; 4] = *b"ENCR";
/// SEC-04 §2.4: the fixed IV of every secure file.
pub const SECURE_IV: [u8; 16] = [
    0x30, 0x38, 0x30, 0x35, 0x39, 0x37, 0x46, 0x4D, 0x49, 0xA6, 0xF2, 0x44, 0x61, 0x65, 0x64, 0x72,
];

const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];

/// Why a container operation failed. The file is unchanged except for
/// [`ContainerError::Update`] (🔸 STO-05) and a [`Disk`] failure after
/// the store was written.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContainerError {
    File(FileError),
    Encode(EncodeError),
    Update(UpdateError),
    Field(FieldError),
    /// A [`Disk`] error, as text.
    Io(String),
    /// No key form for this table or entry id.
    NoId,
    /// The record value is neither form of §2.2.
    BadValue,
    /// No store entry with this id.
    NoEntry(u32),
    /// An entry whose streams are not those of §2.3.
    BadEntry(u32),
    /// An external file whose size or MD5 is not the stored one.
    Mismatch(String),
}

impl fmt::Display for ContainerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "container: {self:?}")
    }
}

impl std::error::Error for ContainerError {}

impl From<FileError> for ContainerError {
    fn from(e: FileError) -> Self {
        Self::File(e)
    }
}
impl From<EncodeError> for ContainerError {
    fn from(e: EncodeError) -> Self {
        Self::Encode(e)
    }
}
impl From<UpdateError> for ContainerError {
    fn from(e: UpdateError) -> Self {
        Self::Update(e)
    }
}
impl From<FieldError> for ContainerError {
    fn from(e: FieldError) -> Self {
        Self::Field(e)
    }
}
impl From<std::io::Error> for ContainerError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e.to_string())
    }
}

// ---------------------------------------------------------------- disk

/// Where external files live: paths are relative to the database's
/// folder, `/`-separated (`fnd/fnd/fE/hello.txt`).
pub trait Disk {
    fn read(&self, path: &str) -> std::io::Result<Vec<u8>>;
    fn write(&mut self, path: &str, bytes: &[u8]) -> std::io::Result<()>;
    fn remove(&mut self, path: &str) -> std::io::Result<()>;
}

/// Files in memory, for tests.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemDisk(pub BTreeMap<String, Vec<u8>>);

impl Disk for MemDisk {
    fn read(&self, path: &str) -> std::io::Result<Vec<u8>> {
        self.0
            .get(path)
            .cloned()
            .ok_or_else(|| std::io::ErrorKind::NotFound.into())
    }
    fn write(&mut self, path: &str, bytes: &[u8]) -> std::io::Result<()> {
        self.0.insert(path.to_string(), bytes.to_vec());
        Ok(())
    }
    fn remove(&mut self, path: &str) -> std::io::Result<()> {
        self.0
            .remove(path)
            .map(|_| ())
            .ok_or_else(|| std::io::ErrorKind::NotFound.into())
    }
}

/// Files under a folder of the file system: the database's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DirDisk(pub PathBuf);

impl Disk for DirDisk {
    fn read(&self, path: &str) -> std::io::Result<Vec<u8>> {
        std::fs::read(self.0.join(path))
    }
    fn write(&mut self, path: &str, bytes: &[u8]) -> std::io::Result<()> {
        let p = self.0.join(path);
        if let Some(dir) = p.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Never a partial file under the final name: it would count as saved.
        crate::session::write_atomic(&p, bytes)
    }
    fn remove(&mut self, path: &str) -> std::io::Result<()> {
        std::fs::remove_file(self.0.join(path))
    }
}

/// The disk path of an external file (§2.5, v1.3 B01): the base folder
/// ([`base_folder`], `fnd/`), the `REMO` folder, the name.
pub fn disk_path(base: &str, folder: &str, name: &str) -> String {
    format!("{base}{folder}{name}")
}

/// The base folder of open storage, relative to the database's folder
/// (v1.3 §2.1): catalogue 38, entry 0, key `10` (XOR-5A text), `fnd/` in
/// the analyst's files; empty when the file has none.
pub fn base_folder(file: &[u8]) -> Result<String, ContainerError> {
    let cat = [vec![BASE_DIRECTORIES]];
    Ok(base_folder_in(&tables::items_under(file, &cat)?))
}

/// REC-08 v1.6 §2.7, *Gérer les conteneurs* › *Créer…* / *Modifier…* /
/// *Supprimer*: sets entry 0's folder (key `10`), making the catalogue
/// as a new file gets it (v1.5 B10: header `00` = `04 00000000`, `04` =
/// count 1; entry `00000000` with `10`, `F0` = `01` and a new `D8`) when
/// it has none. `None` removes the catalogue: a new file's state (B10).
// ponytail: one base folder (entry 0); the ids of further entries were not
// observed.
pub fn set_base_folder(
    file: &mut Vec<u8>,
    folder: Option<&str>,
    layout: Layout,
) -> Result<(), ContainerError> {
    let cat = vec![vec![BASE_DIRECTORIES]];
    let before = tables::items_under(file, &cat)?;
    let mut m = before.clone();
    match folder {
        None => remove_under(&mut m, &cat),
        Some(f) => {
            let ent = join(&cat, &[&[ENTRIES]]);
            let old = [vec![0u8], vec![0u8; 4]]
                .into_iter()
                .map(|id| join(&ent, &[&id]))
                .find(|e| m.keys().any(|k| k.full.starts_with(e)));
            let e = match old {
                Some(e) => e,
                None => {
                    let h = join(&cat, &[&[HEADER]]);
                    for n in [cat.clone(), h.clone(), ent.clone()] {
                        marker(&mut m, &n);
                    }
                    m.insert(ItemKey::value(join(&h, &[&[LAST_ID]])), vec![4, 0, 0, 0, 0]);
                    m.insert(ItemKey::value(join(&h, &[&[COUNT]])), vec![0, 0, 0, 1]);
                    let e = join(&ent, &[&[0; 4]]);
                    marker(&mut m, &e);
                    m.insert(ItemKey::value(join(&e, &[&[0xF0]])), vec![1]);
                    m.insert(ItemKey::value(join(&e, &[&[D8]])), tables::new_uid());
                    e
                }
            };
            tables::set_text(&mut m, &join(&e, &[&[tables::NAME]]), f)?;
        }
    }
    tables::commit(file, &before, &m, layout)?;
    Ok(())
}

fn base_folder_in(m: &Items) -> String {
    // Entry 0, its key in the one-byte or the four-byte number form.
    [vec![0u8], vec![0u8; 4]]
        .into_iter()
        .find_map(|id| {
            tables::get_text(
                m,
                &[
                    vec![BASE_DIRECTORIES],
                    vec![ENTRIES],
                    id,
                    vec![tables::NAME],
                ],
            )
        })
        .unwrap_or_default()
}

// ---------------------------------------------------------------- MD5

/// MD5 (RFC 1321) of `data`.
pub fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 16] = [7, 12, 17, 22, 5, 9, 14, 20, 4, 11, 16, 23, 6, 10, 15, 21];
    let k: [u32; 64] =
        std::array::from_fn(|i| ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32);
    let mut h: [u32; 4] = [0x6745_2301, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_le_bytes());
    for chunk in msg.as_chunks::<64>().0 {
        let words = chunk.as_chunks::<4>().0;
        let m: [u32; 16] = std::array::from_fn(|i| u32::from_le_bytes(words[i]));
        let [mut a, mut b, mut c, mut d] = h;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let t = d;
            d = c;
            c = b;
            b = b.wrapping_add(
                a.wrapping_add(f)
                    .wrapping_add(k[i])
                    .wrapping_add(m[g])
                    .rotate_left(S[i / 16 * 4 + i % 4]),
            );
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0; 16];
    for (i, x) in h.iter().enumerate() {
        out[4 * i..4 * i + 4].copy_from_slice(&x.to_le_bytes());
    }
    out
}

// ---------------------------------------------------------------- streams

/// A PNG's width and height from its `IHDR`, if `bytes` is a PNG whose
/// dimensions fit 2 bytes.
pub fn png_size(bytes: &[u8]) -> Option<(u16, u16)> {
    if bytes.get(..8)? != PNG_SIGNATURE || bytes.get(12..16)? != b"IHDR" {
        return None;
    }
    let be = |i: usize| -> Option<u16> {
        u16::try_from(u32::from_be_bytes(bytes.get(i..i + 4)?.try_into().ok()?)).ok()
    };
    Some((be(16)?, be(20)?))
}

/// `JPEG`, `GIFf`, `DPI_` (v1.3 §2.3, H03–H05).
pub const JPEG: [u8; 4] = *b"JPEG";
pub const GIFF: [u8; 4] = *b"GIFf";
pub const DPI: [u8; 4] = *b"DPI_";
/// The content tags in their embedded form (external: [`swap_case`]).
pub const CONTENT: [[u8; 4]; 4] = [FILE, PNGF, JPEG, GIFF];

/// An entry's content tag in its embedded form, whether it is stored
/// embedded or external.
fn content_tag(streams: &Streams) -> Option<[u8; 4]> {
    CONTENT
        .into_iter()
        .find(|t| streams.contains_key(t) || streams.contains_key(&swap_case(*t)))
}

/// What the store keeps of an image (v1.3 H03–H05): its content tag
/// (`PNGf`, `JPEG`, `GIFf`), width and height, and the resolution the
/// file states (PNG `pHYs` in metres, JPEG JFIF density in inches), x
/// then y; `None` without one (GIF never states one).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Image {
    pub tag: [u8; 4],
    pub size: (u16, u16),
    pub dpi: Option<(u16, u16)>,
}

/// The image `bytes` is, by signature: PNG, JPEG or GIF.
pub fn image_info(bytes: &[u8]) -> Option<Image> {
    let be16 = |i: usize| Some(u16::from_be_bytes([*bytes.get(i)?, *bytes.get(i + 1)?]));
    let le16 = |i: usize| Some(u16::from_le_bytes([*bytes.get(i)?, *bytes.get(i + 1)?]));
    let be32 = |i: usize| Some(u32::from_be_bytes(bytes.get(i..i + 4)?.try_into().ok()?));
    if let Some(size) = png_size(bytes) {
        // pHYs: x and y pixels per unit, unit 1 = the metre.
        let dpi = bytes.windows(4).position(|w| w == b"pHYs").and_then(|at| {
            let per_inch = |ppm: u32| (f64::from(ppm) * 0.0254).round() as u16;
            (*bytes.get(at + 12)? == 1)
                .then_some((per_inch(be32(at + 4)?), per_inch(be32(at + 8)?)))
        });
        return Some(Image {
            tag: PNGF,
            size,
            dpi,
        });
    }
    if bytes.starts_with(b"GIF8") {
        return Some(Image {
            tag: GIFF,
            size: (le16(6)?, le16(8)?),
            dpi: None,
        });
    }
    if !bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return None;
    }
    // JFIF: APP0 `JFIF\0`, units (1 = per inch), x and y density.
    let dpi = (bytes.get(6..11) == Some(b"JFIF\0") && bytes.get(13) == Some(&1))
        .then(|| Some((be16(14)?, be16(16)?)))
        .flatten();
    let mut i = 2;
    while i + 9 < bytes.len() {
        let m = *bytes.get(i + 1)?;
        // A start of frame: C0–CF but C4, C8, CC.
        if (0xC0..=0xCF).contains(&m) && ![0xC4, 0xC8, 0xCC].contains(&m) {
            return Some(Image {
                tag: JPEG,
                size: (be16(i + 7)?, be16(i + 5)?),
                dpi,
            });
        }
        i += 2 + usize::from(be16(i + 2)?);
    }
    None
}

/// A tag with every letter's case swapped (`FILE` → `file`, `PNGf` →
/// `pngF`): the external form of a content stream (§2.3).
pub fn swap_case(tag: [u8; 4]) -> [u8; 4] {
    tag.map(|b| if b.is_ascii_alphabetic() { b ^ 0x20 } else { b })
}

/// The stream directory `02`: a 2-byte count, then per stream its tag and
/// 4-byte length, in tag order.
pub fn encode_directory(streams: &BTreeMap<[u8; 4], Vec<u8>>) -> Vec<u8> {
    let mut out = (streams.len() as u16).to_be_bytes().to_vec();
    for (tag, v) in streams {
        out.extend_from_slice(tag);
        out.extend_from_slice(&(v.len() as u32).to_be_bytes());
    }
    out
}

/// Reads an [`encode_directory`] value.
pub fn parse_directory(v: &[u8]) -> Option<Vec<([u8; 4], u32)>> {
    let (n, mut r) = v.split_at_checked(2)?;
    let n = u16::from_be_bytes([n[0], n[1]]);
    let mut out = Vec::new();
    for _ in 0..n {
        let (e, rest) = r.split_at_checked(8)?;
        out.push((
            e[..4].try_into().ok()?,
            u32::from_be_bytes(e[4..].try_into().ok()?),
        ));
        r = rest;
    }
    r.is_empty().then_some(out)
}

/// `FNAM` (SCH-04 §2.5 path list): count 1, a length byte and the kind
/// (`file` or `image`), a 2-byte character count (v1.1, UTF-16 units) and
/// the name; texts SCSU XOR-5A.
pub fn encode_fnam(kind: &str, name: &str) -> Option<Vec<u8>> {
    let (k, n) = (encode_text(kind), encode_text(name));
    let mut out = 1u32.to_be_bytes().to_vec();
    out.push(u8::try_from(k.len()).ok()?);
    out.extend(k);
    out.extend_from_slice(&u16::try_from(char_count(name)).ok()?.to_be_bytes());
    out.extend(n);
    Some(out)
}

/// Reads an [`encode_fnam`] value: (kind, name).
pub fn parse_fnam(v: &[u8]) -> Option<(String, String)> {
    let (n, r) = v.split_at_checked(4)?;
    if n != [0, 0, 0, 1] {
        return None;
    }
    let (&kl, r) = r.split_first()?;
    let (k, r) = r.split_at_checked(usize::from(kl))?;
    let (nl, r) = r.split_at_checked(2)?;
    let nl = usize::from(u16::from_be_bytes([nl[0], nl[1]]));
    let name = decode_text(r).ok()?;
    (char_count(&name) == nl).then_some(())?;
    Some((decode_text(k).ok()?, name))
}

/// `REMO`: 8 zero bytes, the folder, `00`.
pub fn encode_remo(folder: &str) -> Vec<u8> {
    [&[0; 8][..], folder.as_bytes(), &[0]].concat()
}

/// Reads an [`encode_remo`] value.
pub fn parse_remo(v: &[u8]) -> Option<String> {
    let rest = v.strip_prefix(&[0; 8])?.strip_suffix(&[0])?;
    String::from_utf8(rest.to_vec()).ok()
}

/// The remote stream (`file`, `pngF`): size (8 bytes little-endian), MD5,
/// name, `00`.
pub fn encode_remote(size: u64, md5: [u8; 16], name: &str) -> Vec<u8> {
    [&size.to_le_bytes()[..], &md5, name.as_bytes(), &[0]].concat()
}

/// Reads an [`encode_remote`] value: (size, MD5, name).
pub fn parse_remote(v: &[u8]) -> Option<(u64, [u8; 16], String)> {
    let (s, r) = v.split_at_checked(8)?;
    let (h, r) = r.split_at_checked(16)?;
    let name = String::from_utf8(r.strip_suffix(&[0])?.to_vec()).ok()?;
    Some((
        u64::from_le_bytes(s.try_into().ok()?),
        h.try_into().ok()?,
        name,
    ))
}

/// The streams of a content (§2.3): embedded with `external` `None`,
/// else external under (folder, name on disk). An image ([`image_info`])
/// gets its tag, `SIZE` (width then height) and, when the file states a
/// resolution, `DPI_` (x then y, v1.3); the name on disk differs from
/// `name` after a clash (`p_1.png`, v1.3 §2.5), `FNAM` keeps `name`.
pub fn streams_of(name: &str, bytes: &[u8], external: Option<(&str, &str)>) -> Option<Streams> {
    let image = image_info(bytes);
    let (kind, tag) = match image {
        Some(i) => ("image", i.tag),
        None => ("file", FILE),
    };
    let mut s = Streams::new();
    s.insert(FNAM, encode_fnam(kind, name)?);
    if let Some(i) = image {
        s.insert(
            SIZE,
            [i.size.0.to_be_bytes(), i.size.1.to_be_bytes()].concat(),
        );
        if let Some((x, y)) = i.dpi {
            s.insert(DPI, [x.to_be_bytes(), y.to_be_bytes()].concat());
        }
    }
    match external {
        None => {
            s.insert(tag, bytes.to_vec());
        }
        Some((f, on_disk)) => {
            s.insert(REMO, encode_remo(f));
            s.insert(
                swap_case(tag),
                encode_remote(bytes.len() as u64, md5(bytes), on_disk),
            );
        }
    }
    Some(s)
}

/// Key `04` of an entry (v1.3 §2.3): the MD5 of its streams in tag
/// order, each its tag then its bytes. An external entry's content
/// stream counts in its embedded form, the upper-case tag followed by
/// `content` (the file's bytes); `REMO` and the rest as stored; `ENCR`
/// not at all (SEC-04 §2.2).
pub fn entry_md5(streams: &Streams, content: &[u8]) -> [u8; 16] {
    let mut s: BTreeMap<[u8; 4], &[u8]> = streams.iter().map(|(t, v)| (*t, v.as_slice())).collect();
    s.remove(&ENCR);
    if streams.contains_key(&REMO)
        && let Some(t) = content_tag(streams)
    {
        s.remove(&swap_case(t));
        s.insert(t, content);
    }
    let mut all = Vec::new();
    for (t, v) in s {
        all.extend(t);
        all.extend(v);
    }
    md5(&all)
}

/// The name a new external file takes in its folder (v1.3 §2.5, H06;
/// v1.4 H08): `name`, or while `taken` (a file of that name with other
/// content is there) the next free `<stem>_1.<ext>`, `_2`, `_3`…
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, format!(".{e}")),
        _ => (name, String::new()),
    };
    let mut n = name.to_string();
    let mut i = 1;
    while taken(&n) {
        n = format!("{stem}_{i}{ext}");
        i += 1;
    }
    n
}

/// Stream tag → bytes.
pub type Streams = BTreeMap<[u8; 4], Vec<u8>>;

// ---------------------------------------------------------------- secure storage

/// P (SEC-04 §2.3): MD5(key `04` ‖ UTF-16BE `tag`) in upper-case hex;
/// `tag` is the content tag, `FILE` for a file (an image's `PNGf`
/// follows the same rule, chosen: 🔸 images, checked on the repo's
/// fixture).
pub fn secure_name(uid: &[u8], tag: [u8; 4]) -> String {
    let d = md5(&[
        uid,
        &tag.into_iter().flat_map(|b| [0, b]).collect::<Vec<u8>>(),
    ]
    .concat());
    d.iter().map(|b| format!("{b:02X}")).collect()
}

/// The path of a secure file under the base folder (§2.3):
/// `Secure/P0/P1…P28/P28…P31<suffix>` with fewer folders, else
/// `Secure/P0P1/P2P3/P4…/P12…/P20…/P28…<suffix>`.
pub fn secure_path(uid: &[u8], tag: [u8; 4], fewer: bool, suffix: &str) -> String {
    let p = secure_name(uid, tag);
    if fewer {
        format!("Secure/{}/{}/{}{suffix}", &p[..1], &p[1..29], &p[28..])
    } else {
        format!(
            "Secure/{}/{}/{}/{}/{}/{}{suffix}",
            &p[..2],
            &p[2..4],
            &p[4..12],
            &p[12..20],
            &p[20..28],
            &p[28..]
        )
    }
}

/// `REMO` byte 0 of secure storage (§2.2: `09` / `01`): bit `01` secure,
/// bit `08` fewer folders; bit `02` (chosen, 🔸 §4: what FileMaker Server's
/// developer tool writes in a file encrypted at rest, `02` / `0A`) secure
/// with the whole 32-byte `ENCR` as an AES-256 key.
pub const SECURE: u8 = 0x01;
pub const SECURE_AT_REST: u8 = 0x02;
pub const FEWER_FOLDERS: u8 = 0x08;

/// AES-CBC with PKCS#7 padding and the fixed IV (§2.4): AES-128 with a
/// 16-byte `key` (`ENCR`[0..16]), AES-256 with a 32-byte one.
pub fn encrypt_secure(key: &[u8], plain: &[u8]) -> Option<Vec<u8>> {
    use aes::cipher::{BlockModeEncrypt, KeyIvInit, block_padding::Pkcs7};
    let mut buf = plain.to_vec();
    buf.resize(plain.len() / 16 * 16 + 16, 0);
    let n = match key.len() {
        16 => cbc::Encryptor::<aes::Aes128>::new_from_slices(key, &SECURE_IV)
            .ok()?
            .encrypt_padded::<Pkcs7>(&mut buf, plain.len())
            .ok()?
            .len(),
        32 => cbc::Encryptor::<aes::Aes256>::new_from_slices(key, &SECURE_IV)
            .ok()?
            .encrypt_padded::<Pkcs7>(&mut buf, plain.len())
            .ok()?
            .len(),
        _ => return None,
    };
    buf.truncate(n);
    Some(buf)
}

/// Decrypts a secure file (key as in [`encrypt_secure`]) to `size` bytes
/// (padding not checked, chosen: a damaged file still gives bytes, §2.5).
pub fn decrypt_secure(key: &[u8], file: &[u8], size: u64) -> Option<Vec<u8>> {
    use aes::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::NoPadding};
    let mut buf = file.to_vec();
    match key.len() {
        16 => cbc::Decryptor::<aes::Aes128>::new_from_slices(key, &SECURE_IV)
            .ok()?
            .decrypt_padded::<NoPadding>(&mut buf)
            .ok()?,
        32 => cbc::Decryptor::<aes::Aes256>::new_from_slices(key, &SECURE_IV)
            .ok()?
            .decrypt_padded::<NoPadding>(&mut buf)
            .ok()?,
        _ => return None,
    };
    buf.truncate(usize::try_from(size).ok()?);
    Some(buf)
}

/// A secure entry (§2.2): fewer folders, plain size, MD5 of the
/// encrypted file, suffix, key (`ENCR`[0..16], or all 32 bytes at rest).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Secure {
    /// The content tag (`FILE`, `PNGf`).
    pub tag: [u8; 4],
    /// `REMO` byte 0.
    pub flags: u8,
    pub fewer: bool,
    pub size: u64,
    pub md5: [u8; 16],
    pub suffix: String,
    pub key: Vec<u8>,
}

impl Secure {
    /// The file's path under the base folder.
    pub fn path(&self, uid: &[u8]) -> String {
        secure_path(uid, self.tag, self.fewer, &self.suffix)
    }
}

/// The secure-storage streams of `streams`: `ENCR`, an 8-byte `REMO` with
/// bit `01` or `02`, the remote stream.
pub fn secure_streams(streams: &Streams) -> Option<Secure> {
    let encr = streams.get(&ENCR)?;
    let flags = *streams.get(&REMO).filter(|r| r.len() == 8)?.first()?;
    let key = match flags & (SECURE | SECURE_AT_REST) {
        SECURE => encr.get(..16)?,
        SECURE_AT_REST => encr.get(..32)?,
        _ => return None,
    };
    let tag = content_tag(streams)?;
    let (size, md5, suffix) = parse_remote(streams.get(&swap_case(tag))?)?;
    Some(Secure {
        tag,
        flags,
        fewer: flags & FEWER_FOLDERS != 0,
        size,
        md5,
        suffix,
        key: key.to_vec(),
    })
}

/// [`secure_streams`] of an entry.
pub fn secure_of(e: &Entry) -> Option<Secure> {
    secure_streams(&e.streams)
}

/// The suffix of a new secure file (§2.2 `_129`; chosen, 🔸 §4: `_` and
/// the table id, 129 for a file's first table).
pub fn secure_suffix(table: u32) -> String {
    format!("_{table}")
}

/// Turns `streams` (any form: embedded, open or secure) into secure
/// storage of `bytes` (§2.6 writer): `REMO` = `flags` + 7 zeros, 32 random
/// `ENCR` bytes, the remote stream (plain size, MD5 of the encrypted
/// file, `suffix`, `00`). Returns the encrypted file; `None` without
/// random bytes or with flags that are not secure.
pub fn make_secure(
    streams: &mut Streams,
    bytes: &[u8],
    flags: u8,
    suffix: &str,
) -> Option<Vec<u8>> {
    let tag = content_tag(streams).unwrap_or(FILE);
    streams.remove(&tag);
    streams.insert(REMO, [flags, 0, 0, 0, 0, 0, 0, 0].to_vec());
    let mut encr = vec![0u8; 32];
    getrandom::fill(&mut encr).ok()?;
    let key = match flags & (SECURE | SECURE_AT_REST) {
        SECURE => &encr[..16],
        SECURE_AT_REST => &encr[..],
        _ => return None,
    };
    let enc = encrypt_secure(key, bytes)?;
    streams.insert(
        swap_case(tag),
        encode_remote(bytes.len() as u64, md5(&enc), suffix),
    );
    streams.insert(ENCR, encr);
    Some(enc)
}

/// The path of a secure entry's file from the database's folder.
fn secure_disk_path(m: &Items, e: &Entry) -> Option<String> {
    Some(format!(
        "{}{}",
        base_folder_in(m),
        secure_of(e)?.path(&e.uid)
    ))
}

// ---------------------------------------------------------------- store

/// One entry `t/1F/05/<id>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub id: u32,
    /// `02`, raw.
    pub directory: Vec<u8>,
    /// `04`: the 16-byte identifier.
    pub uid: Vec<u8>,
    /// `12`: the reference count.
    pub refs: u32,
    /// The streams, sliced ones joined.
    pub streams: Streams,
}

/// The store `t/1F` of a table.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Store {
    /// Header `00`.
    pub last_id: Option<u32>,
    /// Header `04`.
    pub count: u32,
    pub entries: BTreeMap<u32, Entry>,
}

fn store_base(table: u32) -> Result<FullKey, ContainerError> {
    Ok(vec![
        key_number(table).ok_or(ContainerError::NoId)?,
        vec![STORE],
    ])
}

fn read_store(m: &Items, base: &[Key]) -> Store {
    let h = join(base, &[&[HEADER]]);
    let e = join(base, &[&[ENTRIES]]);
    let mut views: BTreeMap<u32, View> = BTreeMap::new();
    for (k, v) in m
        .range(ItemKey::marker(e.clone())..)
        .take_while(|(k, _)| k.full.starts_with(&e))
        .filter(|(k, _)| k.kind == ItemKind::Value && k.full.len() > e.len() + 1)
    {
        if let Some(id) = parse_key_number(&k.full[e.len()]) {
            views
                .entry(id)
                .or_default()
                .insert(k.full[e.len() + 1..].to_vec(), v.clone());
        }
    }
    let entries = views
        .into_iter()
        .map(|(id, mut view)| {
            let heads = join_slices(&mut view);
            let one = |k: u8| view.get(&vec![vec![k]]).cloned();
            let streams = view
                .iter()
                .filter_map(|(k, v)| {
                    let tag: [u8; 4] = k[0].as_slice().try_into().ok()?;
                    (k.len() == 1 || heads.contains(k)).then(|| (tag, v.clone()))
                })
                .collect();
            let entry = Entry {
                id,
                directory: one(DIRECTORY).unwrap_or_default(),
                uid: one(UID).unwrap_or_default(),
                refs: one(REFS)
                    .and_then(|v| Some(u32::from_be_bytes(v.as_slice().try_into().ok()?)))
                    .unwrap_or(0),
                streams,
            };
            (id, entry)
        })
        .collect();
    Store {
        last_id: get(m, join(&h, &[&[LAST_ID]])).and_then(|v| parse_id_value(v)),
        count: get(m, join(&h, &[&[COUNT]]))
            .and_then(|v| Some(u32::from_be_bytes(v.as_slice().try_into().ok()?)))
            .unwrap_or(0),
        entries,
    }
}

/// Reads the container store of table `table`.
pub fn read_store_of(file: &[u8], table: u32) -> Result<Store, ContainerError> {
    Ok(read_store(&tables::items(file)?, &store_base(table)?))
}

/// Writes entry `e` at `at`: `02` from the streams, `04`, `12`, and each
/// stream; one over 1 000 bytes as a node (marker, 4-byte length header,
/// 1 000-byte pieces, STO-04).
fn put_entry(m: &mut Items, at: &[Key], e: &Entry) -> Result<(), EncodeError> {
    // `D8` and `FC…` stay as they are (v1.4: FileMaker keeps `D8`).
    let meta = |k: &ItemKey| {
        matches!(
            k.full.get(at.len()).and_then(|x| x.first()),
            Some(&(D8 | FC))
        )
    };
    m.retain(|k, _| !k.full.starts_with(at) || meta(k));
    marker(m, at);
    let mut put = |k: &[u8], v: Vec<u8>| m.insert(ItemKey::value(join(at, &[k])), v);
    put(&[DIRECTORY], encode_directory(&e.streams));
    put(&[UID], e.uid.clone());
    put(&[REFS], e.refs.to_be_bytes().to_vec());
    for (tag, v) in &e.streams {
        if v.len() <= crate::stream::SLICE_LEN {
            m.insert(ItemKey::value(join(at, &[tag])), v.clone());
            continue;
        }
        let node = join(at, &[tag]);
        marker(m, &node);
        for ev in crate::stream::slice_value(v, SliceHeader::Length)? {
            if let Event::Value { key, value, .. } = ev {
                m.insert(ItemKey::value(join(&node, &[&key])), value);
            }
        }
    }
    Ok(())
}

/// Adds a new entry with `streams` and `refs` (id above every one in
/// use): header `00`, `04`, `07/<id>`, `08/<uid>`, and the entry.
fn add_entry(
    m: &mut Items,
    base: &[Key],
    store: &mut Store,
    streams: Streams,
    uid: [u8; 16],
    refs: u32,
) -> Result<u32, ContainerError> {
    let id = store
        .last_id
        .into_iter()
        .chain(store.entries.keys().copied())
        .max()
        .unwrap_or(0)
        .checked_add(1)
        .ok_or(ContainerError::NoId)?;
    let (key, idv) = key_number(id)
        .zip(id_value(id))
        .ok_or(ContainerError::NoId)?;
    let entry = Entry {
        id,
        directory: Vec::new(),
        uid: uid.to_vec(),
        refs,
        streams,
    };
    let h = join(base, &[&[HEADER]]);
    marker(m, &h);
    m.insert(ItemKey::value(join(&h, &[&[LAST_ID]])), idv.clone());
    m.insert(
        ItemKey::value(join(&h, &[&[COUNT]])),
        (store.count + 1).to_be_bytes().to_vec(),
    );
    marker(m, &join(&h, &[&[PRESENT]]));
    m.insert(ItemKey::value(join(&h, &[&[PRESENT], &key])), Vec::new());
    marker(m, &join(&h, &[&[BY_UID]]));
    m.insert(ItemKey::value(join(&h, &[&[BY_UID], &entry.uid])), idv);
    // v1.4: a random `D8` on the new entry, and on the header when it has
    // none; no `FC` (FileMaker writes a new entry without it).
    let at = join(base, &[&[ENTRIES], &key]);
    put_entry(m, &at, &entry)?;
    m.insert(ItemKey::value(join(&at, &[&[D8]])), tables::new_uid());
    m.entry(ItemKey::value(join(&h, &[&[D8]])))
        .or_insert_with(tables::new_uid);
    store.last_id = Some(id);
    store.count += 1;
    store.entries.insert(id, entry);
    Ok(id)
}

/// Removes entry `id`, its header keys `07` / `08`, and lowers `04`.
/// External files are not touched.
fn drop_entry(
    m: &mut Items,
    base: &[Key],
    store: &mut Store,
    id: u32,
) -> Result<Entry, ContainerError> {
    let entry = store
        .entries
        .remove(&id)
        .ok_or(ContainerError::NoEntry(id))?;
    let key = key_number(id).ok_or(ContainerError::NoId)?;
    let h = join(base, &[&[HEADER]]);
    remove_under(m, &join(base, &[&[ENTRIES], &key]));
    m.remove(&ItemKey::value(join(&h, &[&[PRESENT], &key])));
    m.remove(&ItemKey::value(join(&h, &[&[BY_UID], &entry.uid])));
    store.count = store.count.saturating_sub(1);
    m.insert(
        ItemKey::value(join(&h, &[&[COUNT]])),
        store.count.to_be_bytes().to_vec(),
    );
    Ok(entry)
}

/// A record value of a container field (§2.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// Embedded or external: store entry `id`.
    Entry(u32),
    /// By reference: `file:` and `filewin:` paths.
    Reference { relative: String, absolute: String },
    /// A picture by reference from a folder import (IO-06): the absolute
    /// path after `image:` (`/C:/…/a.png`).
    Picture { path: String },
}

impl Value {
    /// The record's text: `01` + [`MARKER`], or the two reference lines
    /// (CR-separated).
    pub fn text(&self) -> String {
        match self {
            Self::Entry(id) => format!("{id:02X}{MARKER}"),
            Self::Reference { relative, absolute } => {
                format!("file:{relative}\rfilewin:{absolute}")
            }
            Self::Picture { path } => format!("image:{path}"),
        }
    }

    /// The path a reference is read from on a [`Disk`]: `file:`'s relative
    /// path, or a picture's absolute one (`C:/…` without the `/` before a
    /// drive letter); `None` for a store entry.
    pub fn disk_path(&self) -> Option<&str> {
        match self {
            Self::Entry(_) => None,
            Self::Reference { relative, .. } => Some(relative),
            Self::Picture { path } => Some(
                path.strip_prefix('/')
                    .filter(|p| p.as_bytes().get(1) == Some(&b':'))
                    .unwrap_or(path),
            ),
        }
    }

    /// A reference's file name, its path's last part; `None` for a store
    /// entry.
    pub fn file_name(&self) -> Option<&str> {
        self.disk_path()?.rsplit('/').next()
    }

    /// Reads a record's text.
    pub fn parse(text: &str) -> Option<Self> {
        if let Some(d) = text.strip_suffix(MARKER) {
            let hex = |b: u8| b.is_ascii_digit() || (b'A'..=b'F').contains(&b);
            return (d.len() >= 2 && d.bytes().all(hex))
                .then(|| u32::from_str_radix(d, 16).ok().map(Self::Entry))
                .flatten();
        }
        if let Some(p) = text.strip_prefix("image:") {
            let path = p.split('\r').next().unwrap_or_default();
            return (!path.is_empty()).then(|| Self::Picture {
                path: path.to_string(),
            });
        }
        let (a, b) = text.split_once('\r')?;
        Some(Self::Reference {
            relative: a.strip_prefix("file:")?.to_string(),
            absolute: b.strip_prefix("filewin:")?.to_string(),
        })
    }
}

/// Stores a content in table `table`'s store (§2.3–2.5) and returns the
/// record value. `folder` `None` embeds it; `Some` stores it externally
/// under that open-storage folder (`fnd/fE/`), writing the file on `disk`.
/// A PNG (by signature) is an image (`PNGf`, `SIZE`), anything else a file.
/// An entry with exactly these streams is shared: its count `12` goes up
/// and nothing else is written (§2.4).
pub fn insert(
    file: &mut Vec<u8>,
    table: u32,
    name: &str,
    bytes: &[u8],
    folder: Option<&str>,
    disk: &mut dyn Disk,
    layout: Layout,
) -> Result<Value, ContainerError> {
    insert_in(file, table, name, bytes, folder, None, disk, layout)
}

/// SEC-04 §2.6 writer: stores `bytes` in table `table`'s store with
/// secure storage, sharing an entry with the same key `04`. A new entry
/// gets [`make_secure`]'s streams (`REMO` = `flags`: [`SECURE`] or
/// [`SECURE_AT_REST`], with [`FEWER_FOLDERS`]; suffix [`secure_suffix`]),
/// and its encrypted file at [`secure_path`] under the base folder.
pub fn insert_secure(
    file: &mut Vec<u8>,
    table: u32,
    name: &str,
    bytes: &[u8],
    flags: u8,
    disk: &mut dyn Disk,
    layout: Layout,
) -> Result<Value, ContainerError> {
    insert_in(file, table, name, bytes, None, Some(flags), disk, layout)
}

#[allow(clippy::too_many_arguments)]
fn insert_in(
    file: &mut Vec<u8>,
    table: u32,
    name: &str,
    bytes: &[u8],
    folder: Option<&str>,
    secure: Option<u8>,
    disk: &mut dyn Disk,
    layout: Layout,
) -> Result<Value, ContainerError> {
    let base = store_base(table)?;
    let before = tables::items(file)?;
    let mut m = before.clone();
    let mut store = read_store(&m, &base);
    let mut streams =
        streams_of(name, bytes, folder.map(|f| (f, name))).ok_or(ContainerError::NoId)?;
    let mut secure_file = None;
    if let Some(flags) = secure {
        secure_file = Some(
            make_secure(&mut streams, bytes, flags, &secure_suffix(table))
                .ok_or(ContainerError::NoId)?,
        );
    }
    // v1.3: a duplicate is found by key `04` (header `08`), the content
    // not compared (B02).
    let uid = entry_md5(&streams, bytes);
    let e = join(&base, &[&[ENTRIES]]);
    if let Some(found) = store.entries.values().find(|x| x.uid == uid) {
        let mut entry = found.clone();
        entry.refs += 1;
        let at = join(&e, &[&key_number(entry.id).ok_or(ContainerError::NoId)?]);
        m.insert(
            ItemKey::value(join(&at, &[&[REFS]])),
            entry.refs.to_be_bytes().to_vec(),
        );
        commit(file, &before, &m, layout)?;
        return Ok(Value::Entry(entry.id));
    }
    // A name taken on disk by other content: `p_1.png` (H06, H08).
    let dir = base_folder_in(&m);
    let on_disk = match folder {
        Some(f) => free_name(name, |n| {
            disk.read(&disk_path(&dir, f, n)).is_ok_and(|b| b != bytes)
        }),
        None => name.to_string(),
    };
    let streams = match folder {
        Some(f) if on_disk != name => {
            streams_of(name, bytes, Some((f, &on_disk))).ok_or(ContainerError::NoId)?
        }
        _ => streams,
    };
    let secure_path = secure_streams(&streams).map(|s| format!("{dir}{}", s.path(&uid)));
    let id = add_entry(&mut m, &base, &mut store, streams, uid, 1)?;
    if let Some(f) = folder {
        disk.write(&disk_path(&dir, f, &on_disk), bytes)?;
    }
    if let (Some(path), Some(enc)) = (secure_path, secure_file) {
        disk.write(&path, &enc)?;
    }
    commit(file, &before, &m, layout)?;
    Ok(Value::Entry(id))
}

/// `absolute` (a FileMaker absolute path, `/C:/…/sto8src/ref.txt`)
/// relative to the database's folder `folder` (`/C:/…/ctn/`), as the
/// `file:` / `image:` line of a reference (v1.3 R01–R05):
/// `../sto8src/ref.txt`; `ref.txt` beside the file.
pub fn relative_path(folder: &str, absolute: &str) -> String {
    let dir: Vec<&str> = folder.split('/').filter(|s| !s.is_empty()).collect();
    let abs: Vec<&str> = absolute.split('/').filter(|s| !s.is_empty()).collect();
    let common = dir.iter().zip(&abs).take_while(|(a, b)| a == b).count();
    let ups = std::iter::repeat_n("..", dir.len() - common);
    ups.chain(abs[common..].iter().copied())
        .collect::<Vec<_>>()
        .join("/")
}

/// The record text of an insert by reference (v1.3 §2.2, R01–R05), the
/// absolute line's kind ending in `platform` (`win`): a file,
/// `file:<relative>` CR `filewin:<absolute>`; a picture of `size`,
/// `size:<w>,<h>` CR `image:<relative>` CR `imagewin:<absolute>`.
pub fn reference_text(
    picture: Option<(u16, u16)>,
    relative: &str,
    absolute: &str,
    platform: &str,
) -> String {
    match picture {
        None => format!("file:{relative}\rfile{platform}:{absolute}"),
        Some((w, h)) => format!("size:{w},{h}\rimage:{relative}\rimage{platform}:{absolute}"),
    }
}

/// The record value of a content stored by reference (§2.2): no store
/// entry.
pub fn insert_reference(relative: &str, absolute: &str) -> Value {
    Value::Reference {
        relative: relative.to_string(),
        absolute: absolute.to_string(),
    }
}

/// Drops one reference to `value`: the entry's count `12` goes down; at 0
/// the entry, its header keys `07` / `08` and its external file are
/// removed and `04` goes down (chosen, 🔸 §5). A reference value has no
/// entry: nothing changes.
pub fn release(
    file: &mut Vec<u8>,
    table: u32,
    value: &Value,
    disk: &mut dyn Disk,
    layout: Layout,
) -> Result<(), ContainerError> {
    let Value::Entry(id) = *value else {
        return Ok(());
    };
    let base = store_base(table)?;
    let before = tables::items(file)?;
    let mut m = before.clone();
    let mut store = read_store(&m, &base);
    let refs = store
        .entries
        .get(&id)
        .ok_or(ContainerError::NoEntry(id))?
        .refs;
    let key = key_number(id).ok_or(ContainerError::NoId)?;
    let at = join(&base, &[&[ENTRIES], &key]);
    if refs > 1 {
        m.insert(
            ItemKey::value(join(&at, &[&[REFS]])),
            (refs - 1).to_be_bytes().to_vec(),
        );
        commit(file, &before, &m, layout)?;
        return Ok(());
    }
    let entry = drop_entry(&mut m, &base, &mut store, id)?;
    commit(file, &before, &m, layout)?;
    if let Some((folder, name)) = remote_of(&entry).map(|(f, _, n, _)| (f, n)) {
        disk.remove(&disk_path(&base_folder_in(&m), &folder, &name))?;
    }
    if let Some(path) = secure_disk_path(&m, &entry) {
        disk.remove(&path)?;
    }
    Ok(())
}

/// An embedded entry's content (`FILE` or `PNGf`, no `REMO`).
fn embedded_bytes(e: &Entry) -> Option<&Vec<u8>> {
    if e.streams.contains_key(&REMO) {
        return None;
    }
    e.streams.get(&content_tag(&e.streams)?)
}

/// The embedded entry whose content is `bytes`, compared byte for byte
/// (the store keeps no hash of embedded contents, §2.3).
fn same_content(store: &Store, bytes: &[u8]) -> Option<u32> {
    store
        .entries
        .values()
        .find(|e| embedded_bytes(e).is_some_and(|b| b == bytes))
        .map(|e| e.id)
}

/// STO-07 v1.1 §2.3.1: embeds table `table`'s external and by-reference
/// container data, as a self-contained copy does. Files are read from
/// `disk` (the original's folder); nothing is written there.
/// - An open-storage entry whose file has the content of an embedded
///   entry is dropped and its count `12` added to that entry's; record
///   values pointing at it are rewritten. Without such an entry it
///   becomes embedded in place: same id, `file` / `pngF` → `FILE` /
///   `PNGf` with the bytes, `REMO` removed (chosen, 🔸 untested).
/// - A by-reference value of a container field (also an IO-06
///   [`Value::Picture`], read at its absolute path) is embedded: merged into
///   the embedded entry with the same content (count + 1), else a new
///   entry (`FILE` / `PNGf`, `FNAM`, count 1 per value: 🔸 FileMaker
///   showed 2 for one value), and the record value now points at it.
/// - Left as they are (chosen): an external file that cannot be read or
///   whose size / MD5 is not the stored one, a reference that cannot be
///   read, and any entry of another form (secure storage, out of scope).
pub fn embed_external(
    file: &mut Vec<u8>,
    table: u32,
    disk: &dyn Disk,
    layout: Layout,
) -> Result<(), ContainerError> {
    let base = store_base(table)?;
    let before = tables::items(file)?;
    let mut m = before.clone();
    let mut store = read_store(&m, &base);
    let mut remap: BTreeMap<u32, u32> = BTreeMap::new();
    let mut changed: BTreeSet<u32> = BTreeSet::new();
    let dir = base_folder_in(&m);
    let externals: Vec<u32> = store
        .entries
        .values()
        .filter(|e| remote_of(e).is_some())
        .map(|e| e.id)
        .collect();
    for id in externals {
        let Some((folder, size, name, hash)) = store.entries.get(&id).and_then(remote_of) else {
            continue;
        };
        let Ok(bytes) = disk.read(&disk_path(&dir, &folder, &name)) else {
            continue;
        };
        if bytes.len() as u64 != size || md5(&bytes) != hash {
            continue;
        }
        if let Some(to) = same_content(&store, &bytes) {
            let gone = drop_entry(&mut m, &base, &mut store, id)?;
            if let Some(t) = store.entries.get_mut(&to) {
                t.refs += gone.refs;
            }
            remap.insert(id, to);
            changed.insert(to);
        } else if let Some(e) = store.entries.get_mut(&id) {
            let tag = content_tag(&e.streams).unwrap_or(FILE);
            e.streams.remove(&swap_case(tag));
            e.streams.remove(&REMO);
            e.streams.insert(tag, bytes);
            changed.insert(id);
        }
    }
    let fields: BTreeSet<u16> = fields::read_fields(file, table)?
        .fields
        .values()
        .filter(|f| f.definition.and_then(|d| d.data_type()) == Some(DataType::Container))
        .filter_map(|f| u16::try_from(f.id).ok())
        .collect();
    let recs = join(&base[..1], &[&[crate::records::RECORDS]]);
    let ids: BTreeSet<u32> = before
        .keys()
        .filter(|k| k.full.len() > recs.len() && k.full.starts_with(&recs))
        .filter_map(|k| parse_key_number(&k.full[recs.len()]))
        .collect();
    let mut rewrites = Vec::new();
    for rid in ids.into_iter().filter(|_| !fields.is_empty()) {
        let path = join(&recs, &[&key_number(rid).ok_or(ContainerError::NoId)?]);
        let mut rec = crate::record::record_of(&before, &path);
        let mut dirty = false;
        for (_, reps) in rec.fields.iter_mut().filter(|(f, _)| fields.contains(f)) {
            for text in reps.values_mut() {
                let to = match Value::parse(text) {
                    Some(Value::Entry(id)) => remap.get(&id).copied(),
                    Some(v @ (Value::Reference { .. } | Value::Picture { .. })) => {
                        let relative = v.disk_path().unwrap_or_default();
                        let Ok(bytes) = disk.read(relative) else {
                            continue;
                        };
                        let id = match same_content(&store, &bytes) {
                            Some(id) => {
                                if let Some(e) = store.entries.get_mut(&id) {
                                    e.refs += 1;
                                }
                                id
                            }
                            None => {
                                let name = relative.rsplit('/').next().unwrap_or_default();
                                let streams =
                                    streams_of(name, &bytes, None).ok_or(ContainerError::NoId)?;
                                let uid = entry_md5(&streams, &bytes);
                                add_entry(&mut m, &base, &mut store, streams, uid, 1)?
                            }
                        };
                        changed.insert(id);
                        Some(id)
                    }
                    None => None,
                };
                if let Some(id) = to {
                    *text = Value::Entry(id).text();
                    dirty = true;
                }
            }
        }
        if dirty {
            rewrites.push((path, rec));
        }
    }
    for id in changed {
        if let Some(e) = store.entries.get(&id) {
            let key = key_number(id).ok_or(ContainerError::NoId)?;
            put_entry(&mut m, &join(&base, &[&[ENTRIES], &key]), e)?;
        }
    }
    commit(file, &before, &m, layout)?;
    for (path, rec) in rewrites {
        crate::record::write_record(file, &path, &rec, layout)?;
    }
    Ok(())
}

/// An external entry's (folder, size, name, MD5).
fn remote_of(e: &Entry) -> Option<(String, u64, String, [u8; 16])> {
    let folder = parse_remo(e.streams.get(&REMO)?)?;
    let v = e.streams.get(&swap_case(content_tag(&e.streams)?))?;
    let (size, hash, name) = parse_remote(v)?;
    Some((folder, size, name, hash))
}

/// How a container value is stored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Storage {
    Embedded {
        entry: u32,
    },
    External {
        entry: u32,
        folder: String,
    },
    /// SEC-04: secure storage, with fewer folders or not.
    Secure {
        entry: u32,
        fewer: bool,
    },
    Reference {
        relative: String,
        absolute: String,
    },
    /// A picture by reference (IO-06): the path after `image:`.
    Picture {
        path: String,
    },
}

/// A container value read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Container {
    pub storage: Storage,
    /// The file name (`FNAM`, or the reference's last path part).
    pub name: String,
    /// An image's width and height (`SIZE`).
    pub image: Option<(u16, u16)>,
    pub bytes: Vec<u8>,
}

impl Container {
    /// The content's size in bytes (`GetContainerAttribute "fileSize"`).
    pub fn size(&self) -> usize {
        self.bytes.len()
    }
}

fn entry_of(m: &Items, table: u32, id: u32) -> Result<Entry, ContainerError> {
    read_store(m, &store_base(table)?)
        .entries
        .remove(&id)
        .ok_or(ContainerError::NoEntry(id))
}

fn image_of(e: &Entry) -> Option<(u16, u16)> {
    match e.streams.get(&SIZE)?.as_slice() {
        &[a, b, c, d] => Some((u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d]))),
        _ => None,
    }
}

/// Reads `value` of table `table` back: its storage, name, image size and
/// bytes (an external file read from `disk` and checked against its size
/// and MD5; a reference read from `disk` at its relative path, an IO-06
/// picture at its absolute one).
pub fn read(
    file: &[u8],
    table: u32,
    value: &Value,
    disk: &dyn Disk,
) -> Result<Container, ContainerError> {
    let id = match value {
        Value::Entry(id) => *id,
        Value::Reference { relative, absolute } => {
            return Ok(Container {
                storage: Storage::Reference {
                    relative: relative.clone(),
                    absolute: absolute.clone(),
                },
                name: relative.rsplit('/').next().unwrap_or_default().to_string(),
                image: None,
                bytes: disk.read(relative)?,
            });
        }
        v @ Value::Picture { path } => {
            return Ok(Container {
                storage: Storage::Picture { path: path.clone() },
                name: v.file_name().unwrap_or_default().to_string(),
                image: None,
                bytes: disk.read(v.disk_path().unwrap_or_default())?,
            });
        }
    };
    let m = tables::items(file)?;
    let e = entry_of(&m, table, id)?;
    let (_, name) = e
        .streams
        .get(&FNAM)
        .and_then(|v| parse_fnam(v))
        .ok_or(ContainerError::BadEntry(id))?;
    let image = image_of(&e);
    if let Some(s) = secure_of(&e) {
        let path = secure_disk_path(&m, &e).ok_or(ContainerError::BadEntry(id))?;
        let enc = disk.read(&path)?;
        let bytes = decrypt_secure(&s.key, &enc, s.size).ok_or(ContainerError::Mismatch(path))?;
        return Ok(Container {
            storage: Storage::Secure {
                entry: id,
                fewer: s.fewer,
            },
            name,
            image,
            bytes,
        });
    }
    if let Some((folder, size, rname, hash)) = remote_of(&e) {
        let path = disk_path(&base_folder_in(&m), &folder, &rname);
        let bytes = disk.read(&path)?;
        if bytes.len() as u64 != size || md5(&bytes) != hash {
            return Err(ContainerError::Mismatch(path));
        }
        return Ok(Container {
            storage: Storage::External { entry: id, folder },
            name,
            image,
            bytes,
        });
    }
    let bytes = content_tag(&e.streams)
        .and_then(|t| e.streams.get(&t))
        .cloned()
        .ok_or(ContainerError::BadEntry(id))?;
    Ok(Container {
        storage: Storage::Embedded { entry: id },
        name,
        image,
        bytes,
    })
}

/// `GetAsText` of a container value (§2.6): the name when embedded;
/// `remote:<name>¶[size:w,h¶]<TAG>:<folder><name>` when external; the two
/// reference lines.
pub fn get_as_text(file: &[u8], table: u32, value: &Value) -> Result<String, ContainerError> {
    let id = match value {
        Value::Entry(id) => *id,
        r => return Ok(r.text()),
    };
    let e = entry_of(&tables::items(file)?, table, id)?;
    let (_, name) = e
        .streams
        .get(&FNAM)
        .and_then(|v| parse_fnam(v))
        .ok_or(ContainerError::BadEntry(id))?;
    // SEC-04 §2.5: `FILE:Secure/…_129`.
    let secure = secure_of(&e).map(|s| (String::new(), s.path(&e.uid)));
    let Some((folder, rname)) = secure.or_else(|| remote_of(&e).map(|(f, _, n, _)| (f, n))) else {
        return Ok(name);
    };
    let tag = content_tag(&e.streams).unwrap_or(FILE);
    let size = image_of(&e).map_or(String::new(), |(w, h)| format!("size:{w},{h}\r"));
    // v1.3: a stated resolution, `DPI:<x>`, before the tag line.
    let dpi = match e.streams.get(&DPI).map(Vec::as_slice) {
        Some(&[a, b, ..]) => format!("DPI:{}\r", u16::from_be_bytes([a, b])),
        _ => String::new(),
    };
    Ok(format!(
        "remote:{name}\r{size}{dpi}{}:{folder}{rname}",
        String::from_utf8_lossy(&tag)
    ))
}

// ---------------------------------------------------------------- field

/// A text constant of a calculation (CAL-42a §2.3): `13`, the character
/// count, the text XOR-5A, `00`. `None` over 255 characters (🔸).
pub fn text_constant(text: &str) -> Option<Vec<u8>> {
    let n = u8::try_from(crate::text::char_count(text)).ok()?;
    Some([&[0x13, n][..], &encode_text(text), &[0]].concat())
}

/// The default open-storage folder (§2.1): table name, then field name.
pub fn default_folder(table: &str, field: &str) -> String {
    format!("{table}/{field}/")
}

/// Creates container field `name` in table `table` (§2.1). With
/// `external` = (folder, occurrence), open external storage: definition
/// byte 10 = `30`, key `26` = `00000000`, node `27` with `04` = the
/// occurrence and `05` / `06` = the folder as a text constant.
pub fn create_container_field(
    file: &mut Vec<u8>,
    table: u32,
    name: &str,
    external: Option<(&str, u32)>,
    who: Author<'_>,
    layout: Layout,
) -> Result<(u32, Name), ContainerError> {
    let mut spec = NewField::standard(DataType::Container);
    if external.is_some() {
        spec.options.0[4] |= u16::from(EXTERNAL_BYTE) << 8;
    }
    let (id, n) = fields::create_field(file, table, name, &spec, who, layout)?;
    if let Some((folder, occ)) = external {
        let before = tables::items(file)?;
        let mut m = before.clone();
        let t = key_number(table).ok_or(ContainerError::NoId)?;
        let f = key_number(id).ok_or(ContainerError::NoId)?;
        let e = vec![t, vec![fields::FIELDS], vec![0x05], f];
        m.insert(ItemKey::value(join(&e, &[&[KEY_26]])), vec![0; 4]);
        let node = join(&e, &[&[PATH_NODE]]);
        marker(&mut m, &node);
        let occ = id_value(occ).ok_or(ContainerError::NoId)?;
        let c = text_constant(folder).ok_or(ContainerError::NoId)?;
        m.insert(ItemKey::value(join(&node, &[&[0x04]])), occ);
        m.insert(ItemKey::value(join(&node, &[&[0x05]])), c.clone());
        m.insert(ItemKey::value(join(&node, &[&[0x06]])), c);
        commit(file, &before, &m, layout)?;
    }
    Ok((id, n))
}

/// The open-storage folder of field `field` (from node `27`'s `06`), or
/// `None` when the field embeds (definition byte 10 is not `30`).
pub fn external_folder(
    file: &[u8],
    table: u32,
    field: u32,
) -> Result<Option<String>, ContainerError> {
    let m = tables::items(file)?;
    let t = key_number(table).ok_or(ContainerError::NoId)?;
    let f = key_number(field).ok_or(ContainerError::NoId)?;
    let e = vec![t, vec![fields::FIELDS], vec![0x05], f];
    let def = get(&m, join(&e, &[&[0x02]]));
    if def.and_then(|d| d.get(10)) != Some(&EXTERNAL_BYTE) {
        return Ok(None);
    }
    Ok(get(&m, join(&e, &[&[PATH_NODE], &[0x06]])).and_then(|v| {
        let body = v.get(2..)?.strip_suffix(&[0])?;
        (v.first() == Some(&0x13)).then_some(())?;
        decode_text(body).ok()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// IO-06: `image:` + the absolute path; the first line only.
    #[test]
    fn picture_reference() {
        let v = Value::parse("image:/C:/db/imp/a.png");
        assert_eq!(
            v,
            Some(Value::Picture {
                path: "/C:/db/imp/a.png".into()
            })
        );
        let v = v.unwrap_or(Value::Entry(0));
        assert_eq!(v.text(), "image:/C:/db/imp/a.png");
        assert_eq!(v.disk_path(), Some("C:/db/imp/a.png"));
        assert_eq!(v.file_name(), Some("a.png"));
        let unix = Value::Picture {
            path: "/home/u/a.png".into(),
        };
        assert_eq!(unix.disk_path(), Some("/home/u/a.png"));
        assert_eq!(
            Value::parse("image:/C:/a.png\rmore"),
            Value::parse("image:/C:/a.png")
        );
        assert_eq!(Value::parse("image:"), None);
    }

    fn hex(h: &[u8; 16]) -> String {
        h.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// RFC 1321 appendix A.5 test suite.
    #[test]
    fn md5_rfc1321() {
        for (input, want) in [
            ("", "d41d8cd98f00b204e9800998ecf8427e"),
            ("a", "0cc175b9c0f1b6a831c399e269772661"),
            ("abc", "900150983cd24fb0d6963f7d28e17f72"),
            ("message digest", "f96b697d7cb7938d525a2f31aaf161d0"),
            (
                "abcdefghijklmnopqrstuvwxyz",
                "c3fcd3d76192e4007dfb496cca67e13b",
            ),
            (
                "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789",
                "d174ab98d277d9f5a5611c2c9f419d9f",
            ),
            (
                "12345678901234567890123456789012345678901234567890123456789012345678901234567890",
                "57edf4a22be3c955ac49da2e2107b67a",
            ),
        ] {
            assert_eq!(hex(&md5(input.as_bytes())), want, "{input:?}");
        }
        assert_eq!(
            hex(&md5(b"Hello world")),
            "3e25960a79dbc69b674cd4ec67a72c62"
        );
    }

    #[test]
    fn value_forms() {
        assert_eq!(Value::Entry(1).text(), "01\u{E000}");
        // v1.3 H01: upper-case hexadecimal.
        assert_eq!(Value::parse("12\u{E000}"), Some(Value::Entry(18)));
        assert_eq!(Value::parse("1\u{E000}"), None);
        assert_eq!(Value::parse("abc"), None);
        assert_eq!(swap_case(PNGF), *b"pngF");
    }
}
