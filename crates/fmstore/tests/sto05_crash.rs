//! STO-05 §2.4–2.5 on a copy of a repo fixture (`charts.fmp12`) filled
//! with records: a crash after a commit (the spec's case), and a crash in
//! the middle of a commit (torn writes, not in the spec: measured, not
//! specified). Run with `--nocapture` to see the measurements, and with
//! `STO05_DETAIL=1` to see which records a silently wrong file damages.
#![allow(clippy::panic)]

use std::collections::BTreeMap;
use std::io;

use fmstore::header::{Header, max_page_stamp};
use fmstore::pages::page_count;
use fmstore::record::{Record, read_record};
use fmstore::records::{
    WriteWith, create_record_with, delete_record, record_ids, record_path, update_record_with,
};
use fmstore::recover::{self, LogTime};
use fmstore::runtime::RealFs;
use fmstore::session::{MemIo, PageIo, Session, recover_at_open};
use fmstore::tables::{TABLES, read_catalog};
use fmstore::tree::scan_items;
use fmstore::update::Layout;

const PAGE: usize = 4096;
const FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../fmp12/tests/fixtures/charts.fmp12"
);
const AT: LogTime = LogTime {
    year: 2026,
    month: 12,
    day: 6,
    hour: 12,
    minute: 0,
    second: 0,
    millis: 0,
    offset_minutes: 60,
};

fn ok<T, E: std::fmt::Debug>(r: Result<T, E>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("unexpected error: {e:?}"),
    }
}

fn flag(f: &[u8]) -> u8 {
    f[0x800]
}

fn counter(f: &[u8]) -> u128 {
    ok(Header::parse(f)).counter()
}

fn rec(field: u16, v: &str) -> Record {
    let mut r = Record::default();
    r.fields.insert(field, BTreeMap::from([(1, v.to_string())]));
    r
}

/// A table and a field of the fixture that take a text value.
fn target(f: &[u8]) -> (u32, u16) {
    let tables = ok(read_catalog(f, &TABLES));
    for t in tables.list() {
        let fields = ok(fmstore::fields::read_fields(f, t.id));
        for fd in fields.list() {
            let mut probe = f.to_vec();
            let Ok(field) = u16::try_from(fd.id) else {
                continue;
            };
            if create_record_with(
                &mut probe,
                t.id,
                &rec(field, "x"),
                WriteWith::default(),
                Layout::default(),
            )
            .is_ok()
            {
                return (t.id, field);
            }
        }
    }
    panic!("no writable field in the fixture");
}

/// The fixture with 150 records of 300-character text, closed cleanly
/// through a session: several pages of records.
fn base() -> (Vec<u8>, u32, u16) {
    let f = ok(std::fs::read(FIXTURE));
    let (table, field) = target(&f);
    let mut s = ok(Session::open(MemIo::new(f)));
    ok(s.commit(|f| {
        for i in 0..150u32 {
            let v = format!("{i:04}{}", "abcdefghij".repeat(30));
            create_record_with(
                f,
                table,
                &rec(field, &v),
                WriteWith::default(),
                Layout::default(),
            )?;
        }
        Ok::<_, fmstore::records::RecordError>(())
    }));
    let io = ok(s.close());
    assert_eq!(flag(&io.bytes), 0xAC);
    (io.bytes, table, field)
}

fn value(f: &[u8], table: u32, field: u16, id: u32) -> Option<String> {
    let path = record_path(table, id)?;
    let r = read_record(f, &path).ok()?;
    r.fields.get(&field)?.get(&1).cloned()
}

/// §2.4: a commit through a session, the process ends (the session is
/// dropped unclosed), the file is reopened, recovered and closed.
#[test]
fn crash_after_commit() {
    let (b, table, field) = base();
    let dir = std::env::temp_dir().join(format!("fmstore-sto05-crash-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ok(std::fs::create_dir_all(&dir));
    let path = dir.join("crash.fmp12");
    ok(std::fs::write(&path, &b));
    let ids = ok(record_ids(&b, table));
    let id = ids[ids.len() / 2];

    let mut s = ok(Session::open_path(&path));
    ok(s.commit(|f| {
        update_record_with(
            f,
            table,
            id,
            &rec(field, "edit2"),
            WriteWith::default(),
            Layout::default(),
        )
    }));
    drop(s); // the process ends: no close
    let c1 = ok(std::fs::read(&path));
    assert_eq!(flag(&c1), 0, "left with flag 00");
    assert!(
        counter(&c1) < u128::from(max_page_stamp(&c1)),
        "old counter"
    );

    // Reopening: check, log, nothing written to the database.
    let r = recover_at_open(&mut RealFs, &path, &c1, AT);
    let r = r.unwrap_or_else(|| panic!("no recovery on flag 00"));
    let blocks = page_count(&c1) - 1;
    assert!(r.ok(), "{:?}", r.before);
    assert_eq!((r.blocks, r.max_stamp), (blocks, max_page_stamp(&c1)));
    let log = ok(std::fs::read_to_string(recover::log_path(&path)));
    let name = "crash.fmp12";
    let want = format!(
        "\u{FEFF}Horodatage\tNomFichier\tErreur\tMessage\r\n\
         {AT}\t{name}\t0\t*** Contrôle de cohérence démarré sur un fichier incorrectement fermé, {blocks} bloc(s) à contrôler au total\r\n\
         {AT}\t{name}\t0\tRéinitialiser numéro de séquence de bloc maximum à {}\r\n\
         {AT}\t{name}\t0\t*** Contrôle de cohérence terminé, {blocks} bloc(s) contrôlé(s)\r\n",
        max_page_stamp(&c1)
    );
    assert_eq!(log, want);
    let s = ok(Session::open_path(&path));
    assert_eq!(s.counter(), u128::from(max_page_stamp(&c1)));
    assert_eq!(ok(std::fs::read(&path)), c1, "the check writes nothing");
    assert_eq!(value(s.image(), table, field, id).as_deref(), Some("edit2"));

    // The next clean close: counter ≥ every stamp, flag AC.
    drop(ok(s.close()));
    let c4 = ok(std::fs::read(&path));
    assert_eq!(flag(&c4), 0xAC);
    assert!(counter(&c4) >= u128::from(max_page_stamp(&c4)));
    assert!(recover::check(&c4).ok());
    assert_eq!(value(&c4, table, field, id).as_deref(), Some("edit2"));
    assert!(recover_at_open(&mut RealFs, &path, &c4, AT).is_none());

    // A folder where the log cannot be created: the check runs, no log.
    struct NoCreate;
    impl fmstore::runtime::FileSystem for NoCreate {
        fn is_file(&self, _: &std::path::Path) -> bool {
            false
        }
    }
    let ro = dir.join("ro.fmp12");
    ok(std::fs::write(&ro, &c1));
    let _ = std::fs::remove_file(recover::log_path(&path));
    assert!(recover_at_open(&mut NoCreate, &ro, &c1, AT).is_some());
    assert!(!recover::log_path(&ro).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A file that stops taking writes after `left` page writes or cuts: the process
/// ended in the middle of a commit. With `part`, the next page is written
/// partly (its first `part` bytes, a torn sector run) before the end.
struct Torn {
    io: MemIo,
    left: usize,
    part: usize,
}

impl PageIo for Torn {
    fn read_all(&mut self) -> io::Result<Vec<u8>> {
        self.io.read_all()
    }
    fn write_page(&mut self, number: u32, page: &[u8]) -> io::Result<()> {
        if self.left == 0 {
            if self.part > 0 {
                let o = number as usize * PAGE;
                if self.io.bytes.len() < o + PAGE {
                    self.io.bytes.resize(o + PAGE, 0);
                }
                self.io.bytes[o..o + self.part].copy_from_slice(&page[..self.part]);
                self.part = 0;
            }
            return Err(io::Error::other("process ended"));
        }
        self.left -= 1;
        self.io.write_page(number, page)
    }
    fn set_page_count(&mut self, pages: usize) -> io::Result<()> {
        if self.left == 0 {
            return Err(io::Error::other("process ended"));
        }
        self.left -= 1;
        self.io.set_page_count(pages)
    }
    fn sync(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// What a torn file gives when reopened.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
struct Outcome {
    opens: bool,
    check_ok: bool,
    readable: bool,
    is_old: bool,
    is_new: bool,
}

impl Outcome {
    /// The check passes but the data is neither state.
    fn silent(&self) -> bool {
        self.opens && self.check_ok && !self.is_old && !self.is_new
    }
}

type Items = Option<Vec<fmstore::tree::Item>>;

/// `old` and `new`: the items of the states before and after the commit.
fn outcome(torn: &[u8], old: &Items, new: &Items) -> Outcome {
    // Opening runs the check on a flag-00 file (§2.4).
    let s = Session::open(MemIo::new(torn.to_vec()));
    let opens = s.is_ok();
    let check_ok = s.is_ok_and(|s| {
        s.recovery()
            .map_or_else(|| recover::check(torn).ok(), |r| r.ok())
    });
    let items: Items = scan_items(torn).ok();
    Outcome {
        opens,
        check_ok,
        readable: items.is_some(),
        is_old: items.is_some() && &items == old,
        is_new: items.is_some() && &items == new,
    }
}

/// How the records of a torn file differ from the old and new states.
fn describe(torn: &[u8], old: &[u8], new: &[u8], table: u32, field: u16) -> String {
    let ids = |f: &[u8]| record_ids(f, table).unwrap_or_default();
    let (t, o, n) = (ids(torn), ids(old), ids(new));
    let mut all: Vec<u32> = o.iter().chain(&n).chain(&t).copied().collect();
    all.sort_unstable();
    all.dedup();
    let (mut as_old, mut as_new, mut lost, mut other) = (0, 0, Vec::new(), Vec::new());
    for id in all {
        let v = value(torn, table, field, id);
        let (vo, vn) = (value(old, table, field, id), value(new, table, field, id));
        if v == vo && v == vn {
            continue;
        }
        match (v.is_some(), v == vo, v == vn) {
            (_, true, _) => as_old += 1,
            (_, _, true) => as_new += 1,
            (false, ..) => lost.push(id),
            _ => other.push(id),
        }
    }
    let items = |f: &[u8]| scan_items(f).map(|v| v.len()).unwrap_or(0);
    // The item paths (first three key segments) where torn differs from both.
    let set = |f: &[u8]| -> std::collections::BTreeSet<fmstore::tree::Item> {
        scan_items(f).unwrap_or_default().into_iter().collect()
    };
    let (st, so, sn) = (set(torn), set(old), set(new));
    let paths = |it: &mut dyn Iterator<Item = &fmstore::tree::Item>| {
        let mut v: Vec<String> = it
            .map(|(k, _)| {
                let p: Vec<String> = k.full.iter().take(3).map(|s| format!("{s:02X?}")).collect();
                p.join("/")
            })
            .collect();
        v.dedup();
        v.truncate(4);
        v
    };
    let odd = paths(&mut st.iter().filter(|i| !so.contains(*i) && !sn.contains(*i)));
    let from_new = paths(&mut st.iter().filter(|i| !so.contains(*i) && sn.contains(*i)));
    let gone = paths(&mut so.iter().filter(|i| !sn.contains(*i) && !st.contains(*i)));
    format!(
        "records listed old/new/torn {}/{}/{}; changed records as old {as_old}, as new {as_new}, value lost {lost:?}, other {other:?}; items old/new/torn {}/{}/{}; items in neither state under {odd:?}, new items under {from_new:?}, old items gone under {gone:?}",
        o.len(),
        n.len(),
        t.len(),
        items(old),
        items(new),
        items(torn)
    )
}

type Edit<'a> = Box<dyn Fn(&mut Vec<u8>) -> Result<(), fmstore::records::RecordError> + 'a>;

/// Crashes in the middle of a commit, after k = 0 … all page writes, and
/// with the k-th page half written. Prints a line per case.
#[test]
fn crash_mid_commit() {
    let (b, table, field) = base();
    let ids = ok(record_ids(&b, table));
    let lay = Layout::default();
    let w = WriteWith::default();
    let mid = ids[ids.len() / 2];
    // The state before the measured commit, with flag 00 already (a
    // commit was made earlier in the session) or AC (the first commit).
    let cases: Vec<(&str, Edit<'_>)> = vec![
        (
            "update one record (same size)",
            Box::new(move |f| {
                update_record_with(f, table, mid, &rec(field, &"Z".repeat(304)), w, lay)
            }),
        ),
        (
            "update one record (grows: split)",
            Box::new(move |f| {
                update_record_with(f, table, mid, &rec(field, &"Y".repeat(3000)), w, lay)
            }),
        ),
        (
            "create a record (file grows)",
            Box::new(move |f| {
                create_record_with(f, table, &rec(field, &"N".repeat(6000)), w, lay).map(|_| ())
            }),
        ),
        (
            "delete 40 records (file shrinks)",
            Box::new(|f| {
                for &id in &ids[10..50] {
                    delete_record(f, table, id, lay)?;
                }
                Ok(())
            }),
        ),
    ];
    let mut silent = 0;
    let mut total = 0;
    for (name, edit) in &cases {
        for first in [true, false] {
            // The state committed before the measured commit.
            let mut before = ok(Session::open(MemIo::new(b.clone())));
            if !first {
                ok(before.commit(|f| {
                    update_record_with(f, table, ids[0], &rec(field, "earlier"), w, lay)
                }));
            }
            let old_io = before.abandon();
            let old = old_io.bytes.clone();
            // The full commit, to count its writes and get the new state.
            let mut full = ok(Session::open(MemIo::new(old.clone())));
            ok(full.commit(|f| edit(f)));
            let new = full.io().bytes.clone();
            let edited = full.image().to_vec();
            let writes = full
                .io()
                .log
                .iter()
                .filter(|op| !matches!(op, fmstore::session::IoOp::Sync))
                .count();
            let pages_after = page_count(&new);
            let (old_items, new_items) = (scan_items(&old).ok(), scan_items(&new).ok());
            println!(
                "\n{name}, {} commit of the session: {writes} writes (pages, then any cut){}, {} → {} pages",
                if first { "first" } else { "second" },
                if first { " (page 0 flag first)" } else { "" },
                page_count(&old),
                pages_after
            );
            for k in 0..=writes {
                for part in [0, PAGE / 2] {
                    if part > 0 && k == writes {
                        continue;
                    }
                    let mut s = ok(Session::open(Torn {
                        io: MemIo::new(old.clone()),
                        left: k,
                        part,
                    }));
                    // The same edit, its result reused: the writes are the same.
                    let r = s.commit(|f| {
                        f.clone_from(&edited);
                        Ok::<_, ()>(())
                    });
                    let torn = s.abandon().io.bytes;
                    let o = outcome(&torn, &old_items, &new_items);
                    total += 1;
                    silent += usize::from(o.silent());
                    let state = match (o.is_old, o.is_new, o.readable) {
                        (true, _, _) => "old state",
                        (_, true, _) => "new state",
                        (_, _, true) => "MIXED",
                        _ => "unreadable",
                    };
                    println!(
                        "  k={k:2}{} commit={} opens={} check={} data={state}{}",
                        if part > 0 { "+½" } else { "  " },
                        if r.is_ok() { "ok " } else { "err" },
                        o.opens,
                        if o.check_ok { "ok " } else { "BAD" },
                        if o.silent() {
                            "  <- SILENTLY WRONG"
                        } else {
                            ""
                        }
                    );
                    if o.silent() && std::env::var_os("STO05_DETAIL").is_some() {
                        println!("        {}", describe(&torn, &old, &new, table, field));
                    }
                    if k == 0 && part == 0 {
                        assert!(o.is_old, "{name}: nothing written is the old state");
                    }
                    if k == writes {
                        assert!(
                            o.is_new && o.check_ok,
                            "{name}: all written is the new state"
                        );
                    }
                }
            }
        }
    }
    println!("\ntorn cases: {total}, silently wrong: {silent}");
}

/// A file whose operations fail from the `ok`-th on, `fails` times; with
/// `growth`, only those that make it longer (a full disk).
struct Failing {
    io: MemIo,
    ok: usize,
    fails: usize,
    growth: bool,
}

impl Failing {
    fn op(&mut self, grows: bool) -> io::Result<()> {
        if self.growth && !grows {
            return Ok(());
        }
        if self.ok > 0 {
            self.ok -= 1;
        } else if self.fails > 0 {
            self.fails -= 1;
            return Err(io::ErrorKind::StorageFull.into());
        }
        Ok(())
    }
}

impl PageIo for Failing {
    fn read_all(&mut self) -> io::Result<Vec<u8>> {
        self.io.read_all()
    }
    fn write_page(&mut self, number: u32, page: &[u8]) -> io::Result<()> {
        let end = (number as usize + 1) * PAGE;
        self.op(end > self.io.bytes.len())?;
        self.io.write_page(number, page)
    }
    fn set_page_count(&mut self, pages: usize) -> io::Result<()> {
        self.op(pages * PAGE > self.io.bytes.len())?;
        self.io.set_page_count(pages)
    }
    fn sync(&mut self) -> io::Result<()> {
        self.op(false)?;
        self.io.sync()
    }
}

/// A commit that fails at any of its writes puts the file back byte for
/// byte, and the session goes on; when it cannot, the file is left as after
/// a crash and never marked cleanly closed.
#[test]
fn failed_commit_keeps_the_old_file() {
    let (b, table, field) = base();
    let (lay, w) = (Layout::default(), WriteWith::default());
    let ids = ok(record_ids(&b, table));
    let grow: Edit<'_> = Box::new(|f| {
        create_record_with(f, table, &rec(field, &"N".repeat(9000)), w, lay).map(|_| ())
    });
    let shrink: Edit<'_> = Box::new(|f| {
        ids[10..80]
            .iter()
            .try_for_each(|&id| delete_record(f, table, id, lay))
    });
    let old_items = scan_items(&b).ok();
    for (name, edit) in [("grow", &grow), ("shrink", &shrink)] {
        let mut full = ok(Session::open(MemIo::new(b.clone())));
        ok(full.commit(|f| edit(f)));
        let edited = full.image().to_vec();
        assert_ne!(edited.len(), b.len(), "{name}");
        let ops = full.io().log.len();
        for growth in [false, true] {
            for (k, fails) in (0..ops).flat_map(|k| [(k, 1), (k, usize::MAX)]) {
                let mut s = ok(Session::open(Failing {
                    io: MemIo::new(b.clone()),
                    ok: k,
                    fails,
                    growth,
                }));
                let commit = |s: &mut Session<Failing>| {
                    s.commit(|f| {
                        f.clone_from(&edited);
                        Ok::<_, ()>(())
                    })
                };
                let r = commit(&mut s);
                if growth && r.is_ok() {
                    continue; // fewer pages added than k
                }
                assert!(r.is_err(), "{name} {k}");
                if fails == 1 || growth {
                    assert!(s.io().io.bytes == b, "{name} {k} {growth}: not put back");
                    assert!(s.image() == b && s.counter() == counter(&b));
                }
                if fails == 1 {
                    ok(commit(&mut s));
                    let end = ok(s.close()).io.bytes;
                    assert_eq!(flag(&end), 0xAC);
                    assert!(recover::check(&end).ok());
                } else if !growth {
                    let now = s.io().io.bytes.clone();
                    assert!(commit(&mut s).is_err());
                    if let Ok(io) = s.close() {
                        assert!(io.io.bytes == now, "{name} {k}: closed as clean");
                    }
                    // Nothing written yet, or flagged as not closed.
                    assert!(now == b || flag(&now) == 0, "{name} {k}");
                }
            }
        }
        // The process ends while the new pages are written: the old content.
        let added = page_count(&edited).saturating_sub(page_count(&b));
        for k in 0..=added {
            let mut s = ok(Session::open(Torn {
                io: MemIo::new(b.clone()),
                left: k + 1,
                part: 0,
            }));
            let r = s.commit(|f| {
                f.clone_from(&edited);
                Ok::<_, ()>(())
            });
            assert!(r.is_err());
            if name == "grow" {
                let o = outcome(&s.abandon().io.bytes, &old_items, &None);
                assert!(o.is_old && o.check_ok, "{k}: {o:?}");
            }
        }
    }
}

/// While a session holds the file no other one opens it, and a whole-file
/// write leaves no partial file and refuses a read-only target.
#[test]
fn files_on_disk() {
    use fmstore::session::{content_mark, same_file, write_atomic};
    let dir = std::env::temp_dir().join(format!("fmstore-sto05-disk-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    ok(std::fs::create_dir_all(&dir));
    let path = dir.join("One.fmp12");
    let (b, ..) = base();
    ok(write_atomic(&path, &b));
    let s = ok(Session::open_path(&path));
    assert!(Session::open_path(&path).is_err(), "opened twice");
    assert_eq!(ok(std::fs::read(&path)), b, "readable while open");
    drop(s);
    assert!(Session::open_path(&path).is_ok());

    assert!(same_file(&path, &dir.join(".").join("One.fmp12")));
    #[cfg(windows)]
    assert!(same_file(&path, &dir.join("ONE.fmp12")));
    assert!(!same_file(&path, &dir.join("Two.fmp12")));

    // Through a link: the file it names is replaced, with its mode.
    #[cfg(unix)]
    {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let link = dir.join("Link.fmp12");
        ok(symlink(&path, &link));
        ok(std::fs::set_permissions(
            &path,
            PermissionsExt::from_mode(0o600),
        ));
        ok(write_atomic(&link, b"new"));
        assert!(ok(std::fs::symlink_metadata(&link)).is_symlink());
        assert_eq!(ok(std::fs::read(&path)), b"new");
        let mode = ok(std::fs::metadata(&path)).permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
        ok(write_atomic(&path, &b));
    }

    let mut other = b.clone();
    other[0x801] ^= 1; // page 0 only
    assert_eq!(content_mark(&other), content_mark(&b));
    other[3 * PAGE + 16] ^= 1;
    assert_ne!(content_mark(&other), content_mark(&b));

    // The temporary file cannot be made: the target keeps its bytes.
    let tmp = dir.join("One.fmp12.basecraft-tmp");
    ok(std::fs::create_dir(&tmp));
    assert!(write_atomic(&path, b"new").is_err());
    assert_eq!(ok(std::fs::read(&path)), b);
    ok(std::fs::remove_dir(&tmp));
    // Nor an external container's file: a partial one would count as saved.
    let mut disk = fmstore::containers::DirDisk(dir.clone());
    use fmstore::containers::Disk;
    let tmp = dir.join("f/pic.png.basecraft-tmp");
    ok(std::fs::create_dir_all(&tmp));
    assert!(disk.write("f/pic.png", b"data").is_err());
    assert!(!dir.join("f/pic.png").exists());
    ok(std::fs::remove_dir(&tmp));
    ok(disk.write("f/pic.png", b"data"));
    let mut perm = ok(std::fs::metadata(&path)).permissions();
    perm.set_readonly(true);
    ok(std::fs::set_permissions(&path, perm.clone()));
    assert!(write_atomic(&path, b"new").is_err());
    assert_eq!(ok(std::fs::read(&path)), b);
    #[allow(clippy::permissions_set_readonly_false)]
    perm.set_readonly(false);
    ok(std::fs::set_permissions(&path, perm));
    let _ = std::fs::remove_dir_all(&dir);
}
