//! The chunks of an HBAM7 sector, as the rest of this crate reads them.
//!
//! The instruction stream itself is decoded by `fmstore::stream` (STO-03a).

use crate::Error;

/// One decoded unit of a sector payload. Byte slices borrow the sector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Chunk<'a> {
    /// Anonymous data at the current path.
    Data(&'a [u8]),
    /// Integer key → value.
    Kv { key: u32, data: &'a [u8] },
    /// Byte-string key → value.
    KvLong { key: &'a [u8], data: &'a [u8] },
    /// Enter a sub-path.
    Push(&'a [u8]),
    /// Leave the current sub-path.
    Pop,
    /// Op 0x80: the current path exists as a node. It sorts before
    /// everything under that path.
    Marker,
}

/// Decodes a "path integer" (1 to 3 bytes).
pub fn path_int(b: &[u8]) -> Option<u32> {
    match b {
        [a] => Some(*a as u32),
        [a, b] => Some(0x80 + (((*a & 0x7F) as u32) << 8) + *b as u32),
        [_, b, c] => Some(0x80 + ((*b as u32) << 8) + *c as u32),
        _ => None,
    }
}

/// Decodes a page's data (or one item) into chunks.
pub fn parse(payload: &[u8]) -> Result<Vec<Chunk<'_>>, Error> {
    Ok(parse_spans(payload)?.into_iter().map(|(c, _)| c).collect())
}

/// Like [`parse`], with the bytes each chunk was decoded from (opcode
/// included, pop flag kept). An implicit pop (a flagged value, STO-03b
/// §2.3) has an empty span.
///
/// The instructions are decoded by `fmstore` (STO-03a); this only maps
/// them onto [`Chunk`]s borrowing `payload`: a page's data, one item, or
/// a whole zero-padded data area.
pub fn parse_spans(payload: &[u8]) -> Result<Vec<(Chunk<'_>, &[u8])>, Error> {
    use fmstore::stream::{Event, StreamErrorKind, decode};
    let err = |e: fmstore::stream::StreamError| match e.kind {
        StreamErrorKind::UnknownOp(op) => Error::UnknownOpcode { op, at: e.offset },
        // Damage either way.
        StreamErrorKind::Truncated | StreamErrorKind::TooDeep => Error::Truncated(e.offset),
    };
    // A zero-padded data area (a whole sector payload) ends where only
    // zeros follow an instruction: `00 00` before it is key 0, empty.
    let zeros = payload.len() - payload.iter().rev().take_while(|b| **b == 0).count();
    let (mut instrs, mut len) = match decode(payload) {
        Ok(i) => (i, payload.len()),
        Err(e) if e.offset >= zeros => (decode(&payload[..e.offset]).map_err(err)?, e.offset),
        Err(e) => return Err(err(e)),
    };
    if let Some(cut) = instrs.iter().position(|i| i.op == 0 && i.offset >= zeros) {
        len = instrs[cut].offset;
        instrs.truncate(cut);
    }
    let payload = &payload[..len];
    let mut out = Vec::with_capacity(instrs.len());
    // Push flag of each element of the path: a flagged value pops one
    // element, and goes on while the popped one was pushed with a flag.
    let mut flags: Vec<bool> = Vec::new();
    for (i, ins) in instrs.iter().enumerate() {
        let end = instrs.get(i + 1).map_or(payload.len(), |n| n.offset);
        let span = &payload[ins.offset..end];
        let tail = |n: usize| &span[span.len() - n..];
        let (chunk, popped) = match &ins.event {
            // Both flag bits on a push: an empty node, pushed and popped
            // at once (fmp12's reading; STO-03a reads a push marked as
            // the last child, left on the path). No FileMaker leaf seen
            // has one.
            Event::Push { key, flags: 0xC0 } => {
                flags.push(false);
                (Chunk::Push(tail(key.len())), true)
            }
            Event::Push { key, flags: f } => {
                flags.push(*f != 0);
                (Chunk::Push(tail(key.len())), false)
            }
            Event::Pop => {
                flags.pop();
                (Chunk::Pop, false)
            }
            Event::Marker | Event::Sentinel { .. } => (Chunk::Marker, false),
            Event::Value {
                key,
                value,
                flags: f,
            } => {
                let data = tail(value.len());
                // After the op, and the key's length byte in the
                // length-prefixed form.
                let at = 1 + usize::from(ins.op & 0x18 == 0x18);
                let k = &span[at..at + key.len()];
                let chunk = match ins.op & 0x3F {
                    0x00 | 0x08 | 0x10 | 0x18 => Chunk::Data(k),
                    0x01..=0x07 => Chunk::Kv {
                        key: u32::from(k[0]),
                        data,
                    },
                    0x09..=0x0F => Chunk::Kv {
                        key: path_int(k).ok_or(Error::Truncated(ins.offset))?,
                        data,
                    },
                    // A 3-byte key with a fixed-size value: one anonymous run.
                    0x11..=0x15 => Chunk::Data(&span[1..]),
                    _ => Chunk::KvLong { key: k, data },
                };
                (chunk, *f != 0)
            }
        };
        out.push((chunk, span));
        if popped {
            while let Some(f) = flags.pop() {
                out.push((Chunk::Pop, &payload[end..end]));
                if !f {
                    break;
                }
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_basic_ops() {
        // push 3, kv key 16 = 1 byte, segment 1 of 2 bytes, pop, push+pop (0xE0)
        let p = [
            0x20, 3, 0x01, 16, 0xAA, 0x07, 1, 0, 2, 9, 9, 0x40, 0xE0, 5, 0, 0,
        ];
        let c = parse(&p).unwrap();
        assert_eq!(
            c,
            vec![
                Chunk::Push(&[3]),
                Chunk::Kv {
                    key: 16,
                    data: &[0xAA]
                },
                Chunk::Kv {
                    key: 1,
                    data: &[9, 9]
                },
                Chunk::Pop,
                Chunk::Push(&[5]),
                Chunk::Pop,
            ]
        );
    }

    #[test]
    fn zero_key_inside_payload_is_not_the_end() {
        // push 2, `00 00` (key 0, empty), kv key 1, then zero padding.
        let p = [0x20, 2, 0x00, 0x00, 0x01, 1, 7, 0, 0, 0];
        let c = parse(&p).unwrap();
        assert_eq!(c.len(), 3);
        assert_eq!(c[2], Chunk::Kv { key: 1, data: &[7] });
    }

    #[test]
    fn path_ints() {
        assert_eq!(path_int(&[5]), Some(5));
        assert_eq!(path_int(&[0x80, 0x02]), Some(0x82));
        assert_eq!(path_int(&[0x81, 0x00]), Some(0x180));
        assert_eq!(path_int(&[0xFF, 0x00, 0x01]), Some(0x81));
    }

    #[test]
    fn truncated_is_error() {
        assert!(matches!(parse(&[0x06, 1, 5, 0]), Err(Error::Truncated(_))));
    }
}
