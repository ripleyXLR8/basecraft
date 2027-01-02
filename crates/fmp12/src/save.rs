//! Writing record data: value encoding, record-id sets, and rebuilding a
//! file with new table contents. See `docs/FORMAT.md` §13.

use std::collections::{BTreeMap, BTreeSet};

use crate::schema::{self, Records};
use crate::write::{self, Entry, Item};
use crate::{Error, File, XOR, int_path};

/// Values longer than this many bytes move to a sub-path, in chunks of
/// this size.
const INLINE_MAX: usize = 1000;

/// Path element spelling of an integer: the key number of STO-04 §2.5,
/// 1 byte below 128, `80 00` plus (n − 128) below 16 512, then
/// `C0 00 00` plus (n − 16 512); the inverse of [`crate::path_int`] below
/// 16 512, of [`key_int`] everywhere. ponytail: `FF FF FF` past the
/// 3-byte range (4 210 815), never reached by a real table.
pub fn path_elem(n: u32) -> Vec<u8> {
    fmstore::tables::key_number(n).unwrap_or_else(|| vec![0xFF; 4])
}

/// A record id (or any key number) read from a path element: the key
/// number of STO-04 §2.5 (REC-01 v1.3: `C00000` = 16 512), which
/// [`path_elem`] writes. Legacy, outside REC-01: else [`crate::path_int`],
/// the 2-byte `C0 xx` spelling older BaseCraft wrote for ids from 16 512,
/// and the 3-byte `E0 xx xx` one up to 0.1.6 from 2 113 664, read as long
/// as files it wrote may hold them.
pub fn key_int(b: &[u8]) -> Option<u32> {
    let long = |b: &[u8]| match *b {
        [a @ 0xE0..=0xFF, b, c] => Some(16_512 + (u32::from_be_bytes([0, a, b, c]) & 0x3F_FFFF)),
        _ => None,
    };
    (fmstore::tables::parse_key_number(b))
        .or_else(|| long(b))
        .or_else(|| crate::path_int(b))
}

/// An id in a catalog (display order, name index, last id): its length,
/// then the path integer: `01 7F` = 127, `02 80 03` = 131 (FileMaker's
/// base table catalog `[3].[16].[1]`). Below 128 it is [`len_int`].
pub fn id_ref(id: u32) -> Vec<u8> {
    let e = path_elem(id);
    let mut v = vec![e.len() as u8];
    v.extend(e);
    v
}

/// Inverse of [`id_ref`] (also reads `01 83`, a len-int BaseCraft wrote
/// for ids from 128 on before).
pub fn read_id_ref(b: &[u8]) -> Option<u32> {
    let (n, rest) = b.split_first()?;
    crate::path_int(rest.get(..*n as usize)?)
}

/// FileMaker's length-prefixed integer: `01 28` = 40, `02 01 2C` = 300.
pub fn len_int(n: u64) -> Vec<u8> {
    let b = n.to_be_bytes();
    let skip = b.iter().take_while(|x| **x == 0).count().min(7);
    let mut out = vec![(8 - skip) as u8];
    out.extend_from_slice(&b[skip..]);
    out
}

/// Inverse of [`len_int`].
pub fn read_len_int(b: &[u8]) -> Option<u64> {
    let (n, rest) = b.split_first()?;
    let v = rest.get(..*n as usize)?;
    Some(v.iter().fold(0, |a, x| (a << 8) | *x as u64))
}

/// Text as FileMaker stores it: SCSU, XOR-ed with 0x5A
/// (`fmstore::text::encode_text`, STO-04 §2.3). Except a text of one
/// character that fmstore writes in Unicode mode (`0F hi lo`): FileMaker
/// quotes it (`0E hi lo`, SQU), as the templates' `姓`, `名`, `市`, `성`
/// show (the spec has no such case).
pub fn encode_text(s: &str) -> Vec<u8> {
    let mut units = s.encode_utf16();
    if let (Some(u), None) = (units.next(), units.next())
        && fmstore::text::scsu_encode(s).first() == Some(&0x0F)
    {
        let [hi, lo] = u.to_be_bytes();
        return vec![0x0E ^ XOR, hi ^ XOR, lo ^ XOR];
    }
    fmstore::text::encode_text(s)
}

/// A Kv item whose key is spelled `key` (1, 2 or 3 bytes: ops 01–07,
/// 09–0F, 10–17; longer, as repetition 128 of field 128: 19–1F).
pub fn kv_raw(key: &[u8], data: &[u8]) -> Vec<u8> {
    if key.len() > 3 {
        let (key, data) = (key.to_vec(), data.to_vec());
        return write::encode(&Item::KvLong { key, data });
    }
    let n = data.len();
    let (fixed, short, long) = match key.len() {
        1 => (0x01, 0x06, 0x07),
        2 => (0x09, 0x0E, 0x0F),
        _ => (0x11, 0x16, 0x17),
    };
    let three = key.len() == 3;
    let op = match n {
        0 if three => Some(0x10),
        1 => Some(fixed),
        2 | 4 | 6 | 8 => Some(fixed + (n / 2) as u8),
        _ => None,
    };
    let mut out = Vec::with_capacity(n + 6);
    match op {
        Some(op) => {
            out.push(op);
            out.extend_from_slice(key);
        }
        // `0E FF` reads as a 6-byte data chunk: such keys take the long form.
        None if n <= 255 && key.first() != Some(&0xFF) => {
            out.push(short);
            out.extend_from_slice(key);
            out.push(n as u8);
        }
        None => {
            out.push(long);
            out.extend_from_slice(key);
            out.extend_from_slice(&(n as u16).to_be_bytes());
        }
    }
    out.extend_from_slice(data);
    out
}

/// Key bytes of an item read from a file, if it is a Kv with an integer
/// key (`00 k` included).
pub(crate) fn item_raw_key(item: &[u8]) -> Option<&[u8]> {
    match item.first()? {
        0x0E if item.get(1) == Some(&0xFF) => None,
        0x00..=0x07 => item.get(1..2),
        0x09..=0x0F => item.get(1..3),
        0x10..=0x17 => item.get(1..4),
        _ => None,
    }
}

/// Entries storing `value` at value key `key` ([`schema::rep_key`]: a field
/// id, or one of its repetitions) of the record at path `rec`, in the
/// three forms of STO-04 §2.4 (`fmstore::text::store_text`): direct when
/// the stored text has one byte per UTF-16 unit and at most 1000 bytes,
/// else a node `[rec].[key]` (marker, header under key 0, 1000-byte
/// slices, `fmstore::stream::slice_value`).
pub fn value_entries(rec: &[Vec<u8>], key: u32, value: &str) -> Vec<Entry> {
    use fmstore::stream::{Event, SliceHeader, slice_value};
    use fmstore::text::DIRECT_MAX;
    let (field, rep) = schema::split_rep_key(key);
    let kb = schema::value_key_bytes(field, rep);
    let b = encode_text(value);
    let chars = value.encode_utf16().count();
    if b.len() == chars && b.len() <= DIRECT_MAX {
        return vec![Entry {
            path: rec.to_vec(),
            item: kv_raw(&kb, &b),
        }];
    }
    let chars = chars as u32;
    let form = match b.len() <= fmstore::stream::SLICE_LEN {
        true => SliceHeader::ShortText { chars },
        false => SliceHeader::Text { chars },
    };
    let mut path = rec.to_vec();
    path.push(kb);
    let mut out = vec![Entry {
        path: path.clone(),
        item: vec![0x80],
    }];
    // A text too long for 2-byte slice keys (32 GB) is not stored.
    for ev in slice_value(&b, form).unwrap_or_default() {
        if let Event::Value { key, value, .. } = ev {
            out.push(Entry {
                path: path.clone(),
                item: kv_raw(&key, &value),
            });
        }
    }
    out
}

/// [`value_entries`], or APP-11's styled node when `styled` holds style
/// runs made for `value` ([`fmstore::styled::Styled::items`]).
pub fn styled_entries(
    rec: &[Vec<u8>],
    key: u32,
    value: &str,
    styled: Option<&fmstore::styled::Styled>,
) -> Vec<Entry> {
    let Some(s) = styled.filter(|s| s.text == value && !s.is_plain()) else {
        return value_entries(rec, key, value);
    };
    let (field, rep) = schema::split_rep_key(key);
    let at = [rec.to_vec(), vec![schema::value_key_bytes(field, rep)]].concat();
    // A text too long for 2-byte slice keys (32 GB) is not stored.
    let items = s.items(&at).unwrap_or_default();
    items
        .into_iter()
        .filter_map(|(k, v)| match k.kind {
            fmstore::tree::ItemKind::Marker => Some(Entry {
                path: k.full,
                item: vec![0x80],
            }),
            fmstore::tree::ItemKind::Value => {
                let (last, path) = k.full.split_last()?;
                Some(Entry {
                    path: path.to_vec(),
                    item: kv_raw(last, &v),
                })
            }
        })
        .collect()
}

/// The entries of a table's record-id set `[T].[13]` at `p13` (REC-01
/// v1.2 §2.3): single-identifier entries and pieces of at most 124 words.
pub fn id_set_entries(
    p13: &[Vec<u8>],
    set: &fmstore::postings::RecordSet,
) -> Result<Vec<Entry>, Error> {
    fmstore::postings::set_items(set)
        .into_iter()
        .map(|(key, value)| {
            let ev = fmstore::stream::Event::Value {
                key,
                value,
                flags: 0,
            };
            let item = fmstore::stream::encode(&[ev]).map_err(|_| Error::TooLarge {
                path: p13.to_vec(),
                len: 0,
            })?;
            Ok(Entry {
                path: p13.to_vec(),
                item,
            })
        })
        .collect()
}

/// The entries of the record-id set at `p13` (`[T].[13]`) in `file`;
/// `None` when an entry is not REC-01's (the writer then lays the set out
/// afresh).
pub fn read_record_set(
    file: &[u8],
    p13: &[Vec<u8>],
) -> Result<Option<fmstore::postings::RecordSet>, Error> {
    let items = fmstore::tree::scan_under(file, p13)?;
    Ok(record_set(&items, p13.len()))
}

/// The same, of the items under a node `depth` deep.
pub(crate) fn record_set(
    items: &[fmstore::tree::Item],
    depth: usize,
) -> Option<fmstore::postings::RecordSet> {
    let values = items
        .iter()
        .filter(|(k, _)| k.kind == fmstore::tree::ItemKind::Value && k.full.len() == depth + 1);
    fmstore::postings::parse_set(values.map(|(k, v)| (&k.full[depth], v)))
}

/// The record ids of the set at `p13` (`[T].[13]`), the union of its
/// entries whatever their keys.
pub fn read_ids(file: &[u8], p13: &[Vec<u8>]) -> Result<BTreeSet<u32>, Error> {
    Ok(read_record_set(file, p13)?
        .map(|s| fmstore::postings::set_ids(&s))
        .unwrap_or_default())
}

/// The last record id assigned, as `[T]` key 0 holds it (REC-01 v1.2
/// §2.2.1): a length byte, then the key number (`01 7F`, `02 8000`,
/// `03 C00000`).
pub fn counter_value(n: u32) -> Vec<u8> {
    fmstore::tables::id_value(n).unwrap_or_else(|| len_int(u64::from(n)))
}

/// Inverse of [`counter_value`]; also reads the length-prefixed integer
/// BaseCraft wrote before (`01 80` for 128, `02 01 2C` for 300) where it
/// is no key number.
pub fn read_counter(v: &[u8]) -> Option<u32> {
    fmstore::tables::parse_id_value(v).or_else(|| u32::try_from(read_len_int(v)?).ok())
}

/// A record's `FC` (key 252), REC-01 v1.3 §2.4: a length byte, then the
/// modification count's key number (`02 80AC` = 300).
fn mod_count_value(n: u32) -> Vec<u8> {
    fmstore::tables::id_value(n).unwrap_or_else(|| vec![3, 0xFF, 0xFF, 0xFF])
}

/// Inverse of [`mod_count_value`]; also the legacy form older BaseCraft
/// wrote ([`schema::legacy_mod_count`]).
fn read_mod_count(v: &[u8]) -> u32 {
    fmstore::tables::parse_id_value(v)
        .or_else(|| schema::legacy_mod_count(v))
        .unwrap_or(0)
}

/// Highest record id a table has ever used (`[T]` key 0; FileMaker never
/// reuses ids of deleted records), 0 if none.
pub fn last_record_id(file: &File, table: u32) -> Result<u32, Error> {
    // Looked up (STO-03b §2.6) rather than read with the records.
    if let Ok(Some(v)) = fmstore::tree::lookup(file.bytes(), &[path_elem(table)], &[0]) {
        return Ok(read_counter(&v).unwrap_or(0));
    }
    let mut out = 0;
    file.walk_table(table, |path, c| {
        if let (Some([t]), crate::Chunk::Kv { key: 0, data }) = (int_path(path).as_deref(), c)
            && *t == table
        {
            out = read_counter(data).unwrap_or(0);
        }
    })?;
    Ok(out)
}

fn kv(path: Vec<Vec<u8>>, key: u32, data: Vec<u8>) -> Entry {
    Entry {
        path,
        item: write::encode(&Item::Kv { key, data }),
    }
}

/// Key of an item read back as an integer (1-byte or path-int spelling).
fn item_int_key(item: &[u8]) -> Option<u32> {
    match item.first()? {
        0x00..=0x07 => item.get(1).map(|k| *k as u32),
        0x08..=0x0F => crate::path_int(item.get(1..3)?),
        _ => None,
    }
}

/// Rebuilds `file` with the given records for some of its tables (table id
/// → all its records). Records whose values are unchanged keep their exact
/// bytes; changed and new ones are re-encoded, deleted ones removed. Also
/// updated: the record-id set `[T].[13]`, the last record id `[T]` key 0,
/// and the table's change counter (`[3].[16].[5].[T]` key 251). Every
/// index of an edited table is rebuilt by
/// [`fmstore::index::rebuild_indexes`] (REC-05), or dropped with its flags
/// cleared when a value has no key (REC-03b): FileMaker trusts a stored
/// index, so it is never left stale. Each edited record's modification
/// count (record key 252) goes up by one, as for one commit.
pub fn save_records(file: &File, data: &BTreeMap<u32, Records>) -> Result<Vec<u8>, Error> {
    save_records_counted(file, data, &BTreeMap::new())
}

/// [`save_records`] with the modification counts the caller kept (table
/// id → record id → `Get ( RecordModificationCount )`, commits since the
/// record was created). An edited record gets at least its previous count
/// plus one (a save is at least one commit); a new record gets its count,
/// none when 0 (FileMaker writes key 252 from the first commit after the
/// one that created the record).
pub fn save_records_counted(
    file: &File,
    data: &BTreeMap<u32, Records>,
    counts: &BTreeMap<u32, BTreeMap<u32, u32>>,
) -> Result<Vec<u8>, Error> {
    save_records_in(file, data, counts, true)
}

/// [`save_records_counted`], in place when `in_place` allows it.
fn save_records_in(
    file: &File,
    data: &BTreeMap<u32, Records>,
    counts: &BTreeMap<u32, BTreeMap<u32, u32>>,
    in_place: bool,
) -> Result<Vec<u8>, Error> {
    let tables = schema::tables(file)?;
    let mut edits = Vec::new();
    for (&t, new) in data {
        let Some(table) = tables.iter().find(|x| x.id == t) else {
            continue;
        };
        let old = schema::records(file, table)?;
        // Empty values are not stored.
        let new: Records = new
            .iter()
            .map(|(r, v)| {
                let v = v.iter().filter(|(_, s)| !s.is_empty());
                (*r, v.map(|(f, s)| (*f, s.clone())).collect())
            })
            .collect();
        let records: BTreeMap<u32, Option<Values>> = old
            .keys()
            .chain(new.keys())
            .copied()
            .filter(|r| old.get(r) != new.get(r))
            .map(|r| (r, new.get(&r).cloned()))
            .collect();
        if records.is_empty() {
            continue;
        }
        edits.push(TableEdit {
            table,
            before: old.keys().copied().collect(),
            after: new.keys().copied().collect(),
            records,
            styles: BTreeMap::new(),
        });
    }
    save_edits(file, &edits, counts, in_place)
}

/// A record's stored values: value key ([`schema::rep_key`]) → text.
pub type Values = BTreeMap<u32, String>;

/// One table's change for [`save_record_changes`]: every record id it has
/// afterwards, and the changed records (new values, `None` if deleted).
pub type TableChange = (BTreeSet<u32>, BTreeMap<u32, Option<Values>>);

/// APP-11: the styled values of changed records, table id → record id →
/// [`schema::Styles`].
pub type StyledChanges = BTreeMap<u32, BTreeMap<u32, schema::Styles>>;

/// The records of one table to write: the changed ones (new values,
/// `None` when deleted) and the table's record ids before and after.
struct TableEdit<'a> {
    table: &'a schema::Table,
    before: BTreeSet<u32>,
    after: BTreeSet<u32>,
    records: BTreeMap<u32, Option<Values>>,
    /// The styled values of changed records (APP-11).
    styles: BTreeMap<u32, schema::Styles>,
}

/// [`save_records_counted`] for a caller that knows which records
/// changed: per table id, the changed records' new values (`None` for a
/// deleted record; empty values are not stored) and every record id the
/// table has afterwards. Records it lists unchanged are written again.
pub fn save_record_changes(
    file: &File,
    changes: &BTreeMap<u32, TableChange>,
    counts: &BTreeMap<u32, BTreeMap<u32, u32>>,
) -> Result<Vec<u8>, Error> {
    save_record_changes_styled(file, changes, &StyledChanges::new(), counts)
}

/// [`save_record_changes`], the changed records' values written styled
/// where `styles` has runs made for them (APP-11 §2.3).
pub fn save_record_changes_styled(
    file: &File,
    changes: &BTreeMap<u32, TableChange>,
    styles: &StyledChanges,
    counts: &BTreeMap<u32, BTreeMap<u32, u32>>,
) -> Result<Vec<u8>, Error> {
    let tables = schema::tables(file)?;
    let mut edits = Vec::new();
    for (t, (after, records)) in changes {
        let Some(table) = tables.iter().find(|x| x.id == *t) else {
            continue;
        };
        if records.is_empty() {
            continue;
        }
        let tp = path_elem(*t);
        let mut before: BTreeSet<u32> = after
            .difference(&records.keys().copied().collect())
            .copied()
            .collect();
        let recs: Vec<_> = records
            .keys()
            .map(|r| vec![tp.clone(), vec![5], path_elem(*r)])
            .collect();
        let found = fmstore::tree::scan_under_each(file.bytes(), &recs)
            .map_err(|e| Error::Index(e.into()))?;
        for (r, items) in records.keys().zip(found) {
            if !items.is_empty() {
                before.insert(*r);
            }
        }
        let records = records
            .iter()
            .map(|(r, v)| {
                let v = v.as_ref().map(|v| {
                    v.iter()
                        .filter(|(_, s)| !s.is_empty())
                        .map(|(f, s)| (*f, s.clone()))
                        .collect()
                });
                (*r, v)
            })
            .collect();
        edits.push(TableEdit {
            table,
            before,
            after: after.clone(),
            records,
            styles: styles.get(t).cloned().unwrap_or_default(),
        });
    }
    save_edits(file, &edits, counts, true)
}

/// Writes `edits` in place ([`save_in_place`]), or else rewrites the
/// whole file.
fn save_edits(
    file: &File,
    edits: &[TableEdit],
    counts: &BTreeMap<u32, BTreeMap<u32, u32>>,
    in_place: bool,
) -> Result<Vec<u8>, Error> {
    if edits.is_empty() {
        return Ok(file.bytes().to_vec());
    }
    // A key that cannot be spelled would corrupt the records after it.
    let values = edits.iter().flat_map(|e| e.records.values().flatten());
    for (key, _) in values.flatten().filter(|(_, v)| !v.is_empty()) {
        let (field, rep) = schema::split_rep_key(*key);
        if rep > u32::from(fmstore::record::LAST_REPETITION) {
            return Err(Error::Repetition { field, rep });
        }
    }
    if in_place && let Some(out) = save_in_place(file, edits, counts) {
        return Ok(out);
    }
    let mut old_sets: BTreeMap<u32, Option<fmstore::postings::RecordSet>> = BTreeMap::new();
    for e in edits {
        let p13 = [path_elem(e.table.id), vec![13]];
        old_sets.insert(e.table.id, read_record_set(file.bytes(), &p13)?);
    }
    let mut entries = write::entries_to_rewrite(file)?;
    let mut touched = Vec::new();
    for e in edits {
        let (t, table) = (e.table.id, e.table);
        touched.push(t);
        let changed: BTreeSet<u32> = e.records.keys().copied().collect();
        let new = |r: &u32| e.records.get(r).and_then(Option::as_ref);
        let last = last_record_id(file, t)?.max(e.after.last().copied().unwrap_or(0));
        let old_counts = schema::modification_counts(file, table)?;
        let given = counts.get(&t);
        let tp = path_elem(t);
        // Drop what is regenerated; keep other non-field keys of edited
        // records (key 252, the modification count, is written below).
        let mut kept_meta: BTreeMap<u32, BTreeMap<Vec<u8>, Vec<u8>>> = BTreeMap::new();
        let edited = |e: &Entry| -> Option<u32> {
            let at = e.path.len() >= 3
                && e.path[0] == tp
                && e.path.get(1).and_then(|x| crate::path_int(x)) == Some(5);
            let r = key_int(e.path.get(2).filter(|_| at)?)?;
            new(&r).is_some().then_some(r)
        };
        let mut olds: BTreeMap<u32, BTreeMap<_, _>> = BTreeMap::new();
        for e in &entries {
            if let Some(r) = edited(e)
                && let Some((k, v)) = entry_item(e)
            {
                olds.entry(r).or_default().insert(k, v);
            }
        }
        let unread: BTreeMap<u32, BTreeSet<Vec<u8>>> = olds
            .into_iter()
            .filter_map(|(r, old)| Some((r, unread_keys(&old, table, new(&r)?))))
            .collect();
        entries.retain(|e| {
            // Compare spelled elements: a TO reference `D0 00 02` also reads as 130.
            let int = |i: usize| e.path.get(i).and_then(|x| crate::path_int(x));
            let key = item_int_key(&e.item);
            if e.path.first() == Some(&tp) {
                return match (e.path.len(), int(1)) {
                    // [T] key 0: last record id.
                    (1, _) => key != Some(0),
                    // [T].[5].[R]…: a changed record.
                    (3.., Some(5))
                        if let Some(r) = e
                            .path
                            .get(2)
                            .and_then(|x| key_int(x))
                            .filter(|r| changed.contains(r)) =>
                    {
                        if let Some(keys) = unread.get(&r)
                            && let Some((k, _)) = entry_item(e)
                            && k.full.get(3).is_some_and(|k| keys.contains(k))
                        {
                            return true;
                        }
                        if e.path.len() == 3
                            && new(&r).is_some()
                            && let Some((k, v)) = entry_item(e)
                            && k.kind == fmstore::tree::ItemKind::Value
                            && let Some(raw) = k.full.last()
                            && let Some(at) = schema::kept_key(raw, table)
                        {
                            // Two spellings of one key: FileMaker's wins.
                            let kept = kept_meta.entry(r).or_default();
                            if at == *raw {
                                kept.insert(at, v);
                            } else {
                                kept.entry(at).or_insert(v);
                            }
                        }
                        false
                    }
                    // [T].[13]: record-id set, rewritten below.
                    (2, Some(13)) => false,
                    _ => true,
                };
            }
            let counter = e.path.len() == 4
                && e.path[..3] == [[3], [16], [5]]
                && e.path[3] == tp
                && key == Some(251);
            !counter
        });
        // Change counter and last record id.
        let counter = crate::graph::next_counter(file.bytes(), t, table_counter(file, t)?);
        entries.push(kv(
            [3, 16, 5]
                .iter()
                .map(|x| vec![*x])
                .chain([tp.clone()])
                .collect(),
            251,
            counter.to_be_bytes().to_vec(),
        ));
        entries.push(kv(vec![tp.clone()], 0, counter_value(last)));
        if !entries
            .iter()
            .any(|e| e.path == [tp.clone()] && e.item == [0x80])
        {
            entries.push(Entry {
                path: vec![tp.clone()],
                item: vec![0x80],
            });
        }
        // Record-id set: the file's entries edited (REC-01 v1.2 §2.3).
        let p13 = vec![tp.clone(), vec![13]];
        let set = fmstore::postings::edit_set(old_sets.remove(&t).flatten(), &e.after);
        entries.push(Entry {
            path: p13.clone(),
            item: vec![0x80],
        });
        entries.extend(id_set_entries(&p13, &set)?);
        // Changed and new records. The records node [T].[5] must exist:
        // FileMaker, finding it missing when it adds a record, starts it
        // afresh and loses the records under it.
        let p5 = vec![tp.clone(), vec![5]];
        if !e.after.is_empty() && !entries.iter().any(|e| e.path == p5 && e.item == [0x80]) {
            entries.push(Entry {
                path: p5,
                item: vec![0x80],
            });
        }
        for r in &changed {
            let Some(values) = new(r) else { continue };
            let rec = vec![tp.clone(), vec![5], path_elem(*r)];
            entries.push(Entry {
                path: rec.clone(),
                item: vec![0x80],
            });
            for (f, v) in values {
                if !v.is_empty() {
                    let st = e.styles.get(r).and_then(|s| s.get(f));
                    entries.extend(styled_entries(&rec, *f, v, st));
                }
            }
            for (k, v) in kept_meta.remove(r).unwrap_or_default() {
                entries.push(Entry {
                    path: rec.clone(),
                    item: kv_raw(&k, &v),
                });
            }
            let kept = given.and_then(|c| c.get(r)).copied().unwrap_or(0);
            let count = if e.before.contains(r) {
                kept.max(old_counts.get(r).copied().unwrap_or(0) + 1)
            } else {
                kept
            };
            if count > 0 {
                entries.push(kv(rec.clone(), 252, mod_count_value(count)));
            }
        }
    }
    write::sort(&mut entries);
    let mut out = write::build(&file.bytes()[..crate::SECTOR], &entries)?;
    // Indexes: rebuilt by fmstore (REC-05 §2.4), or dropped with their
    // flags cleared when a value has no key (REC-03b §2.2).
    for t in touched {
        // Whether the table has an index, read without its records:
        // reading a large file's every item costs seconds.
        let file = File::from_bytes(out.clone())?;
        let sub = file.subset(|a, b| a == 3 || (a == t && matches!(b, Some(1 | 3))))?;
        if fmstore::index::has_indexes(sub.bytes(), t).map_err(Error::Index)? {
            fmstore::index::rebuild_indexes(&mut out, t, fmstore::update::Layout::default())
                .map_err(Error::Index)?;
        }
    }
    Ok(out)
}

/// [`save_edits`] as FileMaker writes a commit (STO-03c §2.4): only the
/// items that change, in the leaves that hold them
/// ([`fmstore::update::commit`]), then each edited table's indexes for the
/// edited records only ([`fmstore::index::update_indexes`]). The same
/// items as the rewrite, read back. `None` when the file does not allow
/// it (a record spelled otherwise, an index `fmstore` refuses …): the
/// caller rewrites the whole file.
fn save_in_place(
    file: &File,
    edits: &[TableEdit],
    counts: &BTreeMap<u32, BTreeMap<u32, u32>>,
) -> Option<Vec<u8>> {
    use fmstore::tree::{ItemKey, lookup, scan_under};
    use fmstore::update::{Changes, Layout, commit};
    let b = file.bytes();
    let mut ch = Changes::new();
    let put = |e: &Entry, ch: &mut Changes| -> Option<()> {
        let (k, v) = entry_item(e)?;
        ch.insert(k, Some(v));
        Some(())
    };
    for e in edits {
        let (t, table) = (e.table.id, e.table);
        let tp = path_elem(t);
        let given = counts.get(&t);
        let recs: Vec<_> = e
            .records
            .keys()
            .map(|r| vec![tp.clone(), vec![5], path_elem(*r)])
            .collect();
        let found = fmstore::tree::scan_under_each(b, &recs).ok()?;
        for (((r, new), rec), old) in e.records.iter().zip(recs).zip(found) {
            // A record the reader found but not under this spelling.
            if old.is_empty() == e.before.contains(r) {
                return None;
            }
            let mut count = 0;
            let mut kept_meta: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
            let old: BTreeMap<_, _> = old.into_iter().collect();
            let unread = new.as_ref().map(|n| unread_keys(&old, table, n));
            for (k, v) in old {
                if let (Some(keys), Some(at)) = (&unread, k.full.get(3))
                    && keys.contains(at)
                {
                    continue;
                }
                let key = (k.kind == fmstore::tree::ItemKind::Value && k.full.len() == 4)
                    .then(|| k.full[3].as_slice());
                if key == Some(&[252]) {
                    count = read_mod_count(&v);
                }
                // Other non-field keys of an edited record stay.
                let at = key.and_then(|k| schema::kept_key(k, table));
                match at.filter(|_| new.is_some()) {
                    Some(at) if key == Some(&at) => {
                        kept_meta.insert(at, v);
                    }
                    Some(at) => {
                        kept_meta.entry(at).or_insert(v);
                        ch.insert(k, None);
                    }
                    None => {
                        ch.insert(k, None);
                    }
                }
            }
            let Some(values) = new else { continue };
            put(
                &Entry {
                    path: rec.clone(),
                    item: vec![0x80],
                },
                &mut ch,
            )?;
            for (k, v) in kept_meta {
                let full = [rec.as_slice(), &[k]].concat();
                ch.insert(ItemKey::value(full), Some(v));
            }
            for (f, v) in values.iter().filter(|(_, v)| !v.is_empty()) {
                let st = e.styles.get(r).and_then(|s| s.get(f));
                for x in styled_entries(&rec, *f, v, st) {
                    put(&x, &mut ch)?;
                }
            }
            let kept = given.and_then(|c| c.get(r)).copied().unwrap_or(0);
            let count = match e.before.contains(r) {
                true => kept.max(count + 1),
                false => kept,
            };
            if count > 0 {
                put(&kv(rec, 252, mod_count_value(count)), &mut ch)?;
            }
        }
        // Change counter, last record id, the table's and records' nodes.
        let cp: Vec<Vec<u8>> = vec![vec![3], vec![16], vec![5], tp.clone()];
        let counter = match lookup(b, &cp, &[251]).ok()? {
            Some(v) if v.len() == 4 => u32::from_be_bytes([v[0], v[1], v[2], v[3]]),
            _ => 0,
        };
        let counter = crate::graph::next_counter(b, t, counter);
        put(&kv(cp, 251, counter.to_be_bytes().to_vec()), &mut ch)?;
        let last = lookup(b, std::slice::from_ref(&tp), &[0]).ok()?;
        let last = last.and_then(|v| read_counter(&v)).unwrap_or(0);
        let last = last.max(e.after.last().copied().unwrap_or(0));
        put(&kv(vec![tp.clone()], 0, counter_value(last)), &mut ch)?;
        ch.insert(ItemKey::marker(vec![tp.clone()]), Some(Vec::new()));
        if !e.after.is_empty() {
            ch.insert(ItemKey::marker(vec![tp.clone(), vec![5]]), Some(Vec::new()));
        }
        // Record-id set, when the ids changed: the file's entries edited
        // (REC-01 v1.2 §2.3), only the entries that change written.
        if e.before != e.after {
            let p13 = vec![tp.clone(), vec![13]];
            let old = read_record_set(b, &p13).ok()?;
            let set = fmstore::postings::edit_set(old.clone(), &e.after);
            let old_items = old
                .map(|o| fmstore::postings::set_items(&o))
                .unwrap_or_default();
            let new_items = fmstore::postings::set_items(&set);
            for (k, _) in scan_under(b, &p13).ok()? {
                let entry = k.full.get(2).cloned();
                let kept = entry.is_some_and(|x| new_items.iter().any(|(k2, _)| *k2 == x));
                if k.kind == fmstore::tree::ItemKind::Value && k.full.len() == 3 && !kept {
                    ch.insert(k, None);
                }
            }
            ch.insert(ItemKey::marker(p13.clone()), Some(Vec::new()));
            for (k, v) in new_items {
                if !old_items.contains(&(k.clone(), v.clone())) {
                    let mut full = p13.clone();
                    full.push(k);
                    ch.insert(ItemKey::value(full), Some(v));
                }
            }
        }
    }
    let mut out = b.to_vec();
    commit(&mut out, &ch, Layout::default()).ok()?;
    for e in edits {
        let ids = e.records.keys().copied().collect();
        fmstore::index::update_indexes(&mut out, b, e.table.id, &ids, Layout::default()).ok()?;
    }
    Some(out)
}

/// The keys of an edited record (its items `old`, full keys from the table
/// on) that stay as they are, with all they hold: the value of a field that
/// could not be read, which `values` lacks, and a long value under a key
/// that stays ([`schema::kept_key`]).
fn unread_keys(
    old: &BTreeMap<fmstore::tree::ItemKey, Vec<u8>>,
    table: &schema::Table,
    values: &BTreeMap<u32, String>,
) -> BTreeSet<Vec<u8>> {
    let mut keep = BTreeSet::new();
    let mut read = None;
    for (k, v) in old {
        let Some(raw) = k.full.get(3).filter(|raw| !keep.contains(*raw)) else {
            continue;
        };
        if let Some(f) = schema::value_key(raw, table) {
            if v.is_empty() || values.get(&f).is_some_and(|v| !v.is_empty()) {
                continue;
            }
            // Emptied by the edit, or never read.
            let (n, rep) = schema::split_rep_key(f);
            let rec = read.get_or_insert_with(|| fmstore::record::record_of(old, &k.full[..3]));
            let was = |n: u16| rec.fields.get(&n)?.get(&u16::try_from(rep).ok()?);
            if u16::try_from(n).ok().and_then(was).is_none() {
                keep.insert(raw.clone());
            }
        } else if k.full.len() > 4 && schema::kept_key(raw, table).as_ref() == Some(raw) {
            keep.insert(raw.clone());
        }
    }
    keep
}

/// The leaf item an entry of this writer encodes (its key spelled as in
/// the entry): a marker, or one value.
fn entry_item(e: &Entry) -> Option<(fmstore::tree::ItemKey, Vec<u8>)> {
    use fmstore::stream::Event;
    use fmstore::tree::ItemKey;
    if e.item == [0x80] {
        return Some((ItemKey::marker(e.path.clone()), Vec::new()));
    }
    match fmstore::stream::decode(&e.item).ok()?.as_slice() {
        [i] => match &i.event {
            Event::Value { key, value, .. } => {
                let mut full = e.path.clone();
                full.push(key.clone());
                Some((ItemKey::value(full), value.clone()))
            }
            _ => None,
        },
        _ => None,
    }
}

/// `[3].[16].[5].[T]` key 251: incremented by FileMaker whenever the
/// table's records change (once per transaction).
fn table_counter(file: &File, table: u32) -> Result<u32, Error> {
    let mut out = 0;
    file.walk_where(
        |a, b| a == 3 && b == Some(16),
        |path, c| {
            if let (Some([3, 16, 5, t]), crate::Chunk::Kv { key: 251, data }) =
                (int_path(path).as_deref(), c)
                && *t == table
                && data.len() == 4
            {
                out = u32::from_be_bytes([data[0], data[1], data[2], data[3]]);
            }
        },
    )?;
    Ok(out)
}

/// Integer path of an entry, `None` if an element is not an integer.
pub(crate) fn ipath(e: &Entry) -> Option<Vec<u32>> {
    e.path.iter().map(|p| crate::path_int(p)).collect()
}

/// (key, value) of a Kv entry; `00 k` (key k, empty value) included.
pub(crate) fn entry_kv(e: &Entry) -> Option<(u32, Vec<u8>)> {
    match crate::chunk::parse(&e.item).ok()?.first()? {
        crate::Chunk::Kv { key, data } => Some((*key, data.to_vec())),
        crate::Chunk::Data([k]) if e.item.first() == Some(&0) => Some((*k as u32, Vec::new())),
        _ => None,
    }
}

pub(crate) fn spelled(p: &[u32]) -> Vec<Vec<u8>> {
    let node = p.len() > 5 && p[..2] == [4, 5] && p[3] == 5;
    p.iter()
        .enumerate()
        .map(|(i, x)| match *x {
            x if !node || i < 5 || x < 0x80 => path_elem(x),
            // Sub-nodes of a layout object node, as FileMaker spells them:
            // `.[138]` conditions, `.[141]` hide condition and `.[146]` entry
            // calculation (LAY-02 v1.19) in one byte,
            // indexed slots (conditions `128 + i`, a web viewer's `128`)
            // as `00 i`.
            // `.[144]` a text's layout calculations (LAY-09 v1.11).
            x @ (138 | 141 | 144 | 146) if i == 5 => vec![x as u8],
            // A text's style runs `.[1].[255]` (FileMaker Pro 26's files).
            255 if i == 6 && p[5] == 1 => vec![0xFF],
            x => {
                let v = x - 0x80;
                vec![(v >> 8) as u8 & 0x7F, v as u8]
            }
        })
        .collect()
}

/// A Kv entry, `00 k` for an empty value as FileMaker writes it.
pub(crate) fn kv_entry(path: &[u32], key: u32, data: Vec<u8>) -> Entry {
    if data.is_empty() && key < 0x100 {
        return Entry {
            path: spelled(path),
            item: vec![0x00, key as u8],
        };
    }
    kv(spelled(path), key, data)
}

/// A text object's text (FORMAT.md §10): node key `key` (1), or the `.[1]` node
/// when it holds merge references or style runs: key 0 = byte length,
/// character count and 4 (+ 1 with character runs, + 2 with paragraph
/// runs), keys 1… = the text in pieces of [`INLINE_MAX`], `.[1].[255]` = the
/// runs.
fn text_entries(node: &[u32], key: u32, t: &str, runs: &[(u32, Vec<u8>)]) -> Vec<Entry> {
    let enc = encode_text(t);
    if runs.is_empty() && !t.contains('\u{1}') && enc.len() <= INLINE_MAX {
        return vec![kv_entry(node, key, enc)];
    }
    let p: Vec<u32> = node.iter().copied().chain([key]).collect();
    let flags = 4 + runs.iter().map(|r| r.0).sum::<u32>();
    let k0 = [enc.len() as u32, t.encode_utf16().count() as u32, flags]
        .iter()
        .flat_map(|x| x.to_be_bytes())
        .collect();
    let mut out = vec![marker(&p), kv_entry(&p, 0, k0)];
    let pieces = (1..).zip(enc.chunks(INLINE_MAX));
    out.extend(pieces.map(|(i, c)| kv_entry(&p, i, c.to_vec())));
    if !runs.is_empty() {
        let q: Vec<u32> = p.iter().copied().chain([255]).collect();
        out.push(marker(&q));
        // (Cut when long.)
        out.extend(
            runs.iter()
                .flat_map(|(k, v)| cut_entries(&q, *k, v.clone())),
        );
    }
    out
}

pub(crate) fn marker(path: &[u32]) -> Entry {
    Entry {
        path: spelled(path),
        item: vec![0x80],
    }
}

/// Calculation token stream of a text literal, as in button labels
/// (`fmstore::containers::text_constant`), cut at the 32 767 UTF-16 units
/// one holds.
pub fn text_literal_tokens(s: &str) -> Vec<u8> {
    let mut units = 0;
    let fits = |c: &char| {
        units += c.len_utf16();
        units <= 0x7FFF
    };
    let s: String = s.chars().take_while(fits).collect();
    fmstore::containers::text_constant(&s).unwrap_or_default()
}

/// Source form → executable form of the formulas read from layouts since
/// the start ([`keep_exec`]).
static EXECS: std::sync::Mutex<BTreeMap<Vec<u8>, Vec<u8>>> = std::sync::Mutex::new(BTreeMap::new());

/// Remembers the executable form of a layout formula just read. The app
/// holds source forms only, and may write one back into a file that no
/// longer has it (undo after a save) or never had it (a copy into another
/// file): [`exec_form`].
pub(crate) fn keep_exec(source: &[u8], exec: &[u8]) {
    let mut kept = EXECS.lock().unwrap_or_else(|e| e.into_inner());
    // BaseCraft 0.1.4 and before wrote the source form in its place: any
    // other is better.
    if !exec.is_empty() && kept.get(source).is_none_or(|k| k == source && k != exec) {
        kept.insert(source.to_vec(), exec.to_vec());
    }
}

/// The executable form (key 6) of the source form `tokens`. When it cannot
/// be derived (a plug-in's function…), the one read beside the same source
/// form ([`keep_exec`], else anywhere in `file`); without one, an error:
/// the source form is never written in its place, FileMaker would evaluate
/// it.
fn exec_form(file: &File, tokens: &[u8]) -> Result<Vec<u8>, Error> {
    if tokens.is_empty() {
        return Ok(Vec::new());
    }
    let e = match crate::calc::compiled(tokens) {
        Ok(v) => return Ok(v),
        Err(e) => e,
    };
    let kept = EXECS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(v) = kept.get(tokens) {
        return Ok(v.clone());
    }
    drop(kept);
    fmstore::layouts::stored_exec(file.bytes(), tokens)
        .map_err(|e| Error::Layout(e.to_string()))?
        .ok_or_else(|| Error::Layout(format!("a formula cannot be written: {}", e.message)))
}

/// Value `data` of key `key` at `path`, over [`INLINE_MAX`] cut under
/// `[key]`: key 0 its length, keys 1… its slices (STO-03b §2.7).
pub(crate) fn cut_entries(path: &[u32], key: u32, data: Vec<u8>) -> Vec<Entry> {
    if data.len() <= INLINE_MAX {
        return vec![kv_entry(path, key, data)];
    }
    let p: Vec<u32> = path.iter().copied().chain([key]).collect();
    let len = (data.len() as u32).to_be_bytes().to_vec();
    let mut out = vec![marker(&p), kv_entry(&p, 0, len)];
    out.extend(
        (1..)
            .zip(data.chunks(INLINE_MAX))
            .map(|(i, c)| kv_entry(&p, i, c.to_vec())),
    );
    out
}

/// A random version-4 UUID for a new object (keys 216/217).
pub(crate) fn fresh_uuid(seed: u64) -> Vec<u8> {
    use std::hash::{BuildHasher, Hasher};
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let state = std::collections::hash_map::RandomState::new();
    let mut out = Vec::new();
    for half in 0..2u64 {
        let mut h = state.build_hasher();
        h.write_u64(seed);
        h.write_u64(n);
        h.write_u64(half);
        out.extend_from_slice(&h.finish().to_be_bytes());
    }
    // Bytes 6-7 are little-endian (REC-01 §2.8): the version is in byte 7.
    out[7] = (out[7] & 0x0F) | 0x40;
    out[8] = (out[8] & 0x3F) | 0x80;
    out
}

/// The object list blob of layout `l`: key 7 of `[4].[5].[l]`, or keys 1…n
/// of `[4].[5].[l].[7]`.
fn object_blob(entries: &[Entry], l: u32) -> Vec<u8> {
    let mut parts: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    for e in entries {
        match (ipath(e).as_deref(), entry_kv(e)) {
            (Some([4, 5, x]), Some((7, d))) if *x == l => {
                parts.insert(0, d);
            }
            (Some([4, 5, x, 7]), Some((k, d))) if *x == l && k >= 1 => {
                parts.insert(k, d);
            }
            _ => {}
        }
    }
    parts.into_values().flatten().collect()
}

/// Sub-nodes of an object node holding calculations (label, tooltip,
/// APP-13 v1.3.1's accessibility title and help, hide condition, placeholder, LAY-02 v1.19's entry calculation, portal
/// filter, web address) or conditional formats (138).
const NODE_CALCS: [u32; 10] = [2, 3, 4, 5, 6, 37, 128, 138, 141, 146];

#[derive(PartialEq)]
enum NodeCalc<'a> {
    Calc(Option<&'a Vec<u8>>),
    Conditions(&'a [crate::layouts::Condition]),
}

/// What sub-node `sub` of object `o`'s node holds, `None` when the writer
/// does not own it (a tab panel's label, a chart's calculations…).
fn node_calc(o: &crate::layouts::LayoutObject, sub: u32) -> Option<NodeCalc<'_>> {
    use crate::layouts::{WEB_VIEWER, kind};
    Some(match sub {
        2 if o.kind != kind::TAB_PANEL => NodeCalc::Calc(o.label.as_ref()),
        3 => NodeCalc::Calc(o.tooltip.as_ref()),
        4 => NodeCalc::Calc(o.acc_title.as_ref()),
        5 => NodeCalc::Calc(o.acc_help.as_ref()),
        141 => NodeCalc::Calc(o.hide.as_ref()),
        6 => NodeCalc::Calc(o.placeholder.as_ref()),
        146 => NodeCalc::Calc(o.entry_calc.as_ref()),
        37 if o.portal.is_some() => NodeCalc::Calc(o.portal_filter.as_ref()),
        128 if o.external.is_some_and(|e| e.0 == WEB_VIEWER) => NodeCalc::Calc(o.url.as_ref()),
        138 => NodeCalc::Conditions(&o.conditions),
        _ => return None,
    })
}

/// A button's step parameter tree `[obj].[17]` as written (LAY-02 §2.5:
/// the script parameter at `.[17].[128].[5]`), its typed parameters
/// synced first ([`crate::scripts::Step::sync`]); `None` when empty.
fn button_params(o: &crate::layouts::LayoutObject) -> Option<crate::scripts::RawParams> {
    let mut s = o.button.clone()?;
    s.sync();
    Some(s.raw_params).filter(|p| !p.kv.is_empty() || !p.long.is_empty())
}

/// Entries of a calculation node: (object, sub-path, token stream).
type CalcEntries<'a> = dyn Fn(u64, &[u32], &[u8]) -> EntriesResult + 'a;
type EntriesResult = Result<Vec<Entry>, Error>;

/// Node entries of an object's conditional formats: `.[138]` key 4 = count,
/// `.[138].[128 + i]`: key 1 / 6 = compared values (text), key 13 =
/// format and operator, `.[5]` = formula.
fn condition_entries(
    l: u32,
    o: &crate::layouts::LayoutObject,
    calc: &CalcEntries<'_>,
) -> Result<Vec<Entry>, Error> {
    let base = [4, 5, l, 5, o.id as u32, 138];
    if o.conditions.is_empty() {
        return Ok(Vec::new());
    }
    let mut out = vec![
        marker(&base),
        kv_entry(&base, 4, (o.conditions.len() as u16).to_be_bytes().to_vec()),
    ];
    for (i, c) in o.conditions.iter().enumerate() {
        let i = 128 + i as u32;
        let p = [4, 5, l, 5, o.id as u32, 138, i];
        out.push(marker(&p));
        out.extend(text_entries(&p, 1, &c.value1, &[]));
        out.extend(text_entries(&p, 6, &c.value2, &[]));
        out.push(kv_entry(&p, 13, c.format.clone()));
        if let Some(t) = &c.calc {
            out.extend(calc(o.id, &[138, i, 5], t)?);
        }
    }
    Ok(out)
}

/// A text object's text as `fmstore` writes it (LAY-02 v1.9 §2.4): plain
/// (`Some(None)`), or with character runs only (`Some(Some(…))`); `None`
/// for what stays [`text_entries`]' (🔸 paragraph runs, header words 6
/// and 7, a style record of another length).
fn store_text(t: &str, runs: &[(u32, Vec<u8>)]) -> Option<Option<fmstore::layouts::StyledText>> {
    match runs {
        [] => Some(None),
        [(1, b)] => Some(Some(fmstore::layouts::StyledText::decode(t, b)?)),
        _ => None,
    }
}

/// The ids `fmstore` gives the objects added to a layout (LAY-02 v1.9
/// §2.10, `NewObject::id`), in `order`: the app's id when above `last`
/// and not given yet, else one above every id so far, but for those of
/// `dead`: the deleted labels some objects still name (APP-13 v1.4 §2.6.2).
fn new_ids(last: u32, order: &[u64], dead: &BTreeSet<u64>) -> BTreeMap<u64, u32> {
    let floor = u64::from(last);
    let mut top = floor;
    let mut given = BTreeSet::new();
    order
        .iter()
        .map(|&id| {
            let n = if id > floor && !given.contains(&id) {
                id
            } else {
                let mut n = top + 1;
                while dead.contains(&n) {
                    n += 1;
                }
                n
            };
            top = top.max(n);
            given.insert(n);
            (id, n as u32)
        })
        .collect()
}

/// The layouts as `new_ids` renumbered them: object ids and the references
/// between objects (parent, label, popover, front child, tab order).
pub fn renumber(l: &mut crate::layouts::Layout, map: &BTreeMap<u64, u32>) {
    renumber_objects(&mut l.objects, map);
    for id in &mut l.tab_order {
        *id = map.get(id).map_or(*id, |n| u64::from(*n));
    }
}

/// [`renumber`] on objects.
pub fn renumber_objects<'a>(
    objects: impl IntoIterator<Item = &'a mut crate::layouts::LayoutObject>,
    map: &BTreeMap<u64, u32>,
) {
    let m = |id: &mut u64| {
        if let Some(n) = map.get(id) {
            *id = u64::from(*n);
        }
    };
    for o in objects {
        m(&mut o.id);
        for r in [
            &mut o.parent,
            &mut o.label_key,
            &mut o.popover,
            &mut o.active_child,
            &mut o.selected,
        ]
        .into_iter()
        .flatten()
        {
            m(r);
        }
    }
}

/// LAY-02 v1.9 §2.10, LAY-01 v1.5 §2.3: the objects deleted, moved or
/// resized and added in `layouts` (against `old_all`, the file's), through
/// `fmstore::layouts::edit_objects`, one write per layout. A new object's
/// record is built here on a prototype ([`crate::layouts::new_object`]:
/// the fields LAY-02 leaves 🔸 are the prototype's), without its field 6,
/// which `fmstore` fills; its text (when `fmstore` writes it, [`store_text`])
/// and name go with it. Returns the file, the layouts with the ids as
/// written, and the ids added per layout.
#[allow(clippy::type_complexity)]
fn object_edits(
    file: &File,
    old_all: &[crate::layouts::Layout],
    layouts: &[crate::layouts::Layout],
) -> Result<
    Option<(
        Vec<u8>,
        Vec<crate::layouts::Layout>,
        BTreeMap<u32, BTreeSet<u64>>,
    )>,
    Error,
> {
    use crate::layouts::LayoutObject;
    use fmstore::layouts::{Block, Bounds, NewObject, ObjectEdit, Place};
    let err = |e: fmstore::scripts::ScriptError| Error::Layout(e.to_string());
    if layouts.iter().all(|new| {
        old_all
            .iter()
            .find(|l| l.id == new.id)
            .is_none_or(|old| old.objects == new.objects)
    }) {
        return Ok(None);
    }
    let mut out = file.bytes().to_vec();
    let mut written = layouts.to_vec();
    let mut added_ids: BTreeMap<u32, BTreeSet<u64>> = BTreeMap::new();
    let cat = fmstore::layouts::read_layout_catalog(file.bytes()).map_err(err)?;
    let ty = |raw: &[u8]| crate::theme::ObjectStyle::parse(raw).object_type;
    let record = |l: u32, id: u64| {
        cat.objects
            .get(&l)?
            .objects
            .iter()
            .find(|o| u64::from(o.id) == id)
            .map(|o| o.record.encode())
    };
    // Prototype per (kind, style type): the first in the layouts' order.
    let mut protos: BTreeMap<(u64, u32), Vec<u8>> = BTreeMap::new();
    for l in old_all {
        for o in cat.objects.get(&l.id).iter().flat_map(|x| &x.objects) {
            let t = ty(o.record.bytes(5).unwrap_or_default());
            protos
                .entry((o.kind, t))
                .or_insert_with(|| o.record.encode());
        }
    }
    for new in &mut written {
        let Some(old) = old_all.iter().find(|l| l.id == new.id) else {
            continue;
        };
        if old.objects == new.objects {
            continue;
        }
        let l = new.id;
        let olds: BTreeMap<u64, &LayoutObject> = old.objects.iter().map(|o| (o.id, o)).collect();
        let alive: BTreeSet<u64> = new.objects.iter().map(|o| o.id).collect();
        let mut edits = Vec::new();
        let deleted: Vec<u32> = old
            .objects
            .iter()
            .filter(|o| !alive.contains(&o.id))
            .map(|o| o.id as u32)
            .collect();
        let bounds = |n: &LayoutObject| Bounds {
            top: n.bounds.top,
            left: n.bounds.left,
            bottom: n.bounds.bottom,
            right: n.bounds.right,
        };
        for n in &new.objects {
            if let Some(o) = olds.get(&n.id)
                && o.parent == n.parent
                && o.bounds != n.bounds
            {
                edits.push(ObjectEdit::Bounds(n.id as u32, bounds(n)));
            }
        }
        // New objects, a container before what it holds.
        let mut pending: Vec<&LayoutObject> = new
            .objects
            .iter()
            .filter(|o| !olds.contains_key(&o.id))
            .collect();
        pending.sort_by_key(|o| o.id);
        let mut order: Vec<&LayoutObject> = Vec::new();
        while !pending.is_empty() {
            let waiting: BTreeSet<u64> = pending.iter().map(|o| o.id).collect();
            let (ready, rest): (Vec<_>, Vec<_>) = pending
                .into_iter()
                .partition(|o| o.parent.is_none_or(|p| !waiting.contains(&p)));
            // A cycle of parents: the rest as they are.
            let stuck = ready.is_empty();
            order.extend(ready);
            pending = if stuck {
                order.extend(rest);
                Vec::new()
            } else {
                rest
            };
        }
        let last = cat.objects.get(&l).map_or(0, |x| {
            x.objects
                .iter()
                .map(|o| o.id)
                .chain(x.last_id)
                .max()
                .unwrap_or(0)
        });
        let ids: Vec<u64> = order.iter().map(|o| o.id).collect();
        let labels = new.objects.iter().filter_map(|o| o.label_key);
        let dead = labels.filter(|k| !alive.contains(k)).collect();
        let map = new_ids(last, &ids, &dead);
        let id_of = |id: u64| map.get(&id).copied().unwrap_or(id as u32);
        for n in &order {
            let t = ty(&n.style_raw);
            let proto = old
                .objects
                .iter()
                .find(|x| x.kind == n.kind && ty(&x.style_raw) == t)
                .and_then(|x| record(l, x.id))
                .or_else(|| protos.get(&(n.kind, t)).cloned());
            let mut kids: Vec<u64> = new
                .objects
                .iter()
                .filter(|c| c.parent == Some(n.id))
                .map(|c| u64::from(id_of(c.id)))
                .collect();
            kids.sort_unstable();
            let mut r = Block::decode(&crate::layouts::new_object(proto.as_deref(), n, &kids))
                .ok_or_else(|| Error::Layout("object record".into()))?;
            r.0.retain(|f| f.0 != 6);
            let place = match n.parent {
                None => Place::Auto,
                Some(p) => {
                    let portal = new.objects.iter().any(|x| x.id == p && x.portal.is_some());
                    if portal {
                        Place::Portal(id_of(p))
                    } else {
                        Place::Container(id_of(p))
                    }
                }
            };
            let mut o = NewObject {
                record: r,
                id: Some(id_of(n.id)),
                name: Some(n.name.clone()).filter(|s| !s.is_empty()),
                uses: portal_uses(n),
                ..NewObject::default()
            };
            if let Some(t) = &n.text
                && let Some(styled) = store_text(t, &n.text_runs)
            {
                o.text = Some(t.clone());
                o.styled = styled;
                // LAY-02 §2.8: a tab panel's label, the name as a constant.
                if n.kind == crate::layouts::kind::TAB_PANEL {
                    o.label = Some(fmstore::layouts::text_calc(t).map_err(err)?);
                }
            }
            edits.push(ObjectEdit::Add(Box::new(o), place));
        }
        // LAY-14 §2.3, LAY-02 §2.6, §2.8: objects put into a container or
        // taken out of one, once the new containers are there and before
        // the deleted ones go: a deletion takes all a container holds.
        for n in &new.objects {
            let Some(o) = olds.get(&n.id) else { continue };
            let id = n.id as u32;
            if o.parent != n.parent {
                edits.push(ObjectEdit::Reparent(id, n.parent.map(id_of), bounds(n)));
            }
            // LAY-02 §2.1: the field index.
            let field = |o: &LayoutObject| match (o.field, o.portal) {
                (Some((to, f, _)), _) => Some((to, f)),
                (_, Some((to, ..))) => Some((to, 0)),
                _ => None,
            };
            let shown = field(n)
                .filter(|_| field(o) != field(n))
                .and_then(|(to, f)| {
                    Some(fmstore::scripts::FieldRef {
                        occurrence: u32::try_from(to).ok()?,
                        field: u32::try_from(f).ok()?,
                    })
                });
            let uses = portal_uses(n);
            if shown.is_some() || uses != portal_uses(o) {
                edits.push(ObjectEdit::Uses(id, shown, uses));
            }
        }
        if !deleted.is_empty() {
            edits.push(ObjectEdit::Delete(deleted));
        }
        fmstore::layouts::edit_objects(&mut out, l, edits, AUTHOR, Default::default())
            .map_err(err)?;
        if map.iter().any(|(a, b)| *a != u64::from(*b)) {
            renumber(new, &map);
        }
        added_ids.insert(l, map.values().map(|&i| u64::from(i)).collect());
    }
    Ok(Some((out, written, added_ids)))
}

/// The fields a portal's sort and filter use, entered in the field index
/// (LAY-02 §2.6); none for another object.
fn portal_uses(o: &crate::layouts::LayoutObject) -> Vec<fmstore::scripts::FieldRef> {
    if o.portal.is_none() {
        return Vec::new();
    }
    let filter = o.portal_filter.as_deref();
    let filter = filter.and_then(|t| crate::calc::fields(t).ok());
    let sort = o.portal_sort.iter().map(|k| (k.to, k.field));
    sort.chain(filter.into_iter().flatten())
        .map(|(to, field)| fmstore::scripts::FieldRef {
            occurrence: crate::valuelists::occ(to),
            field,
        })
        .collect()
}

/// [`save_layouts`] after the button icons the layouts use are added to
/// the file's icon library from `pictures` ([`crate::containers::save_icons`]);
/// an icon the library numbered otherwise is renumbered in the objects.
pub fn save_layouts_with_icons(
    file: &File,
    layouts: &[crate::layouts::Layout],
    pictures: &BTreeMap<u32, crate::containers::Stored>,
) -> Result<Vec<u8>, Error> {
    let icon = |o: &crate::layouts::LayoutObject| o.icon.map(|i| i.picture);
    let used: BTreeSet<u32> = layouts
        .iter()
        .flat_map(|l| l.objects.iter().filter_map(icon))
        .collect();
    let (bytes, renumbered) =
        crate::containers::save_icons(file.bytes().to_vec(), pictures, &used)?;
    let mut layouts = std::borrow::Cow::Borrowed(layouts);
    if !renumbered.is_empty() {
        for o in layouts.to_mut().iter_mut().flat_map(|l| &mut l.objects) {
            if let Some(i) = &mut o.icon
                && let Some(n) = renumbered.get(&i.picture)
            {
                i.picture = *n;
            }
        }
    }
    save_layouts(&File::from_bytes(bytes)?, &layouts)
}

/// Rebuilds `file` with edited layouts: their forms, then the columns of
/// their tables ([`fmstore::layouts::set_table_columns`]), as a new one is
/// made like its field on the form. The default view that Browse mode sets is
/// written by itself ([`fmstore::layouts::set_layout_views`]): a rebuild
/// moves most of a large file.
pub fn save_layouts(file: &File, layouts: &[crate::layouts::Layout]) -> Result<Vec<u8>, Error> {
    use fmstore::layouts::{TableColumn, Views, set_layout_views, set_table_columns};
    let old = crate::layouts::layouts(file)?;
    let stored = |id| old.iter().find(|l| l.id == id);
    let changed = |l: &&crate::layouts::Layout| stored(l.id).is_some_and(|o| o.table != l.table);
    let changed: Vec<_> = layouts.iter().filter(changed).collect();
    let viewed = |l: &&crate::layouts::Layout| {
        let was = stored(l.id).filter(|o| o.options != l.options);
        was.is_some_and(|o| Views::decode(l.options).encode(o.usual_options()) == l.options)
    };
    let viewed: Vec<_> = layouts.iter().filter(viewed).collect();
    let mut forms = std::borrow::Cow::Borrowed(layouts);
    if !changed.is_empty() || !viewed.is_empty() {
        for l in forms.to_mut() {
            let was = stored(l.id);
            l.table = was.map(|o| o.table.clone()).unwrap_or_default();
            if let Some(o) = was.filter(|o| viewed.iter().any(|v| v.id == o.id)) {
                l.options = o.options;
            }
        }
    }
    let mut bytes = save_forms(file, old, &forms)?;
    for l in viewed {
        let views = Views::decode(l.options);
        set_layout_views(&mut bytes, l.id, views, AUTHOR, Default::default())
            .map_err(|e| Error::Layout(e.to_string()))?;
    }
    for l in changed {
        let columns = l.table.columns.iter().map(|c| TableColumn {
            field: fmstore::scripts::FieldRef {
                occurrence: c.field.0,
                field: c.field.1,
            },
            width: c.width,
            hidden: c.hidden,
        });
        let columns: Vec<_> = columns.collect();
        // (FileMaker's with 12-point type.)
        let heights = l.table.heights.unwrap_or((20.0, 17.0));
        set_table_columns(
            &mut bytes,
            l.id,
            &columns,
            heights,
            AUTHOR,
            Default::default(),
        )
        .map_err(|e| Error::Layout(e.to_string()))?;
    }
    Ok(bytes)
}

/// The forms of [`save_layouts`]. Objects added, moved, resized and
/// deleted go first through `fmstore` ([`object_edits`]); then each layout
/// that differs from the file so written gets its records patched
/// ([`crate::layouts::encode_objects`]), its per-object nodes (calculations,
/// formats, button parameters; texts and names by `fmstore`), parts, name,
/// table occurrence, width, tab order and triggers. Layouts not in the file
/// are skipped (writing new layouts is not supported yet).
fn save_forms(
    file: &File,
    old_all: Vec<crate::layouts::Layout>,
    layouts: &[crate::layouts::Layout],
) -> Result<Vec<u8>, Error> {
    use crate::layouts::{self as ly, LayoutObject};
    let given = file;
    // Nothing to rewrite: the file as it is (a rebuild of a large file
    // costs seconds).
    if layouts.iter().all(|new| {
        old_all
            .iter()
            .find(|l| l.id == new.id)
            .is_none_or(|old| old == new)
    }) {
        return Ok(file.bytes().to_vec());
    }
    // LAY-02 v1.9: objects added, moved, resized and deleted first, by
    // `fmstore`; the rest compares the layouts with the file so written.
    // Without object edits the file and its layouts are read once.
    let rewritten: File;
    let edited: Vec<ly::Layout>;
    let (file, layouts, first, old_all, added_ids) = match object_edits(file, &old_all, layouts)? {
        None => (file, layouts, None, old_all, BTreeMap::new()),
        Some((bytes, mut e, added)) => {
            rewritten = File::from_bytes(bytes)?;
            let again = ly::layouts(&rewritten)?;
            // Field 3's portal bit is the writer's: `fmstore` has set it
            // from the containers, the app does not know it.
            let bit = fmstore::layouts::IN_PORTAL;
            for new in &mut e {
                let stored = again.iter().find(|l| l.id == new.id);
                let stored = stored.iter().flat_map(|l| &l.objects);
                let bits: BTreeMap<u64, u64> = stored.map(|o| (o.id, o.options & bit)).collect();
                for o in &mut new.objects {
                    if let Some(b) = bits.get(&o.id) {
                        o.options = o.options & !bit | b;
                    }
                }
            }
            edited = e;
            (&rewritten, &edited[..], Some(old_all), again, added)
        }
    };
    let first = first.as_ref().unwrap_or(&old_all);
    let mut entries = write::entries_to_rewrite(file)?;
    let mut renamed = Vec::new();
    // Objects renamed and texts written by `fmstore` (LAY-02 v1.9 §2.1,
    // §2.4): (layout, object, name or text).
    let mut names: Vec<(u32, u32, String)> = Vec::new();
    let mut texts: Vec<(u32, u32, String, Option<fmstore::layouts::StyledText>)> = Vec::new();
    // Charts and buttons added or changed: (layout, new, old).
    let mut charts: Vec<(u32, &LayoutObject, Option<&LayoutObject>)> = Vec::new();
    let mut buttons: Vec<(u32, &LayoutObject)> = Vec::new();
    // Layouts given another theme (LAY-04).
    let mut themes: Vec<(u32, u32)> = Vec::new();
    // Written by `fmstore` once the rest is built: widths (LAY-01 §2.5),
    // parts (§2.3), tab orders (LAY-06 §2.3) and triggers (SCR-04 §2.5).
    let mut widths: Vec<(u32, f64)> = Vec::new();
    let mut part_sets: Vec<(u32, Vec<fmstore::layouts::Part>)> = Vec::new();
    let mut tab_sets: Vec<(u32, Vec<u32>)> = Vec::new();
    let mut tab_appends: Vec<(u32, Vec<u32>)> = Vec::new();
    let mut trigger_sets: Vec<(u32, Option<u32>, &[crate::triggers::Trigger])> = Vec::new();
    let store_parts =
        fmstore::layouts::read_layouts(file.bytes()).map_err(|e| Error::Layout(e.to_string()))?;
    for new in layouts {
        let Some(old) = old_all.iter().find(|l| l.id == new.id) else {
            continue;
        };
        if old == new {
            continue;
        }
        let l = new.id;
        let to = (new.table_occurrence & 0xFFF) as u32;
        let lp = [4, 5, l];
        let own_blob = object_blob(&entries, l);
        let olds: BTreeMap<u64, &LayoutObject> = old.objects.iter().map(|o| (o.id, o)).collect();
        let news: BTreeMap<u64, &LayoutObject> = new.objects.iter().map(|o| (o.id, o)).collect();
        let none = BTreeSet::new();
        let added = added_ids.get(&l).unwrap_or(&none);
        let mut add: Vec<Entry> = Vec::new();

        // The records' other fields (🔸 beyond LAY-02's add, move, resize
        // and delete: style, field, portal, button, kind fields, order).
        if old.objects != new.objects {
            let blob = &own_blob;
            let out = ly::encode_objects(blob, old, new);
            if out != *blob {
                entries.retain(|e| match (ipath(e).as_deref(), entry_kv(e)) {
                    (Some([4, 5, x]), Some((7, _))) => *x != l,
                    (Some([4, 5, x, 7, ..]), _) => *x != l,
                    _ => true,
                });
                if out.len() <= INLINE_MAX {
                    add.push(kv_entry(&lp, 7, out));
                } else {
                    let p = [4, 5, l, 7];
                    add.push(marker(&p));
                    add.push(kv_entry(&p, 0, (out.len() as u32).to_be_bytes().to_vec()));
                    for (i, c) in out.chunks(INLINE_MAX).enumerate() {
                        add.push(kv_entry(&p, i as u32 + 1, c.to_vec()));
                    }
                }
            }
        }

        // Per-object nodes: rewritten keys for edited objects (`fmstore`
        // added, deleted and renamed them).
        let node = |id: u64| [4, 5, l, 5, id as u32];
        entries.retain(|e| {
            let Some(p) = ipath(e) else { return true };
            if p.len() < 5 || p[..4] != [4, 5, l, 5] {
                return true;
            }
            let id = p[4] as u64;
            let (Some(o), Some(n)) = (olds.get(&id), news.get(&id)) else {
                return true;
            };
            let key = entry_kv(e).map(|x| x.0);
            match p.len() {
                5 => match key {
                    Some(1) => o.text == n.text && o.text_runs == n.text_runs,
                    Some(13) => o.format == n.format,
                    Some(10) if n.portal.is_some() => o.portal_sort == n.portal_sort,
                    _ => true,
                },
                // Text with merge references or style runs.
                _ if p[5] == 1 => o.text == n.text && o.text_runs == n.text_runs,
                // Tab label calculation of a panel.
                _ if p[5] == 2 && n.kind == 12 => o.text == n.text,
                // A chart's calculations (two-byte sub-nodes) and
                // settings (`8B`): `fmstore::charts` rewrites them.
                _ if n.chart.is_some() && (e.path[5].len() == 2 || p[5] == 139) => true,
                // A button's step parameters, rewritten when they change.
                _ if p[5] == 17 => button_params(o) == button_params(n),
                // A text's layout calculations.
                _ if p[5] == 144 => o.text_calcs == n.text_calcs,
                _ => match node_calc(n, p[5]) {
                    Some(new_calc) => node_calc(o, p[5]) == Some(new_calc),
                    None => true,
                },
            }
        });
        let calc_entries = |id: u64, sub: &[u32], tokens: &[u8]| -> Result<Vec<Entry>, Error> {
            let p: Vec<u32> = [4, 5, l, 5, id as u32].iter().chain(sub).copied().collect();
            let compiled = exec_form(given, tokens)?;
            // FileMaker marks every level of a sub-node (`.[128]` and
            // `.[128].[5]`); without them the file checks as damaged.
            let mut out: Vec<Entry> = (6..p.len()).map(|n| marker(&p[..n])).collect();
            out.extend([marker(&p), kv_entry(&p, 4, vec![1, 0])]);
            out.extend(cut_entries(&p, 5, tokens.to_vec()));
            out.extend(cut_entries(&p, 6, compiled));
            Ok(out)
        };
        // Calculations and conditions of an object (all of them for a new one).
        let node_entries = |n: &LayoutObject, o: Option<&LayoutObject>| -> EntriesResult {
            let mut out = Vec::new();
            for sub in NODE_CALCS {
                let Some(NodeCalc::Calc(new_calc)) = node_calc(n, sub) else {
                    if sub == 138 && o.is_none_or(|o| o.conditions != n.conditions) {
                        out.extend(condition_entries(l, n, &calc_entries)?);
                    }
                    continue;
                };
                if o.and_then(|o| node_calc(o, sub)) == Some(NodeCalc::Calc(new_calc))
                    || new_calc.is_none()
                {
                    continue;
                }
                if let Some(t) = new_calc {
                    // A web viewer's address is one level down (`.[128].[5]`).
                    let path: &[u32] = if sub == 128 { &[128, 5] } else { &[sub] };
                    out.extend(calc_entries(n.id, path, t)?);
                }
            }
            // LAY-09 v1.11 §2.1.4: `.[144].[i].[5]`, key 04 the context
            // occurrence (`03 D0 hi lo`, the layout's).
            if o.is_none_or(|o| o.text_calcs != n.text_calcs) {
                let [hi, lo] = (to.saturating_sub(128) as u16).to_be_bytes();
                // (One that does not compile has none.)
                let calcs = n.text_calcs.iter().enumerate();
                for (i, t) in calcs.filter(|(_, t)| !t.is_empty()) {
                    let i = i as u32;
                    let p = [4, 5, l, 5, n.id as u32, 144, i, 5];
                    let mut e = calc_entries(n.id, &[144, i, 5], t)?;
                    e.retain(|x| {
                        ipath(x).as_deref() != Some(&p) || entry_kv(x).map(|k| k.0) != Some(4)
                    });
                    e.push(kv_entry(&p, 4, vec![3, 0xD0, hi, lo]));
                    out.extend(e);
                }
            }
            if o.is_none_or(|o| o.format != n.format)
                && let Some(f) = &n.format
            {
                out.push(kv_entry(&node(n.id), 13, f.encode()));
            }
            // The sort fields joined the field index with [`object_edits`].
            if o.is_none_or(|o| o.portal_sort != n.portal_sort) && !n.portal_sort.is_empty() {
                let b = crate::graph::sort_bytes(&n.portal_sort);
                out.push(kv_entry(&node(n.id), 10, b));
            }
            Ok(out)
        };
        for n in &new.objects {
            let Some(o) = olds.get(&n.id) else { continue };
            if (o.text != n.text || o.text_runs != n.text_runs)
                && let Some(t) = &n.text
            {
                match store_text(t, &n.text_runs) {
                    Some(styled) => texts.push((l, n.id as u32, t.clone(), styled)),
                    None => add.extend(text_entries(&node(n.id), 1, t, &n.text_runs)),
                }
                if n.kind == 12 {
                    add.extend(calc_entries(n.id, &[2], &text_literal_tokens(t))?);
                }
            }
            if o.name != n.name {
                names.push((l, n.id as u32, n.name.clone()));
            }
            if let Some(p) = button_params(n).filter(|p| button_params(o).as_ref() != Some(p)) {
                add.extend(p.entries(&[4, 5, l, 5, n.id as u32, 17]));
            }
            add.extend(node_entries(n, Some(o))?);
            // LAY-02 v1.10: no `D9` on a new object (FileMaker writes none).
        }

        // Tab order (`fmstore::layouts::set_tab_order`, below): the
        // file's as `fmstore` left it (new fields, button bars, web viewers
        // and slide controls appended, re-sorted on a move, LAY-02 v1.11)
        // unless the app changed it; then the new ones the app's order
        // left out, appended to `15` without `07`
        // (`fmstore::layouts::append_tab_order`, X15–X16).
        let alive = |ids: &[u64]| -> Vec<u64> {
            ids.iter()
                .copied()
                .filter(|id| news.contains_key(id))
                .collect()
        };
        let before = first
            .iter()
            .find(|f| f.id == l)
            .map(|f| alive(&f.tab_order));
        let tabs = if before.as_deref() == Some(&alive(&new.tab_order)) {
            old.tab_order.clone()
        } else {
            alive(&new.tab_order)
        };
        let tail: Vec<u32> = new
            .objects
            .iter()
            .filter(|n| added.contains(&n.id) && !tabs.contains(&n.id))
            .filter(|n| {
                matches!(n.kind, 1 | 16 | 18)
                    || n.external
                        .is_some_and(|e| e.0 == crate::layouts::WEB_VIEWER)
            })
            .map(|n| n.id as u32)
            .collect();
        if tabs != old.tab_order {
            tab_sets.push((l, tabs.iter().map(|&i| i as u32).collect()));
        }
        if !tail.is_empty() {
            tab_appends.push((l, tail));
        }

        // Parts (`fmstore::layouts::set_parts`, below), when the app
        // changed them (`fmstore` keeps the lists as objects come, move and
        // go). LAY-01 v1.5 §2.3: each part lists the objects of the
        // stacking order whose top it holds (below the last part, the
        // last), in that order. A part kept (same node and type) keeps its
        // block, the fields changed set on it.
        let olds_store = store_parts
            .get(&l)
            .and_then(|e| e.parts.clone())
            .unwrap_or_default();
        let same_parts = first
            .iter()
            .find(|f| f.id == l)
            .is_some_and(|f| f.parts == new.parts);
        let stacking = if same_parts {
            Vec::new()
        } else {
            fmstore::layouts::read_objects(file.bytes(), l)
                .map_err(|e| Error::Layout(e.to_string()))?
                .stacking
        };
        let part_of = |top: f64| {
            new.parts
                .iter()
                .position(|p| top < p.top + p.height)
                .unwrap_or(new.parts.len().saturating_sub(1))
        };
        let parts: Vec<fmstore::layouts::Part> = new
            .parts
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let ids: Vec<u32> = stacking
                    .iter()
                    .copied()
                    .filter(|id| {
                        news.get(&u64::from(*id))
                            .is_some_and(|o| part_of(o.bounds.top) == i)
                    })
                    .collect();
                let kept = old
                    .parts
                    .iter()
                    .find(|o| (o.id, o.kind) == (p.id, p.kind) && p.id != 0)
                    .zip(olds_store.get((p.id as usize).wrapping_sub(1)));
                fmstore::layouts::Part {
                    block: match kept {
                        Some((o, s)) => ly::part_block(s.block.clone(), o, p),
                        None => ly::new_part_block(p),
                    },
                    objects: ids,
                }
            })
            .collect();
        if !same_parts && parts != olds_store {
            part_sets.push((l, parts));
        }

        // LAY-04 v1.4 §2.9, v1.6 §2.11: keys `21` (33) and `17` (23), the
        // theme changes and style names held by the layout, inline or as
        // a long value `[L].[33]` (as key 7); emptied to length 0.
        // LAY-14 §2.5: the guides, key `16` (22), in the same way.
        for (k, was, out) in [
            (33, &old.styles_raw, &new.styles_raw),
            (23, &old.names_raw, &new.names_raw),
            (
                0x16,
                &ly::encode_guides(&old.guides),
                &ly::encode_guides(&new.guides),
            ),
        ] {
            if was == out {
                continue;
            }
            entries.retain(|e| match (ipath(e).as_deref(), entry_kv(e)) {
                (Some([4, 5, x]), Some((key, _))) => (*x, key) != (l, k),
                (Some([4, 5, x, key, ..]), _) => (*x, *key) != (l, k),
                _ => true,
            });
            add.extend(cut_entries(&lp, k, out.clone()));
        }

        // Header (key 2 of the layout and of its catalog entry): table
        // occurrence, width, menu set, printing; options (241) and flags
        // (240), kept in both places; name.
        let catalog = [4, 1, 7, l];
        let mut seen = BTreeSet::new();
        for e in entries.iter_mut() {
            let p = ipath(e);
            let Some((key, d)) = entry_kv(e) else {
                continue;
            };
            let header = p.as_deref() == Some(&lp);
            if !header && p.as_deref() != Some(&catalog) {
                continue;
            }
            if let (240 | 241, true) = (key, old.flags != new.flags || old.options != new.options) {
                seen.insert((header, key));
                let v = if key == 240 { new.flags } else { new.options };
                e.item = write::encode(&Item::Kv {
                    key,
                    data: v.to_be_bytes().to_vec(),
                });
                continue;
            }
            let any = old.table_occurrence != new.table_occurrence
                || old.menu_set != new.menu_set
                || header
                    && (old.columns != new.columns
                        || old.column_width != new.column_width
                        || old.margins != new.margins);
            if key != 2 || !any {
                continue;
            }
            let Some(mut m) = crate::pb::MsgBuf::parse(&d) else {
                continue;
            };
            use crate::pb::Field::{F64, Varint};
            if old.table_occurrence != new.table_occurrence {
                m.set(2, Varint(new.table_occurrence));
            }
            if old.menu_set != new.menu_set {
                m.set(3, Varint(new.menu_set));
            }
            if header && old.column_width != new.column_width {
                m.set(10, F64(new.column_width));
            }
            if header && old.columns != new.columns {
                m.set(11, Varint(new.columns));
            }
            if header && old.margins != new.margins {
                let mut g = m.msg(12);
                for (f, v) in (1..).zip(new.margins) {
                    g.set(f, F64(v));
                }
                m.set_msg(12, &g);
            }
            e.item = write::encode(&Item::Kv {
                key: 2,
                data: m.encode(),
            });
        }
        // FileMaker writes key 240 of a layout only once it is not 0.
        for (header, key, v) in [
            (true, 241, new.options),
            (true, 240, new.flags),
            (false, 241, new.options),
            (false, 240, new.flags),
        ] {
            if (old.flags != new.flags || old.options != new.options)
                && v != 0
                && !seen.contains(&(header, key))
            {
                let p = if header {
                    lp.to_vec()
                } else {
                    catalog.to_vec()
                };
                add.push(kv_entry(&p, key, v.to_be_bytes().to_vec()));
            }
        }
        if old.width != new.width {
            widths.push((l, new.width));
        }
        if old.triggers != new.triggers {
            trigger_sets.push((l, None, &new.triggers));
        }
        for n in &new.objects {
            let before = olds.get(&n.id).map_or(&[][..], |o| o.triggers.as_slice());
            if before != n.triggers.as_slice() {
                trigger_sets.push((l, Some(n.id as u32), &n.triggers));
            }
        }
        if old.name != new.name {
            renamed.push((l, new.name.clone()));
        }
        for n in new.objects.iter().filter(|n| n.chart.is_some()) {
            let o = olds.get(&n.id).copied();
            if o.is_none_or(|o| o.chart != n.chart) {
                charts.push((l, n, o));
            }
        }
        if old.theme != new.theme {
            themes.push((l, new.theme));
        }
        // A new button may carry its prototype's icon: every one is set.
        for n in new.objects.iter().filter(|n| n.kind == ly::kind::BUTTON) {
            if olds.get(&n.id).is_none_or(|o| o.icon != n.icon) {
                buttons.push((l, n));
            }
        }
        entries.extend(add);
    }
    write::sort(&mut entries);
    // Node markers written twice (a sub-node's levels) once.
    entries.dedup_by(|a, b| a.item == [0x80] && a.path == b.path && a.item == b.item);
    let mut out = write::build(&file.bytes()[..crate::SECTOR], &entries)?;
    if !renamed.is_empty() {
        // Names: both name keys and the collation-keyed name index.
        let mut ed = crate::schema_edit::Editor::open(&File::from_bytes(out)?)?;
        for (l, name) in renamed {
            // An empty name is refused by the editor and kept as it was.
            let _ = ed.rename_layout(l, &name);
        }
        out = ed.finish()?;
    }
    for (l, n, o) in charts {
        write_chart(&mut out, l, n, o)?;
    }
    for (l, n) in buttons {
        write_button_icon(&mut out, l, n)?;
    }
    let storage = fmstore::update::Layout::default;
    let err = |e: fmstore::scripts::ScriptError| Error::Layout(e.to_string());
    for (l, t) in themes {
        fmstore::layouts::set_layout_theme(&mut out, l, t, AUTHOR, storage()).map_err(err)?;
    }
    for (l, w) in widths {
        fmstore::layouts::set_layout_width(&mut out, l, w, AUTHOR, storage()).map_err(err)?;
    }
    for (l, parts) in part_sets {
        fmstore::layouts::set_parts(&mut out, l, &parts, AUTHOR, storage()).map_err(err)?;
    }
    for (l, ids) in tab_sets {
        fmstore::layouts::set_tab_order(&mut out, l, &ids, AUTHOR, storage()).map_err(err)?;
    }
    for (l, ids) in tab_appends {
        fmstore::layouts::append_tab_order(&mut out, l, &ids, AUTHOR, storage()).map_err(err)?;
    }
    for (l, object, ts) in trigger_sets {
        let ts = ts.iter().map(|t| store_trigger(given, t));
        let ts = ts.collect::<Result<Vec<_>, _>>()?;
        fmstore::triggers::set_triggers(&mut out, l, object, &ts, AUTHOR, storage())
            .map_err(err)?;
    }
    for (l, o, name) in names {
        let n = Some(name.as_str()).filter(|n| !n.is_empty());
        fmstore::layouts::set_object_name(&mut out, l, o, n, AUTHOR, storage()).map_err(err)?;
    }
    for (l, o, t, styled) in texts {
        fmstore::layouts::set_object_text(&mut out, l, o, &t, styled.as_ref(), AUTHOR, storage())
            .map_err(err)?;
    }
    Ok(out)
}

/// LAY-10 §2.3: button (or segment) `n`'s 16.4–16.6 through
/// `fmstore::layouts::set_button_icon`; without an icon the size stays and
/// the display is « label only ». Its icon must be in the library
/// (`crate::containers::save_icons`).
fn write_button_icon(
    out: &mut Vec<u8>,
    l: u32,
    n: &crate::layouts::LayoutObject,
) -> Result<(), Error> {
    use fmstore::layouts::{BUTTON_LABEL_ONLY, ButtonIcon};
    let err = |e: &dyn std::fmt::Display| Error::Layout(e.to_string());
    let objs = fmstore::layouts::read_objects(out, l).map_err(|e| err(&e))?;
    let Some(cur) = objs
        .objects
        .iter()
        .find(|o| u64::from(o.id) == n.id)
        .and_then(|o| o.button_icon())
    else {
        return Ok(());
    };
    let want = match n.icon {
        Some(i) => ButtonIcon {
            icon: Some(i.picture),
            size: u64::from(i.size),
            display: u64::from(i.position),
        },
        None => ButtonIcon {
            icon: None,
            display: BUTTON_LABEL_ONLY,
            ..cur
        },
    };
    if want == cur {
        return Ok(());
    }
    let storage = fmstore::update::Layout::default();
    fmstore::layouts::set_button_icon(out, l, n.id as u32, want, AUTHOR, storage)
        .map_err(|e| err(&e))
}

/// Who `fmstore` records as the last to change a layout.
pub const AUTHOR: fmstore::tables::Author<'static> = fmstore::tables::Author {
    user: "BaseCraft",
    account: "BaseCraft",
};

/// Writes chart `n` (old version `o`) through `fmstore::charts`: every
/// calculation sub-node either holds (`Some`) or loses (`None`), then the
/// settings block.
fn write_chart(
    out: &mut Vec<u8>,
    l: u32,
    n: &crate::layouts::LayoutObject,
    o: Option<&crate::layouts::LayoutObject>,
) -> Result<(), Error> {
    let Some(c) = n.chart.as_deref() else {
        return Ok(());
    };
    let mut subs: BTreeSet<u16> = c.calcs.iter().map(|x| x.0).collect();
    if let Some(old) = o.and_then(|o| o.chart.as_deref()) {
        subs.extend(old.calcs.iter().map(|x| x.0));
    }
    let calcs: Vec<_> = subs.into_iter().map(|k| (k, c.calc(k).cloned())).collect();
    fmstore::charts::update_chart(
        out,
        l,
        n.id as u32,
        &calcs,
        c.settings.as_ref(),
        AUTHOR,
        fmstore::update::Layout::default(),
    )
    .map_err(|e| Error::Layout(e.to_string()))
}

/// A trigger as `fmstore::triggers` writes it (SCR-04 §2.5): its parameter
/// with its compiled form ([`exec_form`]).
fn store_trigger(
    file: &File,
    t: &crate::triggers::Trigger,
) -> Result<fmstore::triggers::Trigger, Error> {
    let param = t.parameter.as_ref().map(|p| {
        Ok::<_, Error>(fmstore::scripts::Calc {
            source: p.0.clone(),
            exec: exec_form(file, &p.0)?,
        })
    });
    let param = param.transpose()?;
    Ok(fmstore::triggers::Trigger {
        modes: t.modes as u8,
        ..fmstore::triggers::Trigger::new(t.event, t.script, param)
    })
}

#[cfg(test)]
mod tests {
    /// The record keys of files BaseCraft wrote before stay readable.
    #[test]
    fn older_spellings_of_record_ids() {
        assert_eq!(super::key_int(&[0xE0, 0, 0]), Some(2_113_664));
        assert_eq!(super::key_int(&[0xE0, 0, 0, 0]), Some(2_113_664));
        assert_eq!(super::key_int(&[0xDF, 0xFF, 0xFF]), Some(2_113_663));
    }

    use super::*;

    /// A record edited, one long value changed, one record deleted and
    /// one added: the in-place save reads back as the whole-file rewrite
    /// (records, counts, indexes, every item), follows the page-layout
    /// rules, and leaves most pages as they were.
    #[test]
    fn in_place_save_reads_back_as_the_rewrite() {
        use crate::schema::{DataType, Indexing};
        use crate::schema_edit::{Editor, FieldSpec};
        let blank = crate::schema_edit::new_file("T").unwrap();
        let mut ed = Editor::open(&File::from_bytes(blank).unwrap()).unwrap();
        let t = ed.table_id("T").unwrap();
        let mut field = |name: &str, ty, indexed: bool| {
            let mut f = FieldSpec::new(name, ty);
            if indexed {
                f.storage.indexing = Indexing::All;
            }
            ed.add_field(t, &f).unwrap()
        };
        let (name, n, note) = (
            field("Name", DataType::Text, true),
            field("N", DataType::Number, true),
            field("Note", DataType::Text, false),
        );
        let f = File::from_bytes(ed.finish().unwrap()).unwrap();
        let rec = |i: u32| {
            let mut v = Values::from([
                (name, format!("name {}", i % 37)),
                (n, (i % 11).to_string()),
            ]);
            match i % 500 {
                0 => v.insert(note, format!("long — {}", "x".repeat(1500))),
                _ => v.insert(
                    note,
                    format!("note {i} of a table large enough for many pages"),
                ),
            };
            v
        };
        let first: Records = (1..=3000).map(|i| (i, rec(i))).collect();
        let none = BTreeMap::new();
        let base = save_records_in(&f, &[(t, first.clone())].into(), &none, false).unwrap();
        let base = File::from_bytes(base).unwrap();
        let mut second = first;
        second.insert(
            5,
            Values::from([(name, "Changed".into()), (n, "12".into())]),
        );
        second.remove(&7);
        second.insert(3001, rec(3001));
        second
            .get_mut(&1000)
            .unwrap()
            .insert(note, "short now".into());
        let data = [(t, second)].into();
        let inc = File::from_bytes(save_records_in(&base, &data, &none, true).unwrap()).unwrap();
        let full = File::from_bytes(save_records_in(&base, &data, &none, false).unwrap()).unwrap();

        let table = &schema::tables(&inc).unwrap()[0];
        assert_eq!(
            schema::records(&inc, table).unwrap(),
            schema::records(&full, table).unwrap()
        );
        assert_eq!(
            schema::modification_counts(&inc, table).unwrap(),
            schema::modification_counts(&full, table).unwrap()
        );
        assert_eq!(last_record_id(&inc, t).unwrap(), 3001);
        for f in [name, n] {
            let idx = |x: &File| fmstore::index::read_index(x.bytes(), t, f as u16).unwrap();
            assert!(!idx(&inc).is_empty());
            assert_eq!(idx(&inc), idx(&full), "index of field {f}");
        }
        let items = |x: &File| fmstore::tree::scan_items(x.bytes()).unwrap();
        assert_eq!(items(&inc), items(&full));
        assert_eq!(fmstore::update::check_layout(inc.bytes()).unwrap(), []);
        assert_eq!(inc.unreached_leaves(), 0);
        // Most pages are kept byte for byte.
        let pages = base.bytes().len() / crate::SECTOR;
        let same = (1..pages)
            .filter(|&p| {
                let r = p * crate::SECTOR..(p + 1) * crate::SECTOR;
                inc.bytes().get(r.clone()) == Some(&base.bytes()[r])
            })
            .count();
        assert!(same * 10 >= pages * 8, "{same} of {pages} pages kept");
    }

    #[test]
    fn len_ints() {
        assert_eq!(len_int(40), [1, 0x28]);
        assert_eq!(len_int(300), [2, 1, 0x2C]);
        assert_eq!(len_int(0), [1, 0]);
        assert_eq!(read_len_int(&[2, 1, 0x2C]), Some(300));
    }

    #[test]
    fn id_sets_match_filemaker() {
        use fmstore::postings::grid_set;
        let p13 = [vec![0x81, 0x01], vec![13]];
        let items = |ids: BTreeSet<u32>| -> Vec<Vec<u8>> {
            id_set_entries(&p13, &grid_set(&ids))
                .unwrap()
                .into_iter()
                .map(|e| e.item)
                .collect()
        };
        assert_eq!(items(BTreeSet::from([1])), [vec![0x00, 0x01]]);
        assert_eq!(
            items(BTreeSet::from([1, 2])),
            [vec![0x03, 0x00, 0, 0, 0, 6]]
        );
        assert_eq!(
            items((1..=40).collect()),
            [vec![0x05, 0x00, 0xFF, 0xFF, 0xFF, 0xFE, 0, 0, 1, 0xFF]]
        );
        // 32 767 records: 9 pieces on the 3 968 grid (REC-01 v1.2 V15).
        assert_eq!(items((1..=32_767).collect()).len(), 9);
        assert_eq!(counter_value(128), [0x02, 0x80, 0x00]);
        assert_eq!(read_counter(&[0x03, 0xC1, 0x46, 0x20]), Some(100_000));
        assert_eq!(read_counter(&[0x02, 0x01, 0x2C]), Some(300));
    }

    /// Values under the key BaseCraft 0.1.1 wrote for repetitions 128 to
    /// 255, in a record edited in place or by the rewrite: gone or
    /// respelled. A repetition past the number the field now has keeps its
    /// value, under FileMaker's key.
    #[test]
    fn old_repetition_keys_go_with_an_edit() {
        use crate::schema_edit::{Editor, FieldSpec};
        use fmstore::tree::ItemKey;
        let new = crate::schema_edit::new_file("T").unwrap();
        let mut ed = Editor::open(&File::from_bytes(new).unwrap()).unwrap();
        let t = ed.table_id("T").unwrap();
        let mut add = |name: &str, reps| {
            let mut spec = FieldSpec::new(name, schema::DataType::Text);
            spec.storage.repetitions = reps;
            ed.add_field(t, &spec).unwrap()
        };
        let (long, short) = (add("Long", 300), add("Short", 100));
        let f = File::from_bytes(ed.finish().unwrap()).unwrap();
        let rec = Values::from([(long, "1".into()), (schema::rep_key(long, 250), "n".into())]);
        let none = BTreeMap::new();
        let base = save_records_in(&f, &[(t, [(1, rec)].into())].into(), &none, true).unwrap();
        let at = |k: &[u8]| ItemKey::value(vec![path_elem(t), vec![5], vec![1], k.to_vec()]);
        let key = |f: u32, n: u8| at(&[f as u8, n]);
        let new_key = |f, r| at(&schema::value_key_bytes(f, r));
        let mut base = base;
        let put = [
            (key(long, 250), "o"),
            (key(long, 254), "p"),
            (key(short, 200), "hidden"),
            (key(short, 201), "old"),
            (new_key(short, 201), "hidden 2"),
        ];
        let put = put.map(|(k, v)| (k, Some(encode_text(v))));
        fmstore::update::apply(&mut base, &put.into(), Default::default()).unwrap();
        let base = File::from_bytes(base).unwrap();
        let table = &schema::tables(&base).unwrap()[0];
        let read = |f: &File| schema::records(f, table).unwrap()[&1].clone();
        let r = |n| schema::rep_key(long, n);
        let mut now = read(&base);
        assert_eq!(
            now,
            Values::from([
                (long, "1".into()),
                (r(250), "n".into()),
                (r(254), "p".into())
            ])
        );
        now.insert(long, "2".into());
        now.remove(&r(250));
        for in_place in [true, false] {
            let data = [(t, [(1, now.clone())].into())].into();
            let out = save_records_in(&base, &data, &none, in_place).unwrap();
            let items: BTreeMap<_, _> = fmstore::tree::scan_items(&out)
                .unwrap()
                .into_iter()
                .collect();
            for k in [(long, 250), (long, 254), (short, 200), (short, 201)] {
                assert!(!items.contains_key(&key(k.0, k.1)), "{k:?} {in_place}");
            }
            let get = |f, n| items.get(&new_key(f, n)).cloned();
            assert_eq!(get(long, 250), None);
            assert_eq!(get(long, 254), Some(encode_text("p")));
            assert_eq!(get(short, 200), Some(encode_text("hidden")));
            assert_eq!(get(short, 201), Some(encode_text("hidden 2")));
            assert_eq!(read(&File::from_bytes(out).unwrap()), now);
        }
    }

    /// A value that cannot be read, and a long one of a repetition the
    /// field no longer has, stay whole when another field is edited; one
    /// typed in its place replaces it.
    #[test]
    fn values_not_read_survive_an_edit() {
        use crate::schema_edit::{Editor, FieldSpec};
        use fmstore::tree::ItemKey;
        let new = crate::schema_edit::new_file("T").unwrap();
        let mut ed = Editor::open(&File::from_bytes(new).unwrap()).unwrap();
        let t = ed.table_id("T").unwrap();
        let mut add = |name: &str| {
            let spec = FieldSpec::new(name, schema::DataType::Text);
            ed.add_field(t, &spec).unwrap()
        };
        let (a, b) = (add("A"), add("B"));
        let f = File::from_bytes(ed.finish().unwrap()).unwrap();
        let rec = Values::from([(a, "1".into())]);
        let none = BTreeMap::new();
        let mut base = save_records_in(&f, &[(t, [(1, rec)].into())].into(), &none, true).unwrap();
        let mut put = BTreeMap::new();
        // A header with a third word no form has, and a hidden repetition.
        for (k, last) in [(vec![b as u8], 9u8), (vec![b as u8, 3], 4)] {
            let at = vec![path_elem(t), vec![5], vec![1], k];
            let v = |k: u8| ItemKey::value([at.clone(), vec![vec![k]]].concat());
            put.insert(ItemKey::marker(at.clone()), Some(vec![]));
            put.insert(v(0), Some(vec![0, 0, 0, 2, 0, 0, 0, 1, 0, 0, 0, last]));
            put.insert(v(1), Some(encode_text("é")));
        }
        fmstore::update::apply(&mut base, &put, Default::default()).unwrap();
        let base = File::from_bytes(base).unwrap();
        for in_place in [true, false] {
            let save = |rec: Values| {
                let data = [(t, [(1, rec)].into())].into();
                let out = save_records_in(&base, &data, &none, in_place).unwrap();
                let all = fmstore::tree::scan_items(&out).unwrap();
                all.into_iter().collect::<BTreeMap<_, _>>()
            };
            let items = save(Values::from([(a, "2".into())]));
            for (k, v) in &put {
                assert_eq!(items.get(k), v.as_ref(), "{k:?} {in_place}");
            }
            let items = save(Values::from([(a, "2".into()), (b, "new".into())]));
            let at = |k: &[&[u8]]| {
                let rec = [path_elem(t), vec![5], vec![1]].into_iter();
                ItemKey::value(rec.chain(k.iter().map(|k| k.to_vec())).collect())
            };
            let b = [b as u8];
            assert_eq!(items.get(&at(&[&b])), Some(&encode_text("new")));
            assert_eq!(items.get(&at(&[&b, &[0]])), None, "{in_place}");
        }
    }

    /// FileMaker's lists of the records last found (FORMAT.md §13) can be
    /// ahead of their table: a save, in place or not, passes them all.
    #[test]
    fn a_save_passes_the_record_lists() {
        use crate::schema_edit::{Editor, FieldSpec};
        use fmstore::tree::ItemKey;
        let new = crate::schema_edit::new_file("T").unwrap();
        let mut ed = Editor::open(&File::from_bytes(new).unwrap()).unwrap();
        let t = ed.table_id("T").unwrap();
        let spec = FieldSpec::new("A", schema::DataType::Text);
        let a = ed.add_field(t, &spec).unwrap();
        let other = ed.add_occurrence(t, "Other").unwrap();
        let mut f = ed.finish().unwrap();
        let now = table_counter(&File::from_bytes(f.clone()).unwrap(), t).unwrap();
        let mut put = BTreeMap::new();
        for (to, ahead) in [(129, 1), (other, 4)] {
            let at = |k: &[&[u8]]| {
                let list = [vec![0xD0, 0, (to - 128) as u8], vec![7], vec![1]].into_iter();
                ItemKey::value(list.chain(k.iter().map(|k| k.to_vec())).collect())
            };
            put.insert(at(&[&[5], &[0]]), Some(vec![0x40, 0, 0, 0]));
            let counter = u32::to_be_bytes(now + ahead).to_vec();
            put.insert(at(&[&[254], &path_elem(t)]), Some(counter));
        }
        fmstore::update::commit(&mut f, &put, Default::default()).unwrap();
        let f = File::from_bytes(f).unwrap();
        let old = |f: &File| {
            let lists = crate::graph::record_lists(f, &[(129, t), (other, t)]);
            [129, other].map(|to| lists[&to].old)
        };
        assert_eq!(old(&f), [false, false]);
        for in_place in [true, false] {
            let data = [(t, [(1, [(a, "1".into())].into())].into())].into();
            let out = save_records_in(&f, &data, &BTreeMap::new(), in_place).unwrap();
            let out = File::from_bytes(out).unwrap();
            assert_eq!(table_counter(&out, t).unwrap(), now + 5, "{in_place}");
            assert_eq!(old(&out), [true, true], "{in_place}");
        }
    }

    #[test]
    fn values_inline_or_in_subpath() {
        let rec = vec![vec![0x80, 2], vec![5], vec![1]];
        // Seen in FileMaker: "P-001" inline as `06 06 05 …`.
        let e = value_entries(&rec, 6, "P-001");
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].item, [0x06, 0x06, 0x05, 0x0A, 0x77, 0x6A, 0x6A, 0x6B]);
        // Repetitions, as FileMaker wrote them: field 7 rep 2 = "b",
        // field 131 rep 3 = "u3"; long values under the same spelling.
        let e = value_entries(&rec, schema::rep_key(7, 2), "b");
        assert_eq!(e[0].item, [0x09, 0x07, 0x02, 0x38]);
        let e = value_entries(&rec, schema::rep_key(131, 3), "u3");
        assert_eq!(e[0].item, [0x12, 0x80, 0x03, 0x03, 0x2F, 0x69]);
        // STO-04 v1.3 E40, and both numbers from 128 on (🔸): 4 bytes.
        let e = value_entries(&rec, schema::rep_key(5, 254), "x");
        assert_eq!(e[0].item, [0x11, 0x05, 0x80, 0x7E, 0x22]);
        for v in ["x", "xy", "xyz", "abcd"] {
            let e = value_entries(&rec, schema::rep_key(131, 254), v);
            let (k, got) = entry_item(&e[0]).unwrap();
            assert_eq!(k.full.last(), Some(&vec![0x80, 0x03, 0x80, 0x7E]));
            assert_eq!(got, encode_text(v));
        }
        let e = value_entries(&rec, schema::rep_key(12, 2), "04\u{E000}");
        assert_eq!(e[0].path.last(), Some(&vec![0x0C, 0x02]));
        // An em dash takes 2 bytes: sub-path with byte and character counts.
        let e = value_entries(&rec, 3, "Café crème — spécial");
        assert_eq!(e[1].item, [0x05, 0, 0, 0, 0, 0x15, 0, 0, 0, 0x14]);
        assert_eq!(e[2].item[..3], [0x06, 0x01, 0x15]);
        // Over 1000 bytes: chunks of 1000, and a third u32 in key 0.
        let e = value_entries(&rec, 6, &"p".repeat(1001));
        assert_eq!(
            e[1].item,
            [6, 0, 12, 0, 0, 3, 0xE9, 0, 0, 3, 0xE9, 0, 0, 0, 4]
        );
        assert_eq!(e.len(), 4);
    }
    #[test]
    fn a_value_past_the_last_repetition_is_refused() {
        let new = crate::schema_edit::new_file("T").unwrap();
        let mut ed = crate::schema_edit::Editor::open(&File::from_bytes(new).unwrap()).unwrap();
        let id = ed.table_id("T").unwrap();
        let mut spec = crate::schema_edit::FieldSpec::new("F", schema::DataType::Text);
        spec.storage.repetitions = u16::MAX;
        let f = ed.add_field(id, &spec).unwrap();
        let file = File::from_bytes(ed.finish().unwrap()).unwrap();
        let t = schema::tables(&file).unwrap()[0].clone();
        let save = |rep, v: &str| {
            let rec = BTreeMap::from([(schema::rep_key(f, rep), v.to_string())]);
            save_records(&file, &BTreeMap::from([(t.id, BTreeMap::from([(1, rec)]))]))
        };
        assert!(save(32_000, "x").is_ok() && save(32_001, "").is_ok());
        let e = save(32_001, "x");
        assert!(
            matches!(e, Err(Error::Repetition { rep: 32_001, .. })),
            "{e:?}"
        );
    }

    /// A file whose layout (the first number) has three texts, `n`, `n + 1`
    /// and `n + 2` (`n` the second number): the second taken off the
    /// stacking order and marked, the third put in it.
    fn with_records_left_behind() -> (File, u32, u64) {
        use crate::layouts::{Bounds, LayoutObject, layouts};
        use crate::pb::{Field, MsgBuf};
        let blank = include_bytes!("../assets/blank.fmp12").to_vec();
        let file = File::from_bytes(blank).unwrap();
        let mut ls = layouts(&file).unwrap();
        let l = ls.iter_mut().find(|l| !l.parts.is_empty()).unwrap();
        let (id, next) = (l.id, 1 + l.objects.iter().map(|o| o.id).max().unwrap_or(0));
        for i in 0..3 {
            let top = 10.0 + 30.0 * i as f64;
            l.objects.push(LayoutObject {
                id: next + i,
                kind: 2,
                bounds: Bounds {
                    top,
                    left: 10.0,
                    bottom: top + 20.0,
                    right: 90.0,
                },
                text: Some(format!("text {i}")),
                ..Default::default()
            });
        }
        let file = File::from_bytes(save_layouts(&file, &ls).unwrap()).unwrap();
        let mut entries = write::entries(&file).unwrap();
        let mut blob = MsgBuf::parse(&object_blob(&entries, id)).unwrap();
        let (gone, kid) = (next + 1, next + 2);
        blob.0
            .retain(|(f, v)| !(*f == 1 && [gone, kid].iter().any(|i| *v == Field::Varint(*i))));
        for (f, v) in &mut blob.0 {
            let (2, Field::Bytes(b)) = (*f, &mut *v) else {
                continue;
            };
            let mut m = MsgBuf::parse(b).unwrap();
            if m.get(2) == Some(&Field::Varint(gone)) {
                m.set(3, Field::Varint(0x3080_0000));
                m.set(6, Field::Varint(kid));
                *b = m.encode();
            }
        }
        let lp = [4, 5, id];
        entries.retain(|e| match (ipath(e).as_deref(), entry_kv(e)) {
            (Some([4, 5, x]), Some((7, _))) => *x != id,
            (Some([4, 5, x, 7, ..]), _) => *x != id,
            _ => true,
        });
        entries.push(kv_entry(&lp, 7, blob.encode()));
        write::sort(&mut entries);
        let bytes = write::build(file.bytes(), &entries).unwrap();
        (File::from_bytes(bytes).unwrap(), id, next)
    }

    fn object_ids(f: &File, layout: u32) -> Vec<u64> {
        let ls = crate::layouts::layouts(f).unwrap();
        let l = ls.iter().find(|l| l.id == layout).unwrap();
        l.objects.iter().map(|o| o.id).collect()
    }

    /// The guides of a layout and the values of a condition, over 1 000
    /// bytes, are stored in pieces and read back; no value of the layout is
    /// longer.
    #[test]
    fn long_guides_and_condition_values_are_cut() {
        use crate::layouts::{Guide, layouts};
        let blank = include_bytes!("../assets/blank.fmp12").to_vec();
        let file = File::from_bytes(blank).unwrap();
        let mut ls = layouts(&file).unwrap();
        let guides: Vec<_> = (0..100)
            .map(|i| Guide {
                vertical: i % 2 == 0,
                at: f64::from(i),
            })
            .collect();
        ls[0].guides = guides.clone();
        let file = File::from_bytes(save_layouts(&file, &ls).unwrap()).unwrap();
        let mut ls = layouts(&file).unwrap();
        assert_eq!(ls[0].guides, guides);
        let long = (write::entries(&file).unwrap().iter())
            .filter_map(|e| entry_kv(e).map(|(_, d)| d.len()))
            .max();
        assert_eq!(long, Some(INLINE_MAX));
        ls[0].guides.clear();
        let file = File::from_bytes(save_layouts(&file, &ls).unwrap()).unwrap();
        assert_eq!(layouts(&file).unwrap()[0].guides, []);

        let value = "a".repeat(1500);
        let cut: Vec<_> = (text_entries(&[4, 5, 1], 6, &value, &[]).iter())
            .filter_map(|e| entry_kv(e).map(|(k, d)| (ipath(e), k, d.len())))
            .collect();
        let at = Some(vec![4, 5, 1, 6]);
        assert_eq!(
            cut,
            [(at.clone(), 0, 12), (at.clone(), 1, 1000), (at, 2, 500)]
        );
    }

    /// A text with paragraph runs, over 1 000 bytes, is stored in pieces, as
    /// one without.
    #[test]
    fn a_long_text_with_paragraph_runs_is_cut() {
        use crate::layouts::{Bounds, LayoutObject, layouts};
        use fmstore::styled::encode_runs;
        let blank = include_bytes!("../assets/blank.fmp12").to_vec();
        let file = File::from_bytes(blank).unwrap();
        let mut ls = layouts(&file).unwrap();
        let l = ls.iter_mut().find(|l| !l.parts.is_empty()).unwrap();
        let (id, oid) = (l.id, 1 + l.objects.iter().map(|o| o.id).max().unwrap_or(0));
        l.objects.push(LayoutObject {
            id: oid,
            kind: 2,
            bounds: Bounds {
                top: 10.0,
                left: 10.0,
                bottom: 30.0,
                right: 90.0,
            },
            text: Some("short".into()),
            ..Default::default()
        });
        let file = File::from_bytes(save_layouts(&file, &ls).unwrap()).unwrap();
        let mut ls = layouts(&file).unwrap();
        let text = "Two words and more\r".repeat(140);
        let mut centred = [0; 36];
        (centred[1], centred[29]) = (0x80, 2);
        let runs = vec![(2, encode_runs(&[(0, centred)]))];
        let l = ls.iter_mut().find(|l| l.id == id).unwrap();
        let o = l.objects.iter_mut().find(|o| o.id == oid).unwrap();
        (o.text, o.text_runs) = (Some(text.clone()), runs.clone());
        let file = File::from_bytes(save_layouts(&file, &ls).unwrap()).unwrap();
        let ls = layouts(&file).unwrap();
        let l = ls.iter().find(|l| l.id == id).unwrap();
        let o = l.objects.iter().find(|o| o.id == oid).unwrap();
        assert_eq!((o.text.as_ref(), &o.text_runs), (Some(&text), &runs));
        let node = [4, 5, id, 5, oid as u32, 1];
        let lengths: Vec<_> = (write::entries(&file).unwrap().iter())
            .filter(|e| ipath(e).as_deref() == Some(&node))
            .filter_map(|e| entry_kv(e).map(|(k, d)| (k, d.len())))
            .collect();
        assert_eq!(lengths, [(0, 12), (1, 1000), (2, 1000), (3, 660)]);
    }

    /// A marked object record that no stacking order, part or container
    /// lists, and what it holds: not an object of the layout, but kept in
    /// the file by an edit of the others.
    #[test]
    fn records_left_behind_are_no_objects() {
        use crate::layouts::layouts;
        let (file, id, next) = with_records_left_behind();
        let (gone, kid) = (next + 1, next + 2);
        let ids = |f: &File| object_ids(f, id);
        assert!(ids(&file).contains(&next));
        assert!(!ids(&file).contains(&gone) && !ids(&file).contains(&kid));
        let mut ls = layouts(&file).unwrap();
        let l = ls.iter_mut().find(|l| l.id == id).unwrap();
        let o = l.objects.iter_mut().find(|o| o.id == next).unwrap();
        o.style_raw = crate::theme::with_local_prop(
            &o.style_raw,
            crate::theme::SELF,
            crate::theme::NORMAL,
            crate::theme::prop::FONT_WEIGHT,
            Some(&crate::theme::Value::Enum(2)),
        );
        let file = File::from_bytes(save_layouts(&file, &ls).unwrap()).unwrap();
        assert!(!ids(&file).contains(&gone));
        let stored = fmstore::layouts::read_objects(file.bytes(), id).unwrap();
        assert!([gone, kid].iter().all(|i| stored.get(*i as u32).is_some()));
    }

    /// They stay so, byte for byte, when the layout's objects are added
    /// (even under their numbers), moved, sent back and all deleted.
    #[test]
    fn records_left_behind_survive_every_edit() {
        use crate::layouts::{Layout, layouts};
        let (mut file, id, next) = with_records_left_behind();
        let left = [next + 1, next + 2].map(|i| i as u32);
        let records = |f: &File| {
            let all = fmstore::layouts::read_objects(f.bytes(), id).unwrap();
            left.map(|i| all.get(i).unwrap().record.encode())
        };
        let was = records(&file);
        type Edit = (&'static str, fn(&mut Layout, u64));
        let edits: [Edit; 4] = [
            ("add", |l, n| {
                let mut o = l.objects.iter().find(|o| o.id == n).unwrap().clone();
                o.id = n + 1;
                o.text = Some("new".into());
                l.objects.push(o);
            }),
            ("move", |l, _| {
                for o in &mut l.objects {
                    o.bounds.left += 5.0;
                    o.bounds.right += 5.0;
                }
            }),
            ("send back", |l, _| l.objects.rotate_left(1)),
            ("delete all", |l, _| l.objects.clear()),
        ];
        for (name, edit) in edits {
            let mut ls = layouts(&file).unwrap();
            let l = ls.iter_mut().find(|l| l.id == id).unwrap();
            edit(l, next);
            let n = l.objects.len();
            file = File::from_bytes(save_layouts(&file, &ls).unwrap()).unwrap();
            assert_eq!(records(&file), was, "{name}");
            let ids = object_ids(&file, id);
            assert_eq!(ids.len(), n, "{name}: {ids:?}");
            assert!(!left.iter().any(|i| ids.contains(&u64::from(*i))), "{name}");
        }
    }
}
