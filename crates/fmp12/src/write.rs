//! Writer: re-serialises a logical key/value store into an HBAM7 file.
//!
//! The store is a list of [`Entry`] in leaf order. [`build`] lays it out
//! with `fmstore`'s tree writer (STO-03c: the five page-layout rules,
//! page 1 the root, stamps and page 0 per STO-01).

use crate::{Chunk, Error, File, SECTOR};

/// Data bytes of a page (STO-02).
pub(crate) const PAYLOAD: usize = fmstore::pages::DATA_LEN;

/// A value to encode with [`encode`], for content built from scratch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Item {
    Data(Vec<u8>),
    Kv {
        key: u32,
        data: Vec<u8>,
    },
    KvLong {
        key: Vec<u8>,
        data: Vec<u8>,
    },
    /// [`Chunk::Marker`].
    Marker,
}

/// One chunk of the store at its path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub path: Vec<Vec<u8>>,
    /// The encoded chunk: opcode (no pop flag) and operands. Entries read
    /// from a file keep FileMaker's bytes: the same key can be spelled
    /// several ways (`06 D8` and `0E 80 58` both read as key 216) and the
    /// spelling decides where it sorts.
    pub item: Vec<u8>,
}

/// The logical content of a file, in leaf order. A node pushed and popped
/// with nothing inside becomes an entry with an empty item.
pub fn entries(file: &File) -> Result<Vec<Entry>, Error> {
    let mut out = Vec::new();
    for s in file.leaves() {
        out.extend(leaf_entries(s.payload).map_err(|e| Error::Sector {
            id: s.id,
            source: Box::new(e),
        })?);
    }
    Ok(out)
}

/// The entries of the leaves [`File::leaves_where`] gives: every entry
/// under the nodes `under` names, for a reader (never a rewrite).
pub fn entries_where(
    file: &File,
    under: impl Fn(u32, Option<u32>) -> bool,
) -> Result<Vec<Entry>, Error> {
    let mut out = Vec::new();
    for id in file.leaves_where(under)? {
        out.extend(
            leaf_entries(file.sector(id).payload).map_err(|e| Error::Sector {
                id,
                source: Box::new(e),
            })?,
        );
    }
    Ok(out)
}

/// [`entries`] for a rewrite of `file` (every writer of this crate starts
/// here): refused for a file whose leaf chain does not reach all its
/// leaves ([`File::unreached_leaves`]), as the rewrite would drop them.
pub fn entries_to_rewrite(file: &File) -> Result<Vec<Entry>, Error> {
    match file.unreached_leaves() {
        0 => entries(file),
        n => Err(Error::Unreached(n)),
    }
}

/// The entries of one leaf payload.
pub fn leaf_entries(payload: &[u8]) -> Result<Vec<Entry>, Error> {
    let mut out = Vec::new();
    let mut path: Vec<&[u8]> = Vec::new();
    let mut pushed = false;
    for (c, raw) in crate::chunk::parse_spans(payload)? {
        match c {
            Chunk::Push(p) => {
                path.push(p);
                pushed = true;
                continue;
            }
            Chunk::Pop => {
                if pushed {
                    out.push(entry(&path, &[]));
                }
                path.pop();
            }
            _ => out.push(entry(&path, raw)),
        }
        pushed = false;
    }
    Ok(out)
}

/// Entry for an item chunk decoded from `raw` (as in [`crate::chunk::parse_spans`]).
fn entry(path: &[&[u8]], raw: &[u8]) -> Entry {
    let mut item = raw.to_vec();
    if let Some(op) = item.first_mut().filter(|op| **op & 0xC0 == 0xC0) {
        *op &= 0x3F;
    }
    Entry {
        path: path.iter().map(|p| p.to_vec()).collect(),
        item,
    }
}

/// Encodes a new item.
pub fn encode(item: &Item) -> Vec<u8> {
    let mut b = Vec::new();
    encode_item(item, &mut b);
    b
}

/// Key bytes: a raw byte below 256 (ops 01–07), else a 2-byte path
/// integer (ops 09–0F). FileMaker never uses the 2-byte form below 256.
fn key_bytes(k: u32) -> Vec<u8> {
    if k < 0x100 {
        vec![k as u8]
    } else {
        let v = k - 0x80;
        vec![0x80 | (v >> 8) as u8, v as u8]
    }
}

fn encode_item(item: &Item, out: &mut Vec<u8>) {
    match item {
        Item::Marker => out.push(0x80),
        Item::Data(d) => {
            let n = d.len();
            match n {
                1 if d[0] != 0 => out.push(0x00),
                2 => out.push(0x08),
                3 => out.push(0x10),
                4 => out.push(0x11),
                5 | 7 | 9 | 11 => out.push(0x11 + ((n - 3) / 2) as u8),
                _ => out.extend_from_slice(&[0x18, n as u8]),
            }
            out.extend_from_slice(d);
        }
        Item::Kv { key, data } => {
            let n = data.len();
            let short = *key < 0x100;
            let kb = key_bytes(*key);
            // 0x0E followed by 0xFF reads as a 6-byte data chunk: avoid it.
            let ff = !short && kb[0] == 0xFF;
            let base = if short { 0x01 } else { 0x09 };
            match n {
                1 => out.push(base),
                2 | 4 | 6 | 8 => out.push(base + (n / 2) as u8),
                _ if n <= 255 && !ff => out.push(base + 5),
                _ => out.push(base + 6),
            }
            out.extend_from_slice(&kb);
            match n {
                1 | 2 | 4 | 6 | 8 => {}
                _ if n <= 255 && !ff => out.push(n as u8),
                _ => out.extend_from_slice(&(n as u16).to_be_bytes()),
            }
            out.extend_from_slice(data);
        }
        Item::KvLong { key, data } => {
            let n = data.len();
            let k = key.len();
            match (k, n) {
                // 0x1B 00 is reserved for a short-key form, so no empty key there.
                (_, 1) => out.extend_from_slice(&[0x19, k as u8]),
                (_, 2 | 6 | 8) | (1.., 4) => {
                    out.extend_from_slice(&[0x19 + (n / 2) as u8, k as u8])
                }
                (3, _) if n <= 255 => out.push(0x16),
                (3, _) => out.push(0x17),
                _ if n <= 255 => out.extend_from_slice(&[0x1E, k as u8]),
                _ => out.extend_from_slice(&[0x1F, k as u8]),
            }
            out.extend_from_slice(key);
            match (k, n) {
                (_, 1 | 2 | 6 | 8) | (1.., 4) => {}
                _ if n <= 255 => out.push(n as u8),
                _ => out.extend_from_slice(&(n as u16).to_be_bytes()),
            }
            out.extend_from_slice(data);
        }
    }
}

/// Key bytes an item sorts by, as written (no opcode); empty for a node
/// marker or an empty node.
fn item_key(b: &[u8]) -> &[u8] {
    let range = match b.first() {
        Some(0x1B) if b.get(1) == Some(&0) => 2..3,
        Some(0x00..=0x07) => 1..2,
        Some(0x08..=0x0F) => 1..3,
        Some(0x10..=0x17) => 1..4,
        Some(0x19..=0x1F) if b.len() > 1 => 2..2 + usize::from(b[1]),
        _ => return &[],
    };
    // A damaged page can end in the middle of an item.
    b.get(range).unwrap_or_default()
}

/// FileMaker's store order: path elements, then the item's key, compared
/// as byte strings element by element (a prefix sorts first).
pub fn sort_key(e: &Entry) -> Vec<&[u8]> {
    let mut k: Vec<&[u8]> = e.path.iter().map(|p| p.as_slice()).collect();
    let key = item_key(&e.item);
    if !e.item.is_empty() && e.item[0] != 0x80 {
        k.push(key);
    }
    k
}

/// Sorts entries into FileMaker's store order (stable).
pub fn sort(entries: &mut Vec<Entry>) {
    drop_leftovers(entries);
    // [`sort_key`]'s order, without two allocations per comparison.
    fn key(e: &Entry) -> impl Iterator<Item = &[u8]> {
        let item = (!e.item.is_empty() && e.item[0] != 0x80).then(|| item_key(&e.item));
        e.path.iter().map(Vec::as_slice).chain(item)
    }
    entries.sort_by(|a, b| key(a).cmp(key(b)));
}

/// Removes empty nodes whose path also holds content: FileMaker leaves them
/// at sector boundaries (a push popped at once), out of store order. Other
/// empty nodes are content (e.g. `[TO].[7].[1].[…]` cache keys) and stay.
pub fn drop_leftovers(entries: &mut Vec<Entry>) {
    use std::collections::HashSet;
    // Only the paths of empty nodes are looked up (few, against millions
    // of entries in a large file).
    let empty: HashSet<&Vec<Vec<u8>>> = entries
        .iter()
        .filter(|e| e.item.is_empty())
        .map(|e| &e.path)
        .collect();
    if empty.is_empty() {
        return;
    }
    let full: HashSet<Vec<Vec<u8>>> = entries
        .iter()
        .filter(|e| !e.item.is_empty() && empty.contains(&e.path))
        .map(|e| e.path.clone())
        .collect();
    entries.retain(|e| !e.item.is_empty() || !full.contains(&e.path));
}

/// The leaf item of an entry (STO-03c §2.1): a marker, or one value with
/// its key as spelled. `None` for an empty node (a push popped at once),
/// which is no item: nothing declares it.
fn leaf_item(e: &Entry) -> Result<Option<fmstore::tree::Item>, Error> {
    use fmstore::stream::Event;
    use fmstore::tree::ItemKey;
    match e.item.as_slice() {
        [] => return Ok(None),
        [0x80] => return Ok(Some((ItemKey::marker(e.path.clone()), Vec::new()))),
        _ => {}
    }
    let bad = || Error::TooLarge {
        path: e.path.clone(),
        len: e.item.len(),
    };
    match fmstore::stream::decode(&e.item)
        .map_err(|_| bad())?
        .as_slice()
    {
        [i] => match &i.event {
            Event::Value { key, value, .. } => {
                let mut full = e.path.clone();
                full.push(key.clone());
                Ok(Some((ItemKey::value(full), value.clone())))
            }
            _ => Err(bad()),
        },
        _ => Err(bad()),
    }
}

/// Bytes of `e` on a page of its own: its path restated, then its item.
fn alone_len(e: &Entry) -> usize {
    let push = |k: &Vec<u8>| 1 + usize::from(k.len() > 3) + k.len();
    e.path.iter().map(push).sum::<usize>() + e.item.len()
}

/// Builds a complete file from `entries` in store order ([`sort`]), keeping
/// `header`'s page 0 (STO-01): `fmstore::tree::build_items`, full pages.
/// [`Error::TooLarge`] when an entry does not fit a page (nothing is
/// written then): no instruction crosses a page (STO-03c §2.3), and a
/// large value must already be split into slices by its writer.
pub fn build(header: &[u8], entries: &[Entry]) -> Result<Vec<u8>, Error> {
    build_in(header, entries, PAYLOAD)
}

/// [`build`] with pages of at most `cap` data bytes (32 fewer for an
/// encrypted file's pages, FORMAT.md §17).
pub(crate) fn build_in(header: &[u8], entries: &[Entry], cap: usize) -> Result<Vec<u8>, Error> {
    let mut items = Vec::with_capacity(entries.len());
    for e in entries {
        if alone_len(e) > cap {
            return Err(Error::TooLarge {
                path: e.path.clone(),
                len: e.item.len(),
            });
        }
        items.extend(leaf_item(e)?);
    }
    // ItemKey order (a marker before a value of the same full key);
    // entries come sorted, so this is one pass. A tree holds one item per
    // key: of two entries with the same key (two scripts named `--` in
    // the name index), the later one is kept.
    items.sort_by(|a, b| a.0.cmp(&b.0));
    items.reverse();
    items.dedup_by(|a, b| a.0 == b.0);
    items.reverse();
    // Pages stamped 1, 2, … and the header counter kept when it is above
    // them (any stamp up to the counter is valid, STO-03c §2.3): page 0
    // stays FileMaker's.
    use fmstore::header::Header;
    let mut header = Header::from_page(header).map_err(Error::Header)?;
    let counter = header.counter();
    header.set_counter(0);
    let layout = fmstore::update::Layout {
        leaf: cap,
        index: cap,
    };
    let mut out =
        fmstore::tree::build_items(header, &items, layout).map_err(|e| Error::TooLarge {
            path: match e {
                fmstore::stream::EncodeError::BadEntry(i) => {
                    items.get(i).map(|x| x.0.full.clone()).unwrap_or_default()
                }
                _ => Vec::new(),
            },
            len: 0,
        })?;
    let mut header = Header::from_page(&out).map_err(Error::Header)?;
    header.set_counter(counter.max(header.counter()));
    out[..SECTOR].copy_from_slice(header.page());
    // A page holding a single item or index entry may use the whole data
    // area: never on an encrypted file's pages.
    for p in 1..fmstore::pages::page_count(&out) as u32 {
        if let Some(page) = fmstore::pages::Page::at(&out, p)
            && page.data().len() > cap
        {
            return Err(Error::TooLarge {
                path: Vec::new(),
                len: page.data().len(),
            });
        }
    }
    Ok(out)
}

/// Rewrites `file` from its logical content.
pub fn rewrite(file: &File) -> Result<Vec<u8>, Error> {
    build(&file.bytes()[..SECTOR], &entries(file)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value larger than a page is an error, not a panic (STO-03c §2.3).
    #[test]
    fn too_large_is_an_error() {
        let big = Entry {
            path: vec![vec![0x81, 0], vec![13]],
            item: encode(&Item::Kv {
                key: 0,
                data: vec![0xFF; 12_500],
            }),
        };
        let header = vec![0u8; SECTOR];
        assert!(matches!(
            build(&header, &[big]),
            Err(Error::TooLarge { len: 12_504, .. })
        ));
    }

    /// Pages built by fmstore keep the five rules of STO-03c (each full
    /// leaf ends with the pops towards the next one's path: FileMaker
    /// Server's consistency check, error 805, otherwise): entries of every
    /// size at depth 4 and 1, so some leaves fill up to the last byte.
    #[test]
    fn built_pages_keep_the_layout_rules() {
        let mut entries = Vec::new();
        for i in 0..3000u32 {
            let path = match i % 7 {
                0 => vec![vec![9]],
                _ => vec![vec![4], vec![5], vec![(i / 50) as u8], vec![1]],
            };
            entries.push(Entry {
                path,
                item: encode(&Item::Kv {
                    key: i,
                    data: vec![7; (i % 300) as usize],
                }),
            });
        }
        sort(&mut entries);
        let blank = include_bytes!("../assets/blank.fmp12");
        let out = build(&blank[..SECTOR], &entries).unwrap();
        let v = fmstore::update::check_layout(&out).unwrap();
        assert!(v.is_empty(), "{v:?}");
        let full = (2..fmstore::pages::page_count(&out) as u32)
            .filter_map(|p| fmstore::pages::Page::at(&out, p))
            .filter(|p| p.kind() == 0 && p.free() < 3)
            .count();
        assert!(full > 0, "no leaf filled up: the test proves nothing");
    }

    #[test]
    fn items_roundtrip_through_parser() {
        let items = [
            Item::Data(vec![7]),
            Item::Data(vec![0]),
            Item::Data(vec![1, 2, 3, 4, 5, 6, 7]),
            Item::Data(vec![9; 40]),
            Item::Kv {
                key: 16,
                data: vec![1],
            },
            Item::Kv {
                key: 3,
                data: vec![1, 2, 3, 4],
            },
            Item::Kv {
                key: 300,
                data: vec![5; 3],
            },
            Item::Kv {
                key: 32640,
                data: vec![5; 3],
            },
            Item::Kv {
                key: 2,
                data: vec![1; 900],
            },
            Item::KvLong {
                key: vec![1, 2, 3],
                data: vec![4; 10],
            },
            Item::KvLong {
                key: vec![1, 2],
                data: vec![4; 300],
            },
        ];
        for it in &items {
            let b = encode(it);
            let parsed = crate::chunk::parse(&b).unwrap();
            let back = match parsed[0] {
                Chunk::Data(d) => Item::Data(d.to_vec()),
                Chunk::Kv { key, data } => Item::Kv {
                    key,
                    data: data.to_vec(),
                },
                Chunk::KvLong { key, data } => Item::KvLong {
                    key: key.to_vec(),
                    data: data.to_vec(),
                },
                _ => panic!(),
            };
            assert_eq!(&back, it, "{b:02x?}");
        }
    }

    /// Index sectors use the shortest forms (STO-03c rule 5), also for a
    /// leaf whose first item has a 3-byte key and a length-prefixed value
    /// (op 16, as record-id sets `[T].[13]` are): fmstore patches child
    /// numbers where the shortest form puts them.
    #[test]
    fn index_keys_in_shortest_form() {
        let entries: Vec<Entry> = (0..3000u16)
            .map(|i| {
                let [a, b] = i.to_be_bytes();
                Entry {
                    path: vec![vec![0x80, 1], vec![13]],
                    item: encode(&Item::KvLong {
                        key: vec![0xC0, a, b],
                        data: vec![1; 5],
                    }),
                }
            })
            .collect();
        assert_eq!(entries[0].item[0], 0x16);
        let blank = include_bytes!("../assets/blank.fmp12");
        let out = build(&blank[..SECTOR], &entries).unwrap();
        let mut index_entries = 0;
        for p in 1..fmstore::pages::page_count(&out) as u32 {
            let page = fmstore::pages::Page::at(&out, p).unwrap();
            if page.kind() == 0 {
                continue;
            }
            let data = page.data();
            let instrs = fmstore::stream::decode_index(data).unwrap();
            for (j, i) in instrs.iter().enumerate() {
                let end = instrs.get(j + 1).map_or(data.len(), |n| n.offset);
                let b = fmstore::stream::encode(std::slice::from_ref(&i.event)).unwrap();
                assert_eq!(b, data[i.offset..end], "page {p}");
                index_entries +=
                    usize::from(matches!(i.event, fmstore::stream::Event::Value { .. }));
            }
        }
        assert!(index_entries > 1, "no separator: the test proves nothing");
    }
}
