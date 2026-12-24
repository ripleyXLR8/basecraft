//! Relationship graph: table occurrences (`[3].[17]`) and relationships (`[3].[251]`).

use crate::{Error, File, path_int, store_id};

#[derive(Debug, Clone, Default, PartialEq)]
pub struct TableOccurrence {
    /// Internal id (≥ 128). FileMaker's XML shows `0x104000 | id`.
    pub id: u32,
    pub name: String,
    /// Base table id; for a table of another file, [`external_id`].
    pub base_table: u32,
    pub top: f32,
    pub left: f32,
    pub width: f32,
    pub height: f32,
    /// 🔸 SCH-04 §2.7: the first u32 after the box, not identified (the
    /// XML's `height`); kept as stored.
    pub collapsed_height: u32,
    /// SCH-04 §2.7 display state: 0 all fields, 1 key fields only, 2 the
    /// name only.
    pub state: u32,
    /// Position in the order index `03/11/01/03` (§2.7: the drawing order,
    /// 1 = drawn on top); 0 when not listed. Read by [`table_occurrences`].
    pub order: u32,
    pub rgba: [u8; 4],
    pub raw: Vec<u8>,
}

/// The id in memory of table `table` of data source `source`'s file: ids
/// of the two files must not be taken for each other. Never written.
pub fn external_id(source: u32, table: u32) -> u32 {
    1 << 31 | (source & 0x7FFF) << 16 | table & 0xFFFF
}

/// The data source of a table id made by [`external_id`].
pub fn external_source(table: u32) -> Option<u32> {
    (table >> 31 == 1).then_some(table >> 16 & 0x7FFF)
}

/// The table's id in its own file.
pub fn native_id(table: u32) -> u32 {
    match external_source(table) {
        Some(_) => table & 0xFFFF,
        None => table,
    }
}

impl TableOccurrence {
    fn mark_external(&mut self) {
        let s = self.source();
        if s != 0 {
            self.base_table = external_id(s, self.base_table);
        }
    }

    /// SCH-04 §2.5: the external data source of the occurrence (entry of
    /// the catalog `20`), 0 for a table of this file.
    pub fn source(&self) -> u32 {
        if self.raw.get(1..3).is_none_or(|b| b == [1, 0]) {
            return 0;
        }
        fmstore::occurrences::OccDef::parse(&self.raw).map_or(0, |d| d.source)
    }
}

/// Join operator of a relationship predicate (FORMAT.md §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinOp {
    Equal,
    NotEqual,
    Less,
    LessOrEqual,
    Greater,
    GreaterOrEqual,
    /// Cartesian product (×): every record matches.
    Cartesian,
    Unknown(u8),
}

impl JoinOp {
    pub fn from_code(c: u8) -> JoinOp {
        use JoinOp::*;
        match c {
            0 => Equal,
            1 => NotEqual,
            2 => Less,
            3 => LessOrEqual,
            4 => Greater,
            5 => GreaterOrEqual,
            6 => Cartesian,
            n => Unknown(n),
        }
    }

    pub fn code(self) -> u8 {
        use JoinOp::*;
        match self {
            Equal => 0,
            NotEqual => 1,
            Less => 2,
            LessOrEqual => 3,
            Greater => 4,
            GreaterOrEqual => 5,
            Cartesian => 6,
            Unknown(n) => n,
        }
    }

    /// The symbol FileMaker shows: `=`, `≠`, `<`, `≤`, `>`, `≥`, `×`.
    pub fn symbol(self) -> &'static str {
        use JoinOp::*;
        match self {
            Equal => "=",
            NotEqual => "≠",
            Less => "<",
            LessOrEqual => "≤",
            Greater => ">",
            GreaterOrEqual => "≥",
            Cartesian => "×",
            Unknown(_) => "?",
        }
    }

    /// Reads a symbol (also the ASCII spellings `!=`, `<>`, `<=`, `>=`, `x`, `*`).
    pub fn parse(s: &str) -> Option<JoinOp> {
        use JoinOp::*;
        Some(match s.trim() {
            "=" | "==" => Equal,
            "≠" | "!=" | "<>" => NotEqual,
            "<" => Less,
            "≤" | "<=" => LessOrEqual,
            ">" => Greater,
            "≥" | ">=" => GreaterOrEqual,
            "×" | "x" | "X" | "*" => Cartesian,
            _ => return None,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Predicate {
    pub op: JoinOp,
    pub left_field: u32,
    pub right_field: u32,
}

/// One key of a relationship's sort order: a field of the sorted side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SortKey {
    /// Table occurrence of the field (the sorted side).
    pub to: u32,
    pub field: u32,
    pub descending: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Relationship {
    pub id: u32,
    pub left: u32,
    pub right: u32,
    pub predicates: Vec<Predicate>,
    /// Sort order of the left side's records (empty: unsorted).
    pub left_sort: Vec<SortKey>,
    /// Sort order of the right side's records.
    pub right_sort: Vec<SortKey>,
    pub raw: Vec<u8>,
}

/// Option flags, the last byte of key 2 (FORMAT.md §7).
pub const RIGHT_DELETE: u8 = 0x01;
pub const LEFT_DELETE: u8 = 0x02;
pub const RIGHT_CREATE: u8 = 0x10;
pub const LEFT_CREATE: u8 = 0x20;
pub const RIGHT_SORT: u8 = 0x40;
pub const LEFT_SORT: u8 = 0x80;

impl Relationship {
    pub fn flags(&self) -> u8 {
        self.raw.last().copied().unwrap_or(0)
    }
    pub fn left_cascade_create(&self) -> bool {
        self.flags() & LEFT_CREATE != 0
    }
    pub fn right_cascade_create(&self) -> bool {
        self.flags() & RIGHT_CREATE != 0
    }
    /// Left records are deleted when a related right record is deleted.
    pub fn left_cascade_delete(&self) -> bool {
        self.flags() & LEFT_DELETE != 0
    }
    pub fn right_cascade_delete(&self) -> bool {
        self.flags() & RIGHT_DELETE != 0
    }
}

/// Decodes a table-occurrence reference `03 D0 hi lo` (id = 128 + hi:lo).
pub fn to_ref(b: &[u8]) -> Option<u32> {
    match b {
        [3, 0xD0, hi, lo] => Some(128 + u16::from_be_bytes([*hi, *lo]) as u32),
        _ => None,
    }
}

fn f32_at(b: &[u8], i: usize) -> f32 {
    b.get(i..i + 4)
        .map_or(0.0, |x| f32::from_be_bytes([x[0], x[1], x[2], x[3]]))
}

/// Field reference inside a join predicate: `len, 01, path-int field id`.
fn field_ref(b: &[u8]) -> Option<(u32, &[u8])> {
    let n = *b.first()? as usize;
    let r = b.get(1..1 + n)?;
    Some((path_int(r.get(1..)?)?, &b[1 + n..]))
}

/// A join predicate (`[3].[251].[5].[R].[3]` keys 1…n): `op | len 01 field | len 01 field`.
pub fn parse_predicate(b: &[u8]) -> Option<Predicate> {
    let op = JoinOp::from_code(*b.first()?);
    let (left_field, rest) = field_ref(&b[1..])?;
    let (right_field, _) = field_ref(rest)?;
    Some(Predicate {
        op,
        left_field,
        right_field,
    })
}

/// Field reference `len 01 path-int`.
pub(crate) fn fref(f: u32) -> Vec<u8> {
    let e = crate::save::path_elem(f);
    let mut v = vec![1 + e.len() as u8, 1];
    v.extend(e);
    v
}

/// Table occurrence reference `len 03 D0 hi lo`.
pub(crate) fn len_to(to: u32) -> Vec<u8> {
    let [hi, lo] = (to.saturating_sub(128) as u16).to_be_bytes();
    vec![4, 3, 0xD0, hi, lo]
}

pub fn predicate_bytes(p: &Predicate) -> Vec<u8> {
    [vec![p.op.code()], fref(p.left_field), fref(p.right_field)].concat()
}

/// A sort order: u32 count, then per key `len TO | len 01 field | 00 01 |
/// 02 01 00 | 02 01 00 | 00 01 | value list (00: none) | order | u32 0`.
pub(crate) fn sort_bytes(keys: &[SortKey]) -> Vec<u8> {
    let mut b = (keys.len() as u32).to_be_bytes().to_vec();
    for k in keys {
        b.extend(len_to(k.to));
        b.extend(fref(k.field));
        b.extend([
            0,
            1,
            2,
            1,
            0,
            2,
            1,
            0,
            0,
            1,
            0,
            k.descending as u8,
            0,
            0,
            0,
            0,
        ]);
    }
    b
}

/// Reads a sort order at the start of `b`; returns it and the rest.
pub(crate) fn parse_sort(b: &[u8]) -> Option<(Vec<SortKey>, &[u8])> {
    let n = u32::from_be_bytes(b.get(..4)?.try_into().ok()?);
    let mut rest = &b[4..];
    let mut keys = Vec::new();
    // Length-prefixed item.
    let item = |r: &[u8]| -> Option<usize> { Some(1 + *r.first()? as usize) };
    for _ in 0..n {
        let tl = item(rest)?;
        let to = to_ref(rest.get(1..tl)?)?;
        rest = rest.get(tl..)?;
        let (field, r) = field_ref(rest)?;
        rest = r.get(2..)?; // repetition
        for _ in 0..2 {
            rest = rest.get(item(rest)?..)?;
        }
        rest = rest.get(2..)?;
        rest = rest.get(item(rest)?..)?; // value list
        let descending = *rest.first()? == 1;
        rest = rest.get(5..)?;
        keys.push(SortKey {
            to,
            field,
            descending,
        });
    }
    Some((keys, rest))
}

/// Key 2 of a relationship: `04 TOref (left) 04 TOref (right) | right
/// side's sort order | left side's sort order | 00 00 00 | flags`.
pub fn relationship_bytes(
    left: u32,
    right: u32,
    left_sort: &[SortKey],
    right_sort: &[SortKey],
    flags: u8,
) -> Vec<u8> {
    let mut b = len_to(left);
    b.extend(len_to(right));
    b.extend(sort_bytes(right_sort));
    b.extend(sort_bytes(left_sort));
    b.extend([0, 0, 0, flags]);
    b
}

/// Fills a relationship from its key 2.
pub fn read_relationship(r: &mut Relationship, data: &[u8]) {
    r.raw = data.to_vec();
    r.left = data.get(1..5).and_then(to_ref).unwrap_or(0);
    r.right = data.get(6..10).and_then(to_ref).unwrap_or(0);
    if let Some((right, rest)) = data.get(10..).and_then(parse_sort)
        && let Some((left, _)) = parse_sort(rest)
    {
        r.right_sort = right;
        r.left_sort = left;
    }
}

/// The table occurrences, by id, read by `fmstore` (SCH-04 §2.2).
pub fn table_occurrences(file: &File) -> Result<Vec<TableOccurrence>, Error> {
    // The catalog is under `[3]`: the rest of a large file is not read.
    let sub = file.subset(|a, _| a == 3)?;
    let order: std::collections::BTreeMap<u32, u32> =
        fmstore::tables::read_catalog(sub.bytes(), &fmstore::tables::OCCURRENCES)?
            .order
            .into_iter()
            .map(|(pos, id)| (id, pos))
            .collect();
    Ok(fmstore::occurrences::read_occurrences(sub.bytes())?
        .into_values()
        .map(|o| {
            let mut to = TableOccurrence {
                id: store_id(o.id),
                name: o.name,
                order: order.get(&o.id).copied().unwrap_or(0),
                ..Default::default()
            };
            if let Some(d) = o.def {
                to.base_table = store_id(d.table);
                [to.left, to.top, to.width, to.height] = d.frame;
                let [a, b, c, e, f, g, h, i] = d.unknown;
                to.collapsed_height = u32::from_be_bytes([a, b, c, e]);
                to.state = u32::from_be_bytes([f, g, h, i]);
                to.rgba = d.color;
                to.raw = d.encode().unwrap_or_default();
                to.mark_external();
            }
            to
        })
        .collect())
}

/// Fills an occurrence from its key 2: `02 01 00 | len, 02, path-int base
/// table | f32 left, top, width, height | u32 🔸 | u32 state | rgba`.
pub fn read_occurrence(to: &mut TableOccurrence, d: &[u8]) {
    let n = d.get(3).copied().unwrap_or(0) as usize;
    to.base_table = d.get(5..4 + n).and_then(path_int).unwrap_or(0);
    let f = 4 + n;
    to.left = f32_at(d, f);
    to.top = f32_at(d, f + 4);
    to.width = f32_at(d, f + 8);
    to.height = f32_at(d, f + 12);
    let u32_at = |i: usize| {
        d.get(i..i + 4)
            .map_or(0, |x| u32::from_be_bytes([x[0], x[1], x[2], x[3]]))
    };
    to.collapsed_height = u32_at(f + 16);
    to.state = u32_at(f + 20);
    if let Some(x) = d.len().checked_sub(4).and_then(|i| d.get(i..)) {
        to.rgba = [x[0], x[1], x[2], x[3]];
    }
    to.raw = d.to_vec();
    to.mark_external();
}

/// Key 2 `d` with the box `frame` (left, top, width, height) and display
/// `state` written over (SCH-04 §2.7); the rest, the 🔸 u32 included, kept.
/// `None` when `d` is too short.
pub fn with_box(d: &[u8], frame: [f32; 4], state: u32) -> Option<Vec<u8>> {
    let f = 4 + *d.get(3)? as usize;
    let mut out = d.to_vec();
    for (i, v) in frame.iter().enumerate() {
        out.get_mut(f + 4 * i..f + 4 * i + 4)?
            .copy_from_slice(&v.to_be_bytes());
    }
    out.get_mut(f + 20..f + 24)?
        .copy_from_slice(&state.to_be_bytes());
    Some(out)
}

/// The relationships, by id, read by `fmstore` (SCH-04 §2.3).
pub fn relationships(file: &File) -> Result<Vec<Relationship>, Error> {
    use fmstore::relations::{DESCENDING, SortEntry, read_relationships};
    let sort = |s: &[SortEntry]| -> Vec<SortKey> {
        s.iter()
            .map(|e| SortKey {
                to: store_id(e.occ),
                field: store_id(e.field),
                descending: e.direction == DESCENDING,
            })
            .collect()
    };
    Ok(read_relationships(file.subset(|a, _| a == 3)?.bytes())?
        .rels
        .into_values()
        .map(|r| Relationship {
            id: store_id(r.id),
            left: store_id(r.def.occ1),
            right: store_id(r.def.occ2),
            predicates: r
                .def
                .criteria
                .iter()
                .map(|c| Predicate {
                    op: JoinOp::from_code(c.op.code()),
                    left_field: store_id(c.field1),
                    right_field: store_id(c.field2),
                })
                .collect(),
            left_sort: sort(&r.def.sort1),
            right_sort: sort(&r.def.sort2),
            raw: r.def.encode().unwrap_or_default(),
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn sorted_relationship_round_trips() {
        // Written by FileMaker Pro 26: Clients (129) – Invoices (130),
        // right sorted by Amount (desc) and Day, left by Name; create and
        // delete on the right.
        let b = hex(
            "0403d000010403d00002000000020403d00002020103000102010002010000010001000000000403d0000202010400010201000201000001000000000000000000010403d0000102010700010201000201000001000000000000000000d1",
        );
        let mut r = Relationship::default();
        read_relationship(&mut r, &b);
        assert_eq!((r.left, r.right), (129, 130));
        let k = |to, field, descending| SortKey {
            to,
            field,
            descending,
        };
        assert_eq!(r.right_sort, [k(130, 3, true), k(130, 4, false)]);
        assert_eq!(r.left_sort, [k(129, 7, false)]);
        assert!(r.right_cascade_create() && r.right_cascade_delete());
        assert!(!r.left_cascade_create() && !r.left_cascade_delete());
        assert_eq!(
            relationship_bytes(129, 130, &r.left_sort, &r.right_sort, 0xD1),
            b
        );
        // Unsorted, delete on the left.
        let b = hex("0403d000010403d00003000000000000000000000002");
        read_relationship(&mut r, &b);
        assert!(r.left_cascade_delete() && r.right_sort.is_empty());
        assert_eq!(relationship_bytes(129, 131, &[], &[], 2), b);
    }

    #[test]
    fn predicates_round_trip() {
        for (h, op) in [
            ("00020106020102", JoinOp::Equal),
            ("06020108020104", JoinOp::Cartesian),
            ("03020107020103", JoinOp::LessOrEqual),
        ] {
            let p = parse_predicate(&hex(h)).unwrap();
            assert_eq!(p.op, op);
            assert_eq!(predicate_bytes(&p), hex(h));
            assert_eq!(JoinOp::parse(op.symbol()), Some(op));
        }
    }
}
