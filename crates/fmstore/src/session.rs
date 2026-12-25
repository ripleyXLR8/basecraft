//! STO-05 v1.1: consistent writing to an open file (§2.5).
//!
//! A [`Session`] is one opening of a file, over a [`PageIo`] (a real file,
//! [`FileIo`], or memory, [`MemIo`]):
//! - [`Session::open`] reads the file and writes nothing (§2.1). A file
//!   left with flag `00` is checked (every page but page 0, [`Recovery`],
//!   §2.4.2): the counter restarts from the largest page stamp, in memory
//!   only, and a [`Recovery`] gives the lines FileMaker puts in
//!   `Recuperer.log`; [`recover_at_open`] appends them next to the file.
//!   A damaged file is refused ([`SessionError::Damaged`]);
//! - [`Session::commit`] runs an edit on a copy of the file (any of the
//!   crate's whole-file functions: [`crate::update::put`], the record and
//!   schema writers …) and writes at once, in place, only the pages whose
//!   bytes changed, each with a new stamp above every stamp used so far,
//!   in ascending key order (§2.2). Before the session's first write the
//!   flag at 0x800 becomes `00`; page 0 is not touched otherwise, and the
//!   header counter is not updated. An edit that fails writes nothing;
//! - [`Session::close_with`] writes the session data (a hook, 🔸 §2.3),
//!   restamps its pages with old stamp + (new counter − old counter), then
//!   writes page 0 last: counter = the largest stamp, flag `AC`. A
//!   session on a cleanly closed file that wrote nothing writes nothing
//!   (v1.1 §2.4.2, T08); a file opened with flag `00` gets its clean
//!   close (§2.4, T09, T13).
//!
//! No other file stays next to the database during a session (§2.3);
//! `Recuperer.log` only by [`recover_at_open`], at an unclean opening.
//! FileMaker has no journal (§2.4.1); here [`FileIo`] keeps one next to the
//! file, only while a commit writes: a commit cut anywhere is undone by the
//! next [`Session::open_path`], [`repair_path`] or [`read_path`]. Choices
//! where the spec is silent are marked "spec silent".

use std::collections::BTreeSet;
use std::fmt;
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::header::{
    FLAG_DIRTY, FLAG_OFFSET, Header, HeaderError, PAGE_SIZE, PAGE_STAMP_OFFSET, max_page_stamp,
};
use crate::journal::{self, Journal, State};
use crate::pages::{Page, ROOT_PAGE, chain, page_count};
use crate::recover::{self, LogLine, LogTime};
use crate::runtime::FileSystem;

/// Page-level access to the stored file.
pub trait PageIo {
    /// The whole file.
    fn read_all(&mut self) -> io::Result<Vec<u8>>;
    /// Writes one 4096-byte page at `number × 4096`, growing the file if
    /// needed.
    fn write_page(&mut self, number: u32, page: &[u8]) -> io::Result<()>;
    /// Cuts the file to `pages` pages.
    fn set_page_count(&mut self, pages: usize) -> io::Result<()>;
    /// Makes the writes so far durable.
    fn sync(&mut self) -> io::Result<()>;
    /// Keeps `journal` apart from the file, durably, before the first write
    /// of a commit. By default (a file in memory) there is nothing to keep.
    fn write_journal(&mut self, _journal: &[u8]) -> io::Result<()> {
        Ok(())
    }
    /// Drops it: the commit is durable, or undone.
    fn remove_journal(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// A database file on disk, opened read-write.
pub struct FileIo {
    file: File,
    journal: PathBuf,
}

impl FileIo {
    /// While it is open no other program can write, replace or rename the
    /// file (Windows: shared for reading only; Unix: an advisory lock),
    /// and a file another program holds that way is refused: two sessions
    /// writing their own pages would mix two trees. A commit cut by a crash
    /// is undone first; an error there leaves the journal for next time.
    pub fn open(path: impl AsRef<Path>) -> io::Result<Self> {
        let path = path.as_ref();
        let mut o = OpenOptions::new();
        o.read(true).write(true);
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut o, 1); // FILE_SHARE_READ
        let f = o.open(path)?;
        #[cfg(unix)]
        if let Err(std::fs::TryLockError::WouldBlock) = f.try_lock() {
            return Err(io::ErrorKind::ResourceBusy.into());
        }
        let mut io = Self {
            file: f,
            journal: journal_path(path),
        };
        if let Some(raw) = read_journal(&io.journal)?
            && let Some(j) = Journal::parse(&raw)
        {
            let state = j.state(&io.read_all()?);
            if state == State::Torn {
                j.put_back(&mut io)?;
            }
            if state != State::Foreign {
                let _ = io.remove_journal();
            }
        }
        Ok(io)
    }

    /// Whether `path` still names this open file: on Unix another file may
    /// have been renamed over it (Windows refuses that).
    pub fn is_at(&self, path: &Path) -> bool {
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt;
            let id = |m: &std::fs::Metadata| (m.dev(), m.ino());
            matches!((self.file.metadata(), std::fs::metadata(path)),
                (Ok(a), Ok(b)) if id(&a) == id(&b))
        }
        #[cfg(not(unix))]
        path.exists()
    }
}

/// The journal of the file at `path`: next to the file a link names.
pub fn journal_path(path: &Path) -> PathBuf {
    let real = std::fs::canonicalize(path);
    let mut p = real.as_deref().unwrap_or(path).as_os_str().to_owned();
    p.push(".basecraft-journal");
    p.into()
}

/// `None` when there is none; one that cannot be read is an error, since
/// the file may be cut in the middle of a commit.
fn read_journal(path: &Path) -> io::Result<Option<Vec<u8>>> {
    match std::fs::read(path) {
        Ok(b) => Ok(Some(b)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(at_path(path, &e)),
    }
}

/// `e` with the file it is about, when that is not the database.
fn at_path(path: &Path, e: &io::Error) -> io::Error {
    io::Error::new(e.kind(), format!("{}: {e}", path.display()))
}

/// Undoes on disk a commit of the file at `path` cut by a crash. Does
/// nothing without a journal, nor when the file cannot be written or
/// another program holds it (perhaps the one committing): [`read_path`]
/// still gives a whole state then.
pub fn repair_path(path: &Path) {
    if journal_path(path).exists() {
        let _ = FileIo::open(path);
    }
}

/// The content of the database file at `path`, a commit cut by a crash
/// undone in memory; writes nothing.
pub fn read_path(path: impl AsRef<Path>) -> io::Result<Vec<u8>> {
    let path = path.as_ref();
    let bytes = std::fs::read(path)?;
    if let Some(raw) = read_journal(&journal_path(path))?
        && let Some(j) = Journal::parse(&raw)
        && j.state(&bytes) == State::Torn
    {
        let mut io = MemIo::new(bytes);
        j.put_back(&mut io)?;
        return Ok(io.bytes);
    }
    Ok(bytes)
}

/// Writes `bytes` to `path` so that a failure (full disk, crash) leaves
/// either the old file or the new one, never half of it: a temporary file
/// next to it, flushed, then renamed over it (an atomic replace on Windows
/// and Unix). A link stays one: the file it names is replaced; the new file
/// keeps the old one's mode (std cannot copy a Windows access list: it
/// takes the folder's).
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    write_atomic_if(path, bytes, || Ok(()))
}

/// [`write_atomic`], given up when `check` fails just before the rename.
pub fn write_atomic_if(
    path: &Path,
    bytes: &[u8],
    check: impl FnOnce() -> io::Result<()>,
) -> io::Result<()> {
    let real = std::fs::canonicalize(path);
    let path = real.as_deref().unwrap_or(path);
    let old = std::fs::metadata(path).ok().map(|m| m.permissions());
    // A rename would replace a read-only file on Unix.
    if old.as_ref().is_some_and(|p| p.readonly()) {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".basecraft-tmp");
    let tmp = PathBuf::from(tmp);
    let r = File::create(&tmp)
        .and_then(|mut f| {
            if let Some(p) = old {
                f.set_permissions(p)?;
            }
            f.write_all(bytes)?;
            f.sync_all()
        })
        .and_then(|()| check())
        .and_then(|()| std::fs::rename(&tmp, path));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// Whether two paths name the same file (another case on Windows, a
/// relative path, a link).
pub fn same_file(a: &Path, b: &Path) -> bool {
    a == b
        || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)),
            (Ok(a), Ok(b)) if a == b)
}

/// A mark of a file's content, to see later whether another program changed
/// it: every page but page 0, which a clean close alone rewrites.
pub fn content_mark(file: &[u8]) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    file.get(PAGE_SIZE..page_count(file) * PAGE_SIZE)
        .hash(&mut h);
    h.finish()
}

impl PageIo for FileIo {
    fn read_all(&mut self) -> io::Result<Vec<u8>> {
        let mut v = Vec::new();
        self.file.seek(SeekFrom::Start(0))?;
        self.file.read_to_end(&mut v)?;
        Ok(v)
    }
    fn write_page(&mut self, number: u32, page: &[u8]) -> io::Result<()> {
        self.file
            .seek(SeekFrom::Start(u64::from(number) * PAGE_SIZE as u64))?;
        self.file.write_all(page)
    }
    fn set_page_count(&mut self, pages: usize) -> io::Result<()> {
        self.file.set_len((pages * PAGE_SIZE) as u64)
    }
    fn sync(&mut self) -> io::Result<()> {
        self.file.sync_data()
    }
    fn write_journal(&mut self, journal: &[u8]) -> io::Result<()> {
        let mode = self.file.metadata()?.permissions();
        let r = File::create(&self.journal).and_then(|mut f| {
            // It holds the file's data: no more readers than the file.
            f.set_permissions(mode)?;
            f.write_all(journal)?;
            f.sync_all()
        });
        if let Err(e) = r {
            let _ = std::fs::remove_file(&self.journal);
            return Err(at_path(&self.journal, &e));
        }
        // The name must be durable too; Windows does it with the file. Some
        // file systems refuse to sync a folder: the commit goes on.
        #[cfg(unix)]
        if let Some(d) = self.journal.parent() {
            let _ = File::open(d).and_then(|d| d.sync_all());
        }
        Ok(())
    }
    fn remove_journal(&mut self) -> io::Result<()> {
        std::fs::remove_file(&self.journal)
    }
}

/// One operation seen by a [`MemIo`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IoOp {
    Write(u32),
    SetPageCount(usize),
    Sync,
}

/// A file in memory that records every operation, for tests: the write
/// order, and a crash (drop the session, keep the bytes).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MemIo {
    pub bytes: Vec<u8>,
    pub log: Vec<IoOp>,
}

impl MemIo {
    pub fn new(bytes: Vec<u8>) -> Self {
        Self {
            bytes,
            log: Vec::new(),
        }
    }

    /// The pages written, in order.
    pub fn writes(&self) -> Vec<u32> {
        self.log
            .iter()
            .filter_map(|op| match op {
                IoOp::Write(p) => Some(*p),
                _ => None,
            })
            .collect()
    }
}

impl PageIo for MemIo {
    fn read_all(&mut self) -> io::Result<Vec<u8>> {
        Ok(self.bytes.clone())
    }
    fn write_page(&mut self, number: u32, page: &[u8]) -> io::Result<()> {
        let o = number as usize * PAGE_SIZE;
        if self.bytes.len() < o + page.len() {
            self.bytes.resize(o + page.len(), 0);
        }
        self.bytes[o..o + page.len()].copy_from_slice(page);
        self.log.push(IoOp::Write(number));
        Ok(())
    }
    fn set_page_count(&mut self, pages: usize) -> io::Result<()> {
        self.bytes.resize(pages * PAGE_SIZE, 0);
        self.log.push(IoOp::SetPageCount(pages));
        Ok(())
    }
    fn sync(&mut self) -> io::Result<()> {
        self.log.push(IoOp::Sync);
        Ok(())
    }
}

/// Why a session call failed.
#[derive(Debug)]
pub enum SessionError<E = std::convert::Infallible> {
    /// The file does not open ([`Header::open`]).
    Open(HeaderError),
    /// The edit or the session-data hook refused; nothing was written.
    Edit(E),
    /// Reading or writing the file failed.
    Io(io::Error),
    /// The check at an unclean opening found damage (§2.4.2): the file is
    /// not opened and not written.
    Damaged(Box<Recovery>),
}

impl<E: fmt::Display> fmt::Display for SessionError<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Open(e) => e.fmt(f),
            Self::Edit(e) => e.fmt(f),
            Self::Io(e) => e.fmt(f),
            Self::Damaged(_) => f.write_str(
                "the file is damaged (consistency check failed, error 805): use Recover",
            ),
        }
    }
}

impl<E: fmt::Debug + fmt::Display> std::error::Error for SessionError<E> {}

impl<E> From<io::Error> for SessionError<E> {
    fn from(e: io::Error) -> Self {
        Self::Io(e)
    }
}

/// « page 0, niveau physique L incorrect » (§2.4.2, T11).
pub const PHYSICAL_LEVEL: u16 = 8436;

/// The check run on a file opened with flag `00` (§2.4.2). Rules where
/// the spec shows only its two damages (🔸):
/// - every page 1 … N−1 gets the structure test of the consistency check
///   (8440, [`crate::recover`]), logged before the « Réinitialiser »
///   line (T10);
/// - a page 2 … N−1 whose next link (0x04) names a page past the end of
///   the file gives 8436 « page 0, niveau physique L incorrect », L its
///   kind, once per level, after the « Réinitialiser » line (T11);
/// - the reset value is the largest stamp of the pages that pass the
///   structure test (T10: one less than the file's largest, 🔸 §5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Recovery {
    /// Pages checked: every page but page 0.
    pub blocks: usize,
    /// The largest page stamp, where the counter restarts.
    pub max_stamp: u32,
    /// Error lines written before the « Réinitialiser » line.
    pub before: Vec<LogLine>,
    /// Error lines written after it.
    pub after: Vec<LogLine>,
}

impl Recovery {
    /// The check of `file` when its flag is `00`, `None` when it was
    /// closed cleanly (or has no header): no check, no log. Reads only.
    pub fn of(file: &[u8]) -> Option<Self> {
        if Header::parse(file).ok()?.closed_cleanly() {
            return None;
        }
        let n = page_count(file) as u32;
        let mut before = Vec::new();
        let mut max_stamp = 0;
        for p in 1..n {
            if recover::page_sound(file, p) {
                max_stamp = max_stamp.max(stamp_of(file, p));
            } else {
                before.push(LogLine {
                    code: recover::STRUCTURE,
                    message: format!("ERREUR : page {p}, structure incorrecte"),
                });
            }
        }
        let levels: BTreeSet<u16> = (2..n)
            .filter_map(|p| Page::at(file, p))
            .filter(|p| p.next() >= n)
            .map(|p| p.kind())
            .collect();
        let after = levels
            .into_iter()
            .map(|l| LogLine {
                code: PHYSICAL_LEVEL,
                message: format!("ERREUR : page 0, niveau physique {l} incorrect"),
            })
            .collect();
        Some(Self {
            blocks: n.saturating_sub(1) as usize,
            max_stamp,
            before,
            after,
        })
    }

    /// Whether the check found no damage: the file opens silently.
    pub fn ok(&self) -> bool {
        self.before.is_empty() && self.after.is_empty()
    }

    /// The lines FileMaker appends to `Recuperer.log` (§2.4.2): « démarré
    /// sur un fichier incorrectement fermé », the errors and the
    /// « Réinitialiser » line (always), then « terminé » or « ECHEC …,
    /// erreur 805 ».
    pub fn log_lines(&self) -> Vec<LogLine> {
        let n = self.blocks;
        let info = |message: String| LogLine { code: 0, message };
        let mut out = vec![info(format!(
            "*** Contrôle de cohérence démarré sur un fichier incorrectement fermé, {n} bloc(s) à contrôler au total"
        ))];
        out.extend(self.before.iter().cloned());
        out.push(info(format!(
            "Réinitialiser numéro de séquence de bloc maximum à {}",
            self.max_stamp
        )));
        out.extend(self.after.iter().cloned());
        out.push(if self.ok() {
            info(format!(
                "*** Contrôle de cohérence terminé, {n} bloc(s) contrôlé(s)"
            ))
        } else {
            LogLine {
                code: recover::CHECK_FAILED_CODE,
                message: "ECHEC du contrôle de cohérence, erreur 805".into(),
            }
        });
        out
    }
}

/// The alert shown instead of opening a damaged file (§2.4.2), one `OK`
/// button; `file_name` with its extension.
pub fn damaged_alert(file_name: &str) -> String {
    format!(
        "\u{201C}{file_name}\u{201D} ne peut être ouvert car il est endommagé. Utilisez la commande Récupérer pour récupérer le fichier."
    )
}

/// §2.4.2 at the opening of the file at `path`, read as `file`: `None`
/// when it was closed cleanly. Otherwise every page but page 0 is checked
/// and the lines are appended to `Recuperer.log` next to it at `at`, also
/// for a read-only file; a folder where the log cannot be created gets
/// none, silently. The database itself is not written. The text is
/// French whatever the application's language: the spec gives no other.
pub fn recover_at_open(
    fs: &mut dyn FileSystem,
    path: &Path,
    file: &[u8],
    at: LogTime,
) -> Option<Recovery> {
    let r = Recovery::of(file)?;
    recover::append_log(fs, path, at, &r.log_lines());
    Some(r)
}

/// One opening of a file (see the module documentation).
pub struct Session<I: PageIo> {
    io: I,
    /// The file as it stands on disk, whole pages only.
    image: Vec<u8>,
    /// Page 0 as read at opening: the old counter.
    header: Header,
    /// The largest stamp used so far.
    counter: u128,
    recovery: Option<Recovery>,
    /// A failed commit could not be undone: the file is as after a crash,
    /// and nothing more is written to it.
    broken: bool,
}

impl Session<FileIo> {
    /// [`Session::open`] on the file at `path`.
    pub fn open_path(path: impl AsRef<Path>) -> Result<Self, SessionError> {
        Self::open(FileIo::open(path)?)
    }
}

impl<I: PageIo> Session<I> {
    /// Reads the file and runs the opening checks ([`Header::open`]).
    /// Writes nothing, also when the flag is `00` (C2 = C3). A flag-`00`
    /// file that fails the check is refused (§2.4.2).
    pub fn open(mut io: I) -> Result<Self, SessionError> {
        let mut image = io.read_all()?;
        let header = Header::open(&image).map_err(SessionError::Open)?;
        // Trailing bytes after the last full page are ignored (STO-01 M07)
        // and left on disk until a write changes the page count.
        image.truncate(page_count(&image) * PAGE_SIZE);
        let recovery = Recovery::of(&image);
        if let Some(r) = recovery.as_ref().filter(|r| !r.ok()) {
            return Err(SessionError::Damaged(Box::new(r.clone())));
        }
        // Spec: reset to the largest stamp. Spec silent on a header counter
        // above it (bits beyond 32, or no page written after a crash):
        // the larger is kept, so no stamp is ever reused.
        let counter = recovery.as_ref().map_or(header.counter(), |r| {
            header.counter().max(u128::from(r.max_stamp))
        });
        Ok(Self {
            io,
            image,
            header,
            counter,
            recovery,
            broken: false,
        })
    }

    /// The file as written so far.
    pub fn image(&self) -> &[u8] {
        &self.image
    }

    /// The largest stamp used: what the header will say at close.
    pub fn counter(&self) -> u128 {
        self.counter
    }

    /// `Some` when the file was opened after an unclean close.
    pub fn recovery(&self) -> Option<&Recovery> {
        self.recovery.as_ref()
    }

    pub fn io(&self) -> &I {
        &self.io
    }

    /// Leaves the session without closing it: the file keeps flag `00`
    /// and the old counter, as after a crash (§2.4).
    pub fn abandon(self) -> I {
        self.io
    }

    /// Runs `edit` on a copy of the file, then writes the pages it changed
    /// (data, free count, links or kind) at once, in place, each with the
    /// next stamp, from the lowest keys to the highest (§2.2). Pages whose
    /// bytes differ only by their stamp keep the old one; page 0 of the
    /// copy is ignored. When `edit` fails nothing is written. Returns
    /// `edit`'s value.
    ///
    /// Spec silent (🔸 §5) on a commit that grows or shrinks the file:
    /// new pages are written and synced before the old ones that link to
    /// them, and the file is cut after all page writes.
    ///
    /// The pages as they were go to a journal first
    /// ([`PageIo::write_journal`]); when it cannot be written, nothing is.
    /// A crash is undone from it at the next opening by this crate; another
    /// program sees the file as the crash left it.
    ///
    /// When a write fails, the pages are put back as they were, page 0
    /// last, and the session goes on from the state before the commit. If
    /// that fails too, the file stays as after a crash (flag `00`) and the
    /// session writes nothing more, not even at close.
    pub fn commit<T, E>(
        &mut self,
        edit: impl FnOnce(&mut Vec<u8>) -> Result<T, E>,
    ) -> Result<T, SessionError<E>> {
        self.usable()?;
        let mut work = self.image.clone();
        let value = edit(&mut work).map_err(SessionError::Edit)?;
        work.truncate(page_count(&work) * PAGE_SIZE);
        let pages = key_order(&work, &changed(&self.image, &work));
        let resized = work.len() != self.image.len();
        if pages.is_empty() && !resized {
            return Ok(value);
        }
        // `work` becomes the new image: the pages not written as they were,
        // page 0 with the flag only.
        let written: BTreeSet<u32> = pages.iter().copied().collect();
        for p in (0..page_count(&work) as u32).filter(|p| !written.contains(p)) {
            let o = p as usize * PAGE_SIZE;
            work[o..o + PAGE_SIZE].copy_from_slice(&self.image[o..o + PAGE_SIZE]);
        }
        work[FLAG_OFFSET] = FLAG_DIRTY;
        let mut counter = self.counter;
        for &p in &pages {
            counter += 1;
            let o = p as usize * PAGE_SIZE + PAGE_STAMP_OFFSET;
            work[o..o + 4].copy_from_slice(&(counter as u32).to_be_bytes());
        }
        self.write_journaled(work, &pages, Self::write_commit)?;
        self.counter = counter;
        Ok(value)
    }

    /// Runs `write`, which turns the file into `new` by writing `pages` and
    /// page 0, under a journal; undoes it when it fails.
    fn write_journaled(
        &mut self,
        new: Vec<u8>,
        pages: &[u32],
        write: impl FnOnce(&mut Self, &[u8], &[u32]) -> io::Result<()>,
    ) -> io::Result<()> {
        let raw = journal::encode(&self.image, &new, pages);
        self.io.write_journal(&raw)?;
        let r = write(self, &new, pages);
        if r.is_ok() {
            self.image = new;
        } else {
            self.broken = Journal::parse(&raw).is_none_or(|j| j.put_back(&mut self.io).is_err());
        }
        // One that stays after a failed undo repairs the file at the next
        // opening. One that cannot be removed does no harm: the file is
        // whole, and the next commit replaces it.
        if !self.broken {
            let _ = self.io.remove_journal();
        }
        r
    }

    /// The writes of a commit: the flag, the pages added at the end, then
    /// the pages already in the file, then the new size.
    fn write_commit(&mut self, new: &[u8], pages: &[u32]) -> io::Result<()> {
        if self.image[FLAG_OFFSET] != FLAG_DIRTY {
            self.io.write_page(0, &new[..PAGE_SIZE])?;
            self.io.sync()?;
        }
        let n = page_count(&self.image);
        let (old, added): (Vec<u32>, Vec<u32>) = pages.iter().partition(|&&p| (p as usize) < n);
        for &p in &added {
            self.io.write_page(p, page_of(new, p))?;
        }
        if !added.is_empty() {
            self.io.sync()?;
        }
        for &p in &old {
            self.io.write_page(p, page_of(new, p))?;
        }
        if page_count(new) != n {
            self.io.set_page_count(page_count(new))?;
        }
        self.io.sync()
    }

    /// Refuses a session whose failed commit could not be undone.
    fn usable(&self) -> io::Result<()> {
        if self.broken {
            return Err(io::Error::other(
                "a write to this file failed and could not be undone",
            ));
        }
        Ok(())
    }

    /// [`Session::close_with`] with no session data.
    pub fn close(self) -> Result<I, SessionError> {
        self.close_with(|_| Ok(Vec::new()))
    }

    /// Closes the file (§2.3), in this order:
    /// 1. `session_data` edits a copy of the file (🔸 the values FileMaker
    ///    changes: `02 08`, `02 09`, `…/07/01` `03` …) and returns pages to
    ///    rewrite even if unchanged;
    /// 2. those pages and the pages it changed are written, in page order,
    ///    each with its old stamp + (new counter − old counter). The new
    ///    counter is chosen one above the largest stamp used, so a page
    ///    with the old counter's stamp lands above every stamp (spec
    ///    silent on FileMaker's step);
    /// 3. page 0, last: counter = the largest stamp of all pages, flag
    ///    `AC`.
    ///
    /// A session that wrote nothing, on a file that was closed cleanly,
    /// writes nothing at close, not even its session data (v1.1 §2.4.2,
    /// T08): `session_data` is then not called.
    pub fn close_with<E>(
        mut self,
        session_data: impl FnOnce(&mut Vec<u8>) -> Result<Vec<u32>, E>,
    ) -> Result<I, SessionError<E>> {
        if self.image[FLAG_OFFSET] != FLAG_DIRTY {
            return Ok(self.io);
        }
        self.usable()?;
        let mut work = self.image.clone();
        let extra = session_data(&mut work).map_err(SessionError::Edit)?;
        work.truncate(self.image.len());
        let n = page_count(&work) as u32;
        let pages: BTreeSet<u32> = changed(&self.image, &work)
            .into_iter()
            .chain(extra.into_iter().filter(|&p| (1..n).contains(&p)))
            .collect();
        let old = self.header.counter();
        let delta = (self.counter + 1).saturating_sub(old);
        for &p in &pages {
            let stamp = u128::from(stamp_of(&self.image, p)) + delta;
            let o = p as usize * PAGE_SIZE + PAGE_STAMP_OFFSET;
            work[o..o + 4].copy_from_slice(&(stamp as u32).to_be_bytes());
        }
        // ponytail: stamps are the counter's low 32 bits; past 2^32 this
        // max is taken on those bits only.
        let top = self.counter.max(u128::from(max_page_stamp(&work)));
        let mut header = self.header.clone();
        header.set_counter(top);
        header.close();
        work[..PAGE_SIZE].copy_from_slice(header.page());
        let pages: Vec<u32> = pages.into_iter().collect();
        let write = |s: &mut Self, new: &[u8], pages: &[u32]| {
            for &p in pages {
                s.io.write_page(p, page_of(new, p))?;
            }
            s.io.sync()?;
            s.io.write_page(0, &new[..PAGE_SIZE])?;
            s.io.sync()
        };
        if pages.is_empty() {
            // The flag and the counter alone, in one sector: no journal.
            write(&mut self, &work, &pages)?;
        } else {
            self.write_journaled(work, &pages, write)?;
        }
        Ok(self.io)
    }
}

fn page_of(file: &[u8], p: u32) -> &[u8] {
    let o = p as usize * PAGE_SIZE;
    &file[o..o + PAGE_SIZE]
}

fn stamp_of(file: &[u8], p: u32) -> u32 {
    Page::at(file, p).map_or(0, |x| x.stamp())
}

/// Pages 1 … N−1 of `new` that are new or differ from `old` other than by
/// their stamp.
fn changed(old: &[u8], new: &[u8]) -> Vec<u32> {
    let s = PAGE_STAMP_OFFSET;
    (1..page_count(new) as u32)
        .filter(|&p| {
            let o = p as usize * PAGE_SIZE;
            let n = &new[o..o + PAGE_SIZE];
            old.get(o..o + PAGE_SIZE)
                .is_none_or(|b| b[..s] != n[..s] || b[s + 4..] != n[s + 4..])
        })
        .collect()
}

/// `pages` from the lowest keys to the highest (§2.2): each level's chain
/// in ascending order, leaves first, then the index levels, then the rest
/// (page 1, pages on no chain) by number. Spec silent on where index
/// pages fall among the leaves; observed commits only show leaves.
fn key_order(file: &[u8], pages: &[u32]) -> Vec<u32> {
    let mut left: BTreeSet<u32> = pages.iter().copied().collect();
    let mut out = Vec::with_capacity(pages.len());
    let top = Page::at(file, ROOT_PAGE).map_or(0, |p| p.kind());
    for level in 0..top {
        let mut walk: Vec<u32> = chain(file, level).map(|p| p.number()).collect();
        walk.reverse();
        out.extend(walk.into_iter().filter(|p| left.remove(p)));
    }
    out.extend(left);
    out
}
