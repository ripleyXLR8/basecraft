//! SCH-06 v1.3: value lists, their catalog `21`, and `ValueListItems`,
//! `ValueListNames`, `ValueListIDs`.
//!
//! - [`VlDef`]: the definition `02` (§2.2): source type, option bits
//!   (v1.3: all three in byte 2, byte 1 `00`), the three reference
//!   pairs, the other file's list id and the optional re-sort block.
//! - Custom values (v1.2, V32): empty lines are kept at the start and
//!   between values; empty lines at the end are dropped when a list is
//!   written ([`create_value_list`]) and not returned ([`items_of`]). The 🔸 constant bytes are kept as read, so every
//!   definition parsed re-encodes byte for byte (a definition that would
//!   not is refused by [`VlDef::parse`]).
//! - [`read_value_lists`] / [`read_value_list_header`]: the entries
//!   (`10` name, `02` definition, `03` custom values separated by CR) and
//!   the header (`00` last id, `04` count, indexes `01` by name, `03` by
//!   id, `06` by source, `07`, `20`).
//! - [`create_value_list`] (§4 "Writing a list") and
//!   [`reserve_value_list_id`] (a *Créer…* dialog that was cancelled still
//!   takes an id, §2.1).
//! - [`value_list_items`] / [`value_list_names`] / [`value_list_ids`]
//!   (§2.3, §2.4) over a [`ValueListFile`]: records, fields, related
//!   records and the other open files, from the caller.
//!
//! Choices, each 🔸 or silent in the spec:
//! - header `07`: the key is the identifier as 4 bytes, like `03`;
//! - the name is checked as a table name (SCH-01 §2.3) among the lists;
//!   references are not checked against the occurrences and fields;
//! - sorted by the second field, a group whose first created record has
//!   an empty first field returns an empty line (§5, not observed);
//! - the re-sort orders by the returned (first field) text in the stored
//!   language, primary keys, ties kept in the field's order;
//! - a value of ignorable characters only (no collation key) groups with
//!   the other such values.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet};

use cal02::{Locale, Number};

use crate::fields::DataType;
use crate::index::Lang;
use crate::occurrences::{lp, take_lp};
use crate::relations::{Typed, typed};
use crate::stream::{FileError, Key};
use crate::tables::{
    Author, ENTRIES, HEADER, Items, Meta, ORDER_INDEX, TableError, add_entry, check_name,
    collation_key, commit, get, get_text, id_value, items, items_under, join, key_number, marker,
    parse_id_value, read_cat, read_meta, set_text,
};
use crate::tree::{ItemKey, ItemKind};
use crate::update::Layout;

/// The value list catalog `21`.
pub const VALUE_LISTS: u8 = 0x21;
/// Source type `00`: custom values.
pub const CUSTOM: u8 = 0x00;
/// Source type `01`: values from a field.
pub const FIELD: u8 = 0x01;
/// Source type `02`: a value list of another file.
pub const EXTERNAL: u8 = 0x02;
/// Option bit of byte 2 (v1.3): « Inclure uniquement les valeurs liées à
/// partir de ».
pub const RELATED: u8 = 0x01;
/// Option bit of byte 2 (v1.2): sort by the second field.
pub const BY_SECOND: u8 = 0x02;
/// Option bit of byte 2 (v1.2): « Afficher uniq. les valeurs de la 2e rub. ».
pub const SECOND_ONLY: u8 = 0x04;
/// The 22 bytes before the re-sort language (🔸 constant).
pub const RESORT_BLOCK: [u8; 22] = [
    0, 0, 0, 1, 2, 1, 0, 2, 1, 0, 0, 1, 2, 1, 0, 2, 1, 0, 0, 1, 0, 0,
];
/// The byte pair after each field pair (`00 01`).
pub const SEP: [u8; 2] = [0x00, 0x01];
/// The byte pair after the external list reference (🔸 `01 7A`).
pub const TAIL: [u8; 2] = [0x01, 0x7A];

const DEF: u8 = 0x02;
const VALUES: u8 = 0x03;
const BY_SOURCE: u8 = 0x06;
const PRESENT: u8 = 0x07;
const FLAG: u8 = 0x20;

/// An occurrence and a field; `0` is « none » (`02 01 00`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FieldRef {
    pub occurrence: u32,
    pub field: u32,
}

impl FieldRef {
    pub fn new(occurrence: u32, field: u32) -> Self {
        Self { occurrence, field }
    }
    pub fn is_none(&self) -> bool {
        self.field == 0
    }
}

/// « Trier de nouveau les valeurs en fonction de ».
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Resort {
    /// 🔸 [`RESORT_BLOCK`] in every list observed.
    pub block: [u8; 22],
    /// The REC-03c language code (Unicode 2, Français 0x18).
    pub language: u32,
}

impl Resort {
    pub fn new(language: Lang) -> Self {
        Self {
            block: RESORT_BLOCK,
            language: language.w3().map_or(0, u32::from),
        }
    }
    /// The language, `None` for an unknown code.
    pub fn lang(&self) -> Option<Lang> {
        Lang::from_w3(u16::try_from(self.language).ok()?)
    }
}

/// A reference pair and the 2 bytes after it.
fn take_pair(r: &[u8]) -> Option<(FieldRef, [u8; 2], &[u8])> {
    let (occurrence, r) = take_lp(r)?;
    let (field, r) = take_lp(r)?;
    let (sep, r) = r.split_first_chunk::<2>()?;
    Some((FieldRef { occurrence, field }, *sep, r))
}

/// The definition `02` (§2.2).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VlDef {
    /// [`CUSTOM`], [`FIELD`] or [`EXTERNAL`].
    pub kind: u8,
    /// Byte 1: `00` in every list FileMaker writes (v1.3); kept as read.
    pub options: u8,
    /// Byte 2 (v1.3): [`RELATED`] | [`BY_SECOND`] | [`SECOND_ONLY`]. These
    /// bits in byte 1 are ignored, as FileMaker ignores them (V31).
    pub second_options: u8,
    pub first: FieldRef,
    /// [`SEP`].
    pub sep1: [u8; 2],
    pub second: FieldRef,
    /// [`SEP`].
    pub sep2: [u8; 2],
    /// The occurrence of « valeurs liées à partir de ».
    pub related_from: u32,
    /// The external data source (SCH-04 §2.5).
    pub data_source: u32,
    /// The list's id in the other file.
    pub external_list: u32,
    /// 🔸 [`TAIL`].
    pub tail: [u8; 2],
    pub resort: Option<Resort>,
}

impl VlDef {
    /// A definition of `kind` with every reference empty and the observed
    /// constants.
    pub fn new(kind: u8) -> Self {
        Self {
            kind,
            options: 0,
            second_options: 0,
            first: FieldRef::default(),
            sep1: SEP,
            second: FieldRef::default(),
            sep2: SEP,
            related_from: 0,
            data_source: 0,
            external_list: 0,
            tail: TAIL,
            resort: None,
        }
    }

    /// Values from `first`.
    pub fn field(first: FieldRef) -> Self {
        Self {
            first,
            ..Self::new(FIELD)
        }
    }

    /// List `list` of the file of data source `source`.
    pub fn external(source: u32, list: u32) -> Self {
        Self {
            data_source: source,
            external_list: list,
            ..Self::new(EXTERNAL)
        }
    }

    /// Reads `02`; `None` when it is not in the §2.2 form or would not
    /// re-encode to the same bytes.
    pub fn parse(v: &[u8]) -> Option<Self> {
        let (&[kind, options, second_options], r) = v.split_first_chunk::<3>()?;
        let (first, sep1, r) = take_pair(r)?;
        let (second, sep2, r) = take_pair(r)?;
        let (related_from, r) = take_lp(r)?;
        let (data_source, r) = take_lp(r)?;
        let (external_list, r) = take_lp(r)?;
        let (tail, r) = r.split_first_chunk::<2>()?;
        let resort = match r.len() {
            0 => None,
            26 => {
                let (block, lang) = r.split_first_chunk::<22>()?;
                Some(Resort {
                    block: *block,
                    language: u32::from_be_bytes(lang.try_into().ok()?),
                })
            }
            _ => return None,
        };
        let d = Self {
            kind,
            options,
            second_options,
            first,
            sep1,
            second,
            sep2,
            related_from,
            data_source,
            external_list,
            tail: *tail,
            resort,
        };
        (d.encode()?.as_slice() == v).then_some(d)
    }

    /// The stored bytes; `None` when an id has no key form.
    pub fn encode(&self) -> Option<Vec<u8>> {
        let mut out = vec![self.kind, self.options, self.second_options];
        for (r, sep) in [(self.first, self.sep1), (self.second, self.sep2)] {
            out.extend(lp(r.occurrence)?);
            out.extend(lp(r.field)?);
            out.extend_from_slice(&sep);
        }
        for n in [self.related_from, self.data_source, self.external_list] {
            out.extend(lp(n)?);
        }
        out.extend_from_slice(&self.tail);
        if let Some(r) = &self.resort {
            out.extend_from_slice(&r.block);
            out.extend_from_slice(&r.language.to_be_bytes());
        }
        Some(out)
    }

    /// Grouped and ordered by the second field (bit `02`, or `04`).
    pub fn by_second(&self) -> bool {
        self.second_options & (BY_SECOND | SECOND_ONLY) != 0 && !self.second.is_none()
    }
}

/// One entry `21/05/<id>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueList {
    pub id: u32,
    /// `10`.
    pub name: String,
    /// `02`; `None` when absent or not in the §2.2 form.
    pub def: Option<VlDef>,
    /// `03`: the custom values, one per line, as typed.
    pub values: Vec<String>,
    pub uid: Option<Vec<u8>>,
    pub meta: Meta,
}

/// The header `21/01` (§2.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct VlHeader {
    /// `00`.
    pub last_id: Option<u32>,
    /// `04`.
    pub count: u32,
    /// `01`: name collation key → id.
    pub by_name: BTreeMap<Key, u32>,
    /// `03`: id (4-byte key) → id.
    pub by_id: BTreeMap<u32, u32>,
    /// `06`: source type (2 bytes) + name key without its last `00` → id.
    pub by_source: BTreeMap<Key, u32>,
    /// `07`: the keys, as stored.
    pub present: BTreeSet<Key>,
    /// `20` (🔸 `01`).
    pub flag: Option<Vec<u8>>,
    pub uid: Option<Vec<u8>>,
    pub meta: Meta,
}

fn base() -> Vec<Key> {
    vec![vec![VALUE_LISTS]]
}

/// The `06` key of a list named `name` of source type `kind`.
pub fn source_key(kind: u8, name: &str) -> Key {
    let mut k = vec![0, kind];
    let ck = collation_key(name).0;
    k.extend_from_slice(&ck[..ck.len() - 1]);
    k
}

fn header_of(m: &Items) -> VlHeader {
    let c = read_cat(m, &base());
    let h = join(&base(), &[&[HEADER]]);
    let index = |k: u8| -> Vec<(Key, &Vec<u8>)> {
        m.iter()
            .filter(|(i, _)| i.kind == ItemKind::Value && i.full.len() == h.len() + 2)
            .filter(|(i, _)| i.full.starts_with(&h) && i.full[h.len()] == [k])
            .map(|(i, v)| (i.full[h.len() + 1].clone(), v))
            .collect()
    };
    VlHeader {
        last_id: c.last_id,
        count: c.count,
        by_name: c.names,
        by_id: c.order,
        by_source: index(BY_SOURCE)
            .into_iter()
            .filter_map(|(k, v)| Some((k, parse_id_value(v)?)))
            .collect(),
        present: index(PRESENT).into_iter().map(|(k, _)| k).collect(),
        flag: get(m, join(&base(), &[&[HEADER], &[FLAG]])).cloned(),
        uid: c.uid,
        meta: c.meta,
    }
}

fn lists_of(m: &Items) -> BTreeMap<u32, ValueList> {
    read_cat(m, &base())
        .entries
        .into_values()
        .map(|e| {
            let at = join(
                &base(),
                &[&[ENTRIES], &key_number(e.id).unwrap_or_default()],
            );
            let values = get_text(m, &join(&at, &[&[VALUES]]))
                .map(|t| t.split('\r').map(String::from).collect())
                .unwrap_or_default();
            let list = ValueList {
                id: e.id,
                name: e.name,
                def: e.link.as_deref().and_then(VlDef::parse),
                values,
                uid: e.uid,
                meta: read_meta(m, &at),
            };
            (e.id, list)
        })
        .collect()
}

/// The header of the catalog `21`.
pub fn read_value_list_header(file: &[u8]) -> Result<VlHeader, FileError> {
    Ok(header_of(&items(file)?))
}

/// Every value list of the file, by id.
pub fn read_value_lists(file: &[u8]) -> Result<BTreeMap<u32, ValueList>, FileError> {
    Ok(lists_of(&items_under(file, &base())?))
}

fn next_id(m: &Items) -> Result<u32, TableError> {
    let c = read_cat(m, &base());
    c.last_id
        .into_iter()
        .chain(c.entries.keys().copied())
        .max()
        .map_or(Some(1), |n| n.checked_add(1))
        .ok_or(TableError::NoId)
}

/// A *Créer…* dialog that is cancelled (§2.1): header `00` takes the next
/// id, which no list will get. Returns that id.
pub fn reserve_value_list_id(file: &mut Vec<u8>, layout: Layout) -> Result<u32, TableError> {
    let before = items(file)?;
    let mut m = before.clone();
    let id = next_id(&m)?;
    let h = join(&base(), &[&[HEADER]]);
    marker(&mut m, &h);
    m.insert(
        ItemKey::value(join(&h, &[&[0x00]])),
        id_value(id).ok_or(TableError::NoId)?,
    );
    commit(file, &before, &m, layout)?;
    Ok(id)
}

/// Adds value list `name` (§4 "Writing a list"): id = `00` + 1, `00` and
/// `04` updated, the index entries `01`, `03` (by id), `06`, `07` and
/// `20` = `01`; the entry with `10`, `02`, `03` (custom lists, the
/// `values` joined by CR), a new `D8` and the metadata. Returns the id.
pub fn create_value_list(
    file: &mut Vec<u8>,
    name: &str,
    def: &VlDef,
    values: &[&str],
    who: Author<'_>,
    layout: Layout,
) -> Result<u32, TableError> {
    let before = items(file)?;
    let mut m = before.clone();
    let lists = lists_of(&m);
    let name = check_name(name, lists.values().map(|l| l.name.as_str()))?;
    let def_bytes = def.encode().ok_or(TableError::NoId)?;
    let first = next_id(&m)?;
    let (id, e) = add_entry(&mut m, &base(), first, &name.name, None, who)?;
    let idv = id_value(id).ok_or(TableError::NoId)?;
    let h = join(&base(), &[&[HEADER]]);
    // add_entry files the id at the lowest free position; `03` is keyed by
    // the id itself here.
    let order = join(&h, &[&[ORDER_INDEX]]);
    m.retain(|k, v| {
        !(k.kind == ItemKind::Value
            && k.full.len() == order.len() + 1
            && k.full.starts_with(&order)
            && *v == idv)
    });
    let id4 = id.to_be_bytes();
    m.insert(ItemKey::value(join(&order, &[&id4])), idv.clone());
    for k in [BY_SOURCE, PRESENT] {
        marker(&mut m, &join(&h, &[&[k]]));
    }
    m.insert(
        ItemKey::value(join(&h, &[&[BY_SOURCE], &source_key(def.kind, &name.name)])),
        idv,
    );
    let key = key_number(id).ok_or(TableError::NoId)?;
    m.insert(ItemKey::value(join(&h, &[&[PRESENT], &key])), Vec::new());
    m.entry(ItemKey::value(join(&h, &[&[FLAG]])))
        .or_insert_with(|| vec![1]);
    m.insert(ItemKey::value(join(&e, &[&[DEF]])), def_bytes);
    let values = custom_lines(values);
    if def.kind == CUSTOM && !values.is_empty() {
        set_text(&mut m, &join(&e, &[&[VALUES]]), &values.join("\r"))?;
    }
    commit(file, &before, &m, layout)?;
    Ok(id)
}

/// The lines of a custom list as saved (v1.2, V32): empty lines at the
/// start and between values kept, empty lines at the end dropped.
pub fn custom_lines<S: AsRef<str>>(values: &[S]) -> &[S] {
    let n = values
        .iter()
        .rposition(|v| !v.as_ref().is_empty())
        .map_or(0, |i| i + 1);
    &values[..n]
}

// ------------------------------------------------------------ semantics

/// A record id, as in `fmfind`.
pub type RecordId = u64;

/// What `ValueListItems` reads from a file: its lists, its records and
/// fields through occurrences, the window's related records, and the
/// other open files.
pub trait ValueListFile {
    /// The value lists, by id ([`read_value_lists`]).
    fn value_lists(&self) -> BTreeMap<u32, ValueList>;
    /// The type and index language of field `field` of the table of
    /// occurrence `occurrence`.
    fn field(&self, occurrence: u32, field: u32) -> Option<(DataType, Lang)>;
    /// Every record of the occurrence's table, in creation order.
    fn records(&self, occurrence: u32) -> Vec<RecordId>;
    /// The stored text of a field ("" when empty).
    fn value(&self, occurrence: u32, record: RecordId, field: u32) -> String;
    /// The records of `occurrence` related to the **window's current
    /// record** of `from` (SCH-04 §2.4); empty without a current record.
    fn related(&self, from: u32, occurrence: u32) -> Vec<RecordId>;
    /// An open file by name, this one included.
    fn file(&self, _name: &str) -> Option<&dyn ValueListFile> {
        None
    }
    /// The file of external data source `source` (SCH-04 §2.5).
    fn source(&self, _source: u32) -> Option<&dyn ValueListFile> {
        None
    }
    /// The file locale (numbers, dates).
    fn locale(&self) -> Locale {
        Locale::FR_FR
    }
}

fn open<'a>(f: &'a dyn ValueListFile, file: &str) -> Option<&'a dyn ValueListFile> {
    if file.is_empty() {
        Some(f)
    } else {
        f.file(file)
    }
}

/// `ValueListNames ( file )`: the names in id order.
pub fn value_list_names(f: &dyn ValueListFile, file: &str) -> Vec<String> {
    open(f, file).map_or_else(Vec::new, |f| {
        f.value_lists().into_values().map(|l| l.name).collect()
    })
}

/// `ValueListIDs ( file )`: the ids in order.
pub fn value_list_ids(f: &dyn ValueListFile, file: &str) -> Vec<u32> {
    open(f, file).map_or_else(Vec::new, |f| f.value_lists().into_keys().collect())
}

/// `ValueListItems ( file ; name )`: the name without case, `""` the
/// current file, unknown names empty.
pub fn value_list_items(f: &dyn ValueListFile, file: &str, name: &str) -> Vec<String> {
    let Some(f) = open(f, file) else {
        return Vec::new();
    };
    let key = collation_key(name).0;
    f.value_lists()
        .into_values()
        .find(|l| collation_key(&l.name).0 == key)
        .map_or_else(Vec::new, |l| items_of(f, &l, 0))
}

/// The items of list `l` of file `f`.
pub fn items_of(f: &dyn ValueListFile, l: &ValueList, depth: u8) -> Vec<String> {
    let Some(d) = &l.def else {
        return Vec::new();
    };
    match d.kind {
        // V32: every stored line, empty ones included (none at the end).
        CUSTOM => custom_lines(&l.values).to_vec(),
        // A depth cap against lists of files that refer back.
        EXTERNAL if depth < 8 => f
            .source(d.data_source)
            .and_then(|x| {
                Some(items_of(
                    x,
                    x.value_lists().get(&d.external_list)?,
                    depth + 1,
                ))
            })
            .unwrap_or_default(),
        FIELD => field_items(f, d),
        _ => Vec::new(),
    }
}

/// A value as a group key: typed, a text key, or not a value of its type
/// (after every value, by text key).
enum Val {
    Num(Number),
    Int(i128),
    Text(Vec<u8>),
    Invalid(Vec<u8>),
}

impl Val {
    fn cmp(&self, o: &Val) -> Ordering {
        match (self, o) {
            (Val::Num(a), Val::Num(b)) => a.compare(b),
            (Val::Int(a), Val::Int(b)) => a.cmp(b),
            (Val::Text(a), Val::Text(b)) | (Val::Invalid(a), Val::Invalid(b)) => a.cmp(b),
            (Val::Invalid(_), _) => Ordering::Greater,
            (_, Val::Invalid(_)) => Ordering::Less,
            _ => Ordering::Equal,
        }
    }
}

/// The primary collation key of `s` in `lang`, the leading byte dropped;
/// leading spaces, `@` and `#` count (§2.3). Characters the language does
/// not cover fall back to *Unicode*.
fn text_key(lang: Lang, s: &str) -> Vec<u8> {
    fmcollate::index_key(lang, s)
        .or_else(|_| fmcollate::index_key(Lang::Unicode, s))
        .ok()
        .flatten()
        .map(|k| k[1..].to_vec())
        .unwrap_or_default()
}

fn val(raw: &str, ty: DataType, lang: Lang, locale: &Locale) -> Val {
    match ty {
        DataType::Text | DataType::Container => Val::Text(text_key(lang, raw)),
        _ => match typed(raw, ty, locale) {
            Some(Typed::Num(n)) => Val::Num(n),
            Some(Typed::Int(i)) => Val::Int(i),
            _ => Val::Invalid(text_key(lang, raw)),
        },
    }
}

/// §4 "Evaluating a field list".
fn field_items(f: &dyn ValueListFile, d: &VlDef) -> Vec<String> {
    let locale = f.locale();
    let sort = if d.by_second() { d.second } else { d.first };
    let (Some((fty, flang)), Some((sty, slang))) = (
        f.field(d.first.occurrence, d.first.field),
        f.field(sort.occurrence, sort.field),
    ) else {
        return Vec::new();
    };
    let all = f.records(d.first.occurrence);
    let recs: Vec<RecordId> = if d.second_options & RELATED != 0 {
        let rel: BTreeSet<RecordId> = f
            .related(d.related_from, d.first.occurrence)
            .into_iter()
            .collect();
        all.into_iter().filter(|r| rel.contains(r)).collect()
    } else {
        all
    };
    // (sort key, first-field text) per record with a sort value, in
    // creation order; a stable sort keeps the first created first.
    let mut rows: Vec<(Val, String)> = recs
        .iter()
        .filter_map(|&r| {
            let s = f.value(sort.occurrence, r, sort.field);
            if s.is_empty() {
                return None;
            }
            let shown = if d.by_second() {
                f.value(d.first.occurrence, r, d.first.field)
            } else {
                s.clone()
            };
            Some((val(&s, sty, slang, &locale), shown))
        })
        .collect();
    rows.sort_by(|a, b| a.0.cmp(&b.0));
    rows.dedup_by(|b, a| a.0.cmp(&b.0).is_eq());
    let mut out: Vec<String> = rows
        .into_iter()
        .map(|(_, s)| match val(&s, fty, flang, &locale) {
            Val::Invalid(_) if !s.is_empty() => "?".to_string(),
            _ => s,
        })
        .collect();
    if let Some(lang) = d.resort.as_ref().and_then(Resort::lang) {
        out.sort_by_cached_key(|s| text_key(lang, s));
    }
    out
}
