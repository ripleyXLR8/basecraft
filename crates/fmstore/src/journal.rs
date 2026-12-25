//! The rollback journal of an in-place commit (GAPS B12; not FileMaker's,
//! which has none, STO-05 §2.4.1): a file next to the database that holds
//! the pages a commit is about to overwrite. It is written and synced
//! before the first page, and removed once the commit is synced. Nothing of
//! it goes into the database.
//!
//! It is used only on the file it was made for, in a state its commit can
//! have left: every page the commit does not touch as it was, and every
//! 512-byte sector of the others as it was, as it was to become or, where
//! the file grew, zero. A file changed, copied over or replaced since does
//! not match, and its journal is ignored, as is a damaged one.
//!
//! Layout (big-endian): magic, page count before, page count after, number
//! of pages, [`hash`] of the untouched pages; per page its number, then its
//! old content (when it was in the file) and the hashes of its new sectors
//! (when it stays in it); the hash of all of that.

use std::collections::{BTreeMap, BTreeSet};
use std::io;

use crate::header::PAGE_SIZE;
use crate::pages::page_count;
use crate::session::PageIo;

const MAGIC: &[u8; 20] = b"BaseCraft journal 1\n";
const SECTOR: usize = 512;
const HASH: usize = 8;
const HASHES: usize = PAGE_SIZE / SECTOR * HASH;

/// Goes on from `h`, 8 bytes at a time (`b`: whole words but at the end). A
/// change of one word always changes the result, any other but once in
/// 2^64. Every commit hashes the whole file: SHA-256 took 370 ms for 100 MB
/// here. The form is fixed, as the next version may read the journal.
fn hash(h: u64, b: &[u8]) -> u64 {
    b.chunks(HASH).fold(h, |h, c| {
        let mut w = [0; HASH];
        w[..c.len()].copy_from_slice(c);
        let x = (h ^ u64::from_le_bytes(w)).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        x ^ (x >> 32)
    })
}

const SEED: u64 = 0x6261_7365_6372_6166;

/// A page's old content, and the hashes of its new sectors.
type Saved<'a> = (Option<&'a [u8]>, Option<&'a [u8]>);

pub(crate) struct Journal<'a> {
    /// Page counts before and after the commit.
    old: usize,
    new: usize,
    untouched: &'a [u8],
    pages: BTreeMap<u32, Saved<'a>>,
}

/// What a journal says of the file next to it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum State {
    /// Not the file of this journal, or changed since.
    Foreign,
    /// The state before the commit or the one after it.
    Whole,
    /// Between the two: [`Journal::put_back`].
    Torn,
}

fn page(file: &[u8], p: u32) -> Option<&[u8]> {
    let o = p as usize * PAGE_SIZE;
    file.get(o..o + PAGE_SIZE)
}

/// The journal of the commit that turns `old` into `new` (whole pages) by
/// writing `written`; page 0 and the pages cut are added.
pub(crate) fn encode(old: &[u8], new: &[u8], written: &[u32]) -> Vec<u8> {
    let (a, b) = (page_count(old) as u32, page_count(new) as u32);
    let pages: BTreeSet<u32> = written.iter().copied().chain([0]).chain(b..a).collect();
    let mut h = SEED;
    for p in (0..a.min(b)).filter(|p| !pages.contains(p)) {
        h = hash(h, page(old, p).unwrap_or_default());
    }
    let mut out = MAGIC.to_vec();
    for n in [a, b, pages.len() as u32] {
        out.extend_from_slice(&n.to_be_bytes());
    }
    out.extend_from_slice(&h.to_be_bytes());
    for p in pages {
        out.extend_from_slice(&p.to_be_bytes());
        out.extend_from_slice(page(old, p).unwrap_or_default());
        for s in page(new, p).unwrap_or_default().chunks(SECTOR) {
            out.extend_from_slice(&hash(SEED, s).to_be_bytes());
        }
    }
    let sum = hash(SEED, &out).to_be_bytes();
    out.extend_from_slice(&sum);
    out
}

impl<'a> Journal<'a> {
    /// `None` when `raw` is no journal, or not a whole one.
    pub(crate) fn parse(raw: &'a [u8]) -> Option<Self> {
        let (body, sum) = raw.split_at_checked(raw.len().checked_sub(HASH)?)?;
        let mut rest = body.strip_prefix(MAGIC)?;
        if hash(SEED, body).to_be_bytes() != *sum {
            return None;
        }
        let mut take = |n: usize| {
            let (a, b) = rest.split_at_checked(n)?;
            rest = b;
            Some(a)
        };
        let int = |b: &[u8]| Some(u32::from_be_bytes(b.try_into().ok()?));
        let old = int(take(4)?)?;
        let new = int(take(4)?)?;
        let count = int(take(4)?)?;
        let untouched = take(HASH)?;
        let mut pages = BTreeMap::new();
        for _ in 0..count {
            let p = int(take(4)?)?;
            let was = if p < old {
                Some(take(PAGE_SIZE)?)
            } else {
                None
            };
            let is = if p < new { Some(take(HASHES)?) } else { None };
            pages.insert(p, (was, is));
        }
        rest.is_empty().then_some(Self {
            old: old as usize,
            new: new as usize,
            untouched,
            pages,
        })
    }

    pub(crate) fn state(&self, file: &[u8]) -> State {
        let n = page_count(file);
        // Pages below are in the file before and after the commit.
        let both = self.old.min(self.new);
        let (mut is_old, mut is_new) = (n == self.old, n == self.new);
        let mut h = SEED;
        for p in 0..n.max(self.old) as u32 {
            let kept = (p as usize) < both;
            match (self.pages.get(&p), page(file, p)) {
                (None, Some(now)) if kept => h = hash(h, now),
                (Some(_), None) if !kept => {}
                (Some((was, is)), Some(now)) => {
                    for (i, s) in now.chunks(SECTOR).enumerate() {
                        let old = was.is_some_and(|w| w[i * SECTOR..][..SECTOR] == *s);
                        let new = is
                            .is_some_and(|h| h[i * HASH..][..HASH] == hash(SEED, s).to_be_bytes());
                        if !old && !new && (kept || s.iter().any(|b| *b != 0)) {
                            return State::Foreign;
                        }
                        is_old &= old;
                        is_new &= new;
                    }
                }
                _ => return State::Foreign,
            }
        }
        if h.to_be_bytes() != *self.untouched {
            State::Foreign
        } else if is_old || is_new {
            State::Whole
        } else {
            State::Torn
        }
    }

    /// Writes the state before the commit, page 0 last.
    pub(crate) fn put_back(&self, io: &mut impl PageIo) -> io::Result<()> {
        // First: it frees the space a growing commit took.
        io.set_page_count(self.old)?;
        let old = |(p, (was, _)): (&u32, &Saved<'a>)| Some((*p, (*was)?));
        for (p, was) in self.pages.iter().filter_map(old).filter(|(p, _)| *p != 0) {
            io.write_page(p, was)?;
        }
        io.sync()?;
        if let Some((_, was)) = self.pages.iter().next().and_then(old) {
            io.write_page(0, was)?;
        }
        io.sync()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::MemIo;

    /// Pages whose every sector differs, also between two `seed`s.
    fn image(pages: usize, seed: u8) -> Vec<u8> {
        (0..pages * PAGE_SIZE)
            .map(|i| (i / SECTOR % 251) as u8 ^ seed ^ (i % 7) as u8)
            .collect()
    }

    /// `old` with the pages in `written` (and all new ones) from another image.
    fn after(old: &[u8], pages: usize, written: &[u32]) -> Vec<u8> {
        let (mut new, other) = (old.to_vec(), image(pages, 0x80));
        new.resize(pages * PAGE_SIZE, 0);
        for &p in written {
            let o = p as usize * PAGE_SIZE;
            new[o..o + PAGE_SIZE].copy_from_slice(&other[o..o + PAGE_SIZE]);
        }
        new
    }

    const SHAPES: [(usize, usize, &[u32]); 3] = [
        (9, 9, &[0, 2, 5]),
        (6, 9, &[0, 1, 4, 6, 7, 8]),
        (9, 6, &[0, 3]),
    ];

    /// Sectors reach a disk in any order between two syncs: whatever part
    /// of a commit did, the old state comes back, also after a rollback
    /// that was itself cut anywhere.
    #[test]
    fn any_part_of_a_commit_is_undone() {
        let mut seed = 1u32;
        let mut rnd = move || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed as usize
        };
        for (a, b, written) in SHAPES {
            let old = image(a, 0);
            let new = after(&old, b, written);
            let raw = encode(&old, &new, written);
            let j = Journal::parse(&raw).unwrap();
            assert_eq!(j.state(&old), State::Whole);
            assert_eq!(j.state(&new), State::Whole);
            for _ in 0..300 {
                let n = a.min(b) + rnd() % (a.abs_diff(b) + 1);
                let mix = |rnd: &mut dyn FnMut() -> usize| -> Vec<u8> {
                    let mut f = vec![0; n * PAGE_SIZE];
                    for (i, s) in f.chunks_mut(SECTOR).enumerate() {
                        let from = if rnd().is_multiple_of(2) { &old } else { &new };
                        if let Some(b) = from.get(i * SECTOR..(i + 1) * SECTOR) {
                            s.copy_from_slice(b);
                        }
                    }
                    f
                };
                let torn = mix(&mut rnd);
                assert_eq!(j.state(&torn), State::Torn);
                let mut io = MemIo::new(torn);
                j.put_back(&mut io).unwrap();
                assert!(io.bytes == old);
            }
        }
    }

    /// Another file, one changed since, a cut or altered journal: refused.
    #[test]
    fn only_its_own_file() {
        for (a, b, written) in SHAPES {
            let old = image(a, 0);
            let new = after(&old, b, written);
            let raw = encode(&old, &new, written);
            let j = Journal::parse(&raw).unwrap();
            for whole in [&old, &new] {
                for s in 0..whole.len() / SECTOR {
                    let mut f = whole.clone();
                    f[s * SECTOR + 9] ^= 1;
                    assert_eq!(j.state(&f), State::Foreign, "sector {s}");
                }
                let mut longer = whole.clone();
                longer.resize(a.max(b) * PAGE_SIZE + PAGE_SIZE, 0);
                assert_eq!(j.state(&longer), State::Foreign);
                assert_eq!(
                    j.state(&whole[..(a.min(b) - 1) * PAGE_SIZE]),
                    State::Foreign
                );
            }
            assert_eq!(j.state(&[]), State::Foreign);
            for cut in (0..raw.len()).step_by(97) {
                assert!(Journal::parse(&raw[..cut]).is_none());
                let mut bad = raw.clone();
                bad[cut] ^= 1;
                assert!(Journal::parse(&bad).is_none());
            }
        }
    }
}
