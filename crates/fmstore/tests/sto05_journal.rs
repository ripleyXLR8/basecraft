//! A commit cut anywhere, on real files: the next opening gives the state
//! before the commit or the one after it, byte for byte. The cuts are
//! simulated (writes that stop); they say nothing of what a disk does when
//! the power goes.
#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

use fmstore::header::PAGE_SIZE;
use fmstore::pages::{Page, ROOT_PAGE};
use fmstore::record::Record;
use fmstore::records::{
    WriteWith, create_record_with, delete_record, record_ids, update_record_with,
};
use fmstore::session::{FileIo, PageIo, Session, journal_path, read_path, repair_path};
use fmstore::update::Layout;

const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../fmp12/tests/fixtures/charts.fmp12"
);

/// The real file, whose writes stop after `left` of them; `part` in eight
/// of the next one is still written.
struct Cut {
    io: FileIo,
    path: PathBuf,
    left: usize,
    part: usize,
}

impl Cut {
    /// `Some(part)` for the write to cut; `None` for one to do.
    fn next(&mut self) -> Option<usize> {
        if self.left > 0 {
            self.left -= 1;
            return None;
        }
        Some(std::mem::take(&mut self.part))
    }
}

fn ended<T>() -> io::Result<T> {
    Err(io::Error::other("process ended"))
}

impl PageIo for Cut {
    fn read_all(&mut self) -> io::Result<Vec<u8>> {
        self.io.read_all()
    }
    fn write_page(&mut self, number: u32, page: &[u8]) -> io::Result<()> {
        let Some(part) = self.next() else {
            return self.io.write_page(number, page);
        };
        if part > 0 {
            let at = number as usize * PAGE_SIZE;
            let mut now = self.io.read_all()?;
            now.resize(now.len().max(at + PAGE_SIZE), 0);
            let n = PAGE_SIZE * part / 8;
            now[at..at + n].copy_from_slice(&page[..n]);
            self.io.write_page(number, &now[at..at + PAGE_SIZE])?;
        }
        ended()
    }
    fn set_page_count(&mut self, pages: usize) -> io::Result<()> {
        match self.next() {
            None => self.io.set_page_count(pages),
            Some(_) => ended(),
        }
    }
    fn sync(&mut self) -> io::Result<()> {
        Ok(())
    }
    fn write_journal(&mut self, journal: &[u8]) -> io::Result<()> {
        let Some(part) = self.next() else {
            return self.io.write_journal(journal);
        };
        if part > 0 {
            std::fs::write(
                journal_path(&self.path),
                &journal[..journal.len() * part / 8],
            )?;
        }
        ended()
    }
    fn remove_journal(&mut self) -> io::Result<()> {
        match self.next() {
            None => self.io.remove_journal(),
            Some(_) => ended(),
        }
    }
}

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("fmstore-journal-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn open(path: &Path, left: usize, part: usize) -> Session<Cut> {
    Session::open(Cut {
        io: FileIo::open(path).unwrap(),
        path: path.to_path_buf(),
        left,
        part,
    })
    .unwrap()
}

fn rec(field: u16, v: &str) -> Record {
    let mut r = Record::default();
    r.fields.insert(field, BTreeMap::from([(1, v.to_string())]));
    r
}

const W: WriteWith = WriteWith {
    info: None,
    auto: None,
    drop_weighted: false,
};

type Edit = Box<dyn Fn(&mut Vec<u8>)>;

fn create(table: u32, field: u16, n: usize, len: usize) -> Edit {
    Box::new(move |f| {
        for i in 0..n {
            let v = format!("{i:04}{}", "x".repeat(len));
            create_record_with(f, table, &rec(field, &v), W, Layout::default()).unwrap();
        }
    })
}

fn update(table: u32, id: u32, field: u16, len: usize) -> Edit {
    Box::new(move |f| {
        let r = rec(field, &"Z".repeat(len));
        update_record_with(f, table, id, &r, W, Layout::default()).unwrap();
    })
}

/// `edit` committed on `f` through a session left open, or closed.
fn commit(f: &[u8], edit: &Edit, close: bool) -> Vec<u8> {
    let mut s = Session::open(fmstore::session::MemIo::new(f.to_vec())).unwrap();
    s.commit(|f| {
        edit(f);
        Ok::<_, ()>(())
    })
    .unwrap();
    if close {
        s.close().unwrap().bytes
    } else {
        s.abandon().bytes
    }
}

fn levels(f: &[u8]) -> u16 {
    Page::at(f, ROOT_PAGE).unwrap().kind()
}

/// Every cut of every shape of commit, the first of its session (which
/// also sets the flag) and a later one.
#[test]
fn a_cut_commit_is_whole_at_the_next_opening() {
    let f = std::fs::read(FIXTURE).unwrap();
    let (table, field) = target(&f);
    let base = commit(&f, &create(table, field, 150, 300), true);
    let ids = record_ids(&base, table).unwrap();
    // A file one commit away from another index level.
    let add = create(table, field, 2, 40_000);
    let mut full = base.clone();
    let deeper = loop {
        let next = commit(&full, &add, true);
        if levels(&next) > levels(&full) {
            break full;
        }
        full = next;
    };
    let some = ids[10..50].to_vec();
    let shrink: Edit = Box::new(move |f| {
        for &id in &some {
            delete_record(f, table, id, Layout::default()).unwrap();
        }
    });
    let mid = ids[ids.len() / 2];
    let shapes: [(&str, &[u8], Edit); 5] = [
        ("same size", &base, update(table, mid, field, 304)),
        ("split", &base, update(table, mid, field, 3000)),
        ("grow", &base, create(table, field, 1, 6000)),
        ("shrink", &base, shrink),
        ("index level", &deeper, add),
    ];
    let dir = temp("cuts");
    let path = dir.join("cut.fmp12");
    let journal = journal_path(&path);
    let (mut cuts, mut wrong) = (0, Vec::new());
    for (name, start, edit) in &shapes {
        println!(
            "{name}: {} pages, {cuts} cuts so far",
            start.len() / PAGE_SIZE
        );
        let later = commit(start, &update(table, ids[0], field, 7), false);
        for old in [start.to_vec(), later] {
            let mut edited = old.clone();
            edit(&mut edited);
            let new = commit(&old, edit, false);
            assert_eq!(levels(&new) > levels(&old), *name == "index level");
            for left in 0.. {
                let mut done = false;
                for part in [0, 1, 4] {
                    let _ = std::fs::remove_file(&journal);
                    std::fs::write(&path, &old).unwrap();
                    let mut s = open(&path, left, part);
                    let r = s.commit(|f| {
                        f.clone_from(&edited);
                        Ok::<_, ()>(())
                    });
                    done = s.io().left > 0;
                    drop(s);
                    cuts += 1;
                    // As a reader (no write), then as a writer.
                    let disk = std::fs::read(&path).unwrap();
                    let read = read_path(&path).unwrap();
                    assert!(std::fs::read(&path).unwrap() == disk);
                    repair_path(&path);
                    let now = std::fs::read(&path).unwrap();
                    let whole = now == old && r.is_err() || now == new;
                    if !whole || read != now || Session::open_path(&path).is_err() {
                        wrong.push(format!("{name}, {left} writes and {part}/8"));
                    }
                }
                if done {
                    break;
                }
            }
        }
    }
    println!("{cuts} cuts");
    assert!(cuts > 200, "{cuts}");
    assert!(
        wrong.is_empty(),
        "{} of {cuts} cuts give neither state: {wrong:#?}",
        wrong.len()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A table and a field of the fixture that take a text value.
fn target(f: &[u8]) -> (u32, u16) {
    let tables = fmstore::tables::read_catalog(f, &fmstore::tables::TABLES).unwrap();
    for t in tables.list() {
        for fd in fmstore::fields::read_fields(f, t.id).unwrap().list() {
            let field = fd.id as u16;
            let r = rec(field, "x");
            if create_record_with(&mut f.to_vec(), t.id, &r, W, Layout::default()).is_ok() {
                return (t.id, field);
            }
        }
    }
    panic!("no writable field in the fixture");
}

/// The journal left by a cut commit is used only when it can be, and only
/// on its file; without one the commit does not start.
#[test]
fn journal_and_its_surroundings() {
    let f = std::fs::read(FIXTURE).unwrap();
    let (table, field) = target(&f);
    let old = commit(&f, &create(table, field, 60, 300), true);
    let edit = create(table, field, 3, 3000);
    let dir = temp("around");
    let path = dir.join("db.fmp12");
    std::fs::write(&path, &old).unwrap();
    let go = |s: &mut Session<Cut>| {
        s.commit(|f| {
            edit(f);
            Ok::<_, ()>(())
        })
    };
    // Journal, flag, two more pages.
    let mut s = open(&path, 4, 0);
    assert!(go(&mut s).is_err());
    let journal = journal_path(&path);
    // The program that commits still holds the file: another one reads the
    // old state and touches neither file.
    let torn = std::fs::read(&path).unwrap();
    let kept = std::fs::read(&journal).unwrap();
    repair_path(&path);
    assert!(read_path(&path).unwrap() == old);
    assert!(std::fs::read(&path).unwrap() == torn && journal.exists());
    drop(s);

    // A read-only file is read whole, and not written.
    let mut perm = std::fs::metadata(&path).unwrap().permissions();
    perm.set_readonly(true);
    std::fs::set_permissions(&path, perm.clone()).unwrap();
    assert!(read_path(&path).unwrap() == old);
    if cfg!(windows) {
        repair_path(&path);
        assert!(std::fs::read(&path).unwrap() == torn);
    }
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    std::fs::set_permissions(&path, perm).unwrap();

    // Another file in its place, the cut one changed by another program
    // (one byte of an untouched or a new page), or a damaged journal.
    let mut flipped = torn.clone();
    flipped[2 * PAGE_SIZE + 3000] ^= 1;
    let mut longer = torn.clone();
    longer.extend([7; PAGE_SIZE]);
    let mut closed = torn.clone();
    closed[0x800..0x80A].copy_from_slice(&[0xAC, 0, 0, 0, 0, 0, 0, 9, 9, 9]);
    for other in [&f, &flipped, &longer, &closed] {
        std::fs::write(&path, other).unwrap();
        repair_path(&path);
        assert!(read_path(&path).unwrap() == **other);
        assert!(std::fs::read(&path).unwrap() == **other);
        assert!(std::fs::read(&journal).unwrap() == kept);
    }
    std::fs::write(&path, &torn).unwrap();
    for bad in [&kept[..kept.len() - 1], &kept[..40], &[]] {
        std::fs::write(&journal, bad).unwrap();
        repair_path(&path);
        assert!(std::fs::read(&path).unwrap() == torn);
    }

    // Copied together under another name, they are repaired there.
    let moved = dir.join("moved.fmp12");
    std::fs::write(&moved, &torn).unwrap();
    std::fs::write(journal_path(&moved), &kept).unwrap();
    drop(Session::open_path(&moved).unwrap());
    assert!(std::fs::read(&moved).unwrap() == old);
    assert!(!journal_path(&moved).exists());

    // No journal can be written: the commit does not start.
    std::fs::write(&path, &old).unwrap();
    std::fs::remove_file(&journal).unwrap();
    let mut s = Session::open_path(&path).unwrap();
    std::fs::create_dir(&journal).unwrap();
    let r = s.commit(|f| {
        edit(f);
        Ok::<_, ()>(())
    });
    assert!(format!("{:?}", r.unwrap_err()).contains("basecraft-journal"));
    assert!(std::fs::read(&path).unwrap() == old);
    // The session goes on once it can.
    std::fs::remove_dir(&journal).unwrap();
    s.commit(|f| {
        edit(f);
        Ok::<_, ()>(())
    })
    .unwrap();
    assert!(!journal.exists());
    drop(s);
    let _ = std::fs::remove_dir_all(&dir);
}
