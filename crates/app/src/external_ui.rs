//! Table occurrences of other FileMaker files in the app (SCH-04 §2.5,
//! SCH-05): the file of each data source an occurrence uses is opened
//! once and shared by its occurrences
//! ([`engine::Database::attach_external`]). Its own accounts decide: its
//! automatic login, else the current session's account where it is valid
//! there, else the login dialog (`security_ui.rs`), whose refusal leaves
//! the occurrences without data (212).
//!
//! Its records' changes wait in the open file's database for the commit,
//! which writes the other file before the current one ([`State::save`]):
//! whole, swapped in, and only over the bytes last read. A file open in
//! another window or program, read-only, or changed since is left as it
//! is, the changes still pending: the alert offers Revert Record.
//!
//! 🔸 FileMaker opens the other file when its data is first needed and
//! keeps it open; here it is read when the current file opens, and again
//! when it changed on disk while nothing is being edited. A file
//! encrypted at rest is not asked for its password (802).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui;
use engine::{Database, ExternalFiles};

use crate::sources_ui::{l, source_path};
use crate::{App, i18n};

#[derive(Default)]
pub(crate) struct State {
    /// The files opened, by data source, or why one is not.
    files: ExternalFiles,
    /// Those read again: their found sets follow the record ids.
    reread: BTreeSet<u32>,
    /// Changed since the open file and Manage Database were given them.
    changed: bool,
    /// Those opened since, whose found sets start again.
    fresh: BTreeSet<u32>,
    /// Those that can be written, as last read or written.
    sources: BTreeMap<u32, Source>,
    /// The account name and password typed to open the current file, in
    /// memory only, to try on the other files.
    pub login: Option<(String, String)>,
}

struct Source {
    path: PathBuf,
    file: fmp12::File,
    /// The file's date and size on disk then; `None`: to read again.
    stamp: Option<Stamp>,
}

type Stamp = (std::time::SystemTime, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok()?, m.len()))
}

/// Why another file was not written: the script error 🔸 and the message.
pub(crate) struct Refusal {
    pub code: u32,
    pub text: String,
}

/// 🔸 The specs do not say what FileMaker answers for these; the codes are
/// those of its list that fit.
fn refusal(code: u32, name: &str, fr: &str, en: &str) -> Refusal {
    let text = format!(
        "{} “{name}” {}",
        l(
            "Les modifications ne sont pas enregistrées :",
            "The changes were not saved:"
        ),
        if i18n::french() { fr } else { en }
    );
    Refusal { code, text }
}

impl State {
    /// Writes the files of the changed records ([`Database::save_foreign`])
    /// unless they are among `open`, the files open in BaseCraft. None is
    /// written while one of them is seen not to be writable.
    // ponytail: a write that fails after those checks (disk full, a file
    // opened meanwhile) leaves the files before it written, and the
    // message names them; undoing them would need a journal.
    pub(crate) fn save(&mut self, db: &mut Database, open: &[PathBuf]) -> Result<(), Refusal> {
        for source in db.pending_sources() {
            if let Some(s) = self.sources.get_mut(&source) {
                s.check(open)?;
            }
        }
        let mut saved: Vec<String> = Vec::new();
        db.save_foreign(|source, other| {
            let r = match self.sources.get_mut(&source) {
                Some(s) => s.save(other),
                None => Err(refusal(
                    engine::FIELD_DENIED,
                    "",
                    "lecture seule.",
                    "read-only.",
                )),
            };
            match (r, self.sources.get(&source)) {
                (Ok(()), Some(s)) => saved.push(s.name()),
                (r, _) => r?,
            }
            Ok(())
        })
        .map_err(|mut e: Refusal| {
            if !saved.is_empty() {
                let done = l("Déjà enregistré :", "Already saved:");
                e.text = format!("{} {done} {}.", e.text, saved.join(", "));
            }
            e
        })
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn full(p: &Path) -> PathBuf {
    std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf())
}

impl Source {
    fn name(&self) -> String {
        let name = self.path.file_stem();
        name.map_or(String::new(), |s| s.to_string_lossy().into_owned())
    }

    #[cfg(target_arch = "wasm32")]
    fn save(&mut self, _: &Database) -> Result<(), Refusal> {
        self.check(&[])
    }

    #[cfg(target_arch = "wasm32")]
    fn check(&mut self, _: &[PathBuf]) -> Result<(), Refusal> {
        Err(refusal(
            800,
            &self.name(),
            "est en lecture seule.",
            "is read-only.",
        ))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn failed(&self, e: impl ToString) -> Refusal {
        let e = e.to_string();
        refusal(800, &self.name(), &e, &e)
    }

    /// Whether this file can be written now, over the bytes last read.
    #[cfg(not(target_arch = "wasm32"))]
    fn check(&mut self, open: &[PathBuf]) -> Result<(), Refusal> {
        let name = self.name();
        let no = |code, fr, en| refusal(code, &name, fr, en);
        let path = full(&self.path);
        if open.iter().any(|p| full(p) == path) {
            return Err(no(
                300,
                "est ouvert dans une autre fenêtre.",
                "is open in another window.",
            ));
        }
        let meta = std::fs::metadata(&path).map_err(|e| self.failed(e))?;
        if meta.permissions().readonly() {
            return Err(no(300, "est en lecture seule.", "is read-only."));
        }
        // STO-05 §2.4.2: left open by another program, or by a crash.
        if fmstore::session::Recovery::of(self.file.bytes()).is_some() {
            return Err(no(
                300,
                "est utilisé par un autre programme ou n'a pas été fermé correctement.",
                "is in use by another program or was not closed properly.",
            ));
        }
        self.unchanged()
    }

    /// Nobody holds this file, and it has the bytes last read.
    #[cfg(not(target_arch = "wasm32"))]
    fn unchanged(&mut self) -> Result<(), Refusal> {
        let name = self.name();
        let no = |code, fr, en| refusal(code, &name, fr, en);
        let mut o = std::fs::OpenOptions::new();
        o.read(true).write(true);
        #[cfg(windows)]
        {
            use std::os::windows::fs::OpenOptionsExt;
            o.share_mode(0);
        }
        let mut now = Vec::new();
        let r = o
            .open(full(&self.path))
            .and_then(|mut f| std::io::Read::read_to_end(&mut f, &mut now));
        match r {
            // Windows' sharing violation.
            Err(e) if e.raw_os_error() == Some(32) => Err(no(
                300,
                "est utilisé par un autre programme.",
                "is in use by another program.",
            )),
            Err(e) => Err(self.failed(e)),
            Ok(_) if now != self.file.bytes() => {
                self.stamp = None;
                Err(no(
                    306,
                    "a été modifié par ailleurs. Rétablissez l'enregistrement pour voir son nouveau contenu.",
                    "was changed elsewhere. Revert the record to see its new contents.",
                ))
            }
            Ok(_) => Ok(()),
        }
    }

    /// Writes `db` as this file, [checked](Self::check), whole and in one
    /// swap whatever the in-place saves preference says: a failure leaves
    /// the file as it was.
    #[cfg(not(target_arch = "wasm32"))]
    fn save(&mut self, db: &Database) -> Result<(), Refusal> {
        let bytes = db.save(&self.file).map_err(|e| self.failed(e))?;
        let file = self.file.replaced(bytes).map_err(|e| self.failed(e))?;
        // ponytail: a program that opens or writes the file between this
        // check and the rename just after it is not seen (std has no
        // conditional rename), nor is one that read it and keeps no handle
        // on it.
        let (path, mut why) = (full(&self.path), None);
        let written = fmstore::session::write_atomic_if(&path, file.bytes(), || {
            self.unchanged().map_err(|e| {
                why = Some(e);
                std::io::ErrorKind::Other.into()
            })
        });
        if let Err(e) = written {
            return Err(why.unwrap_or_else(|| self.failed(e)));
        }
        self.file = file;
        self.stamp = stamp(&self.path);
        Ok(())
    }
}

impl App {
    /// Each frame: opens the files of the data sources newly used by an
    /// occurrence of the open file or of Manage Database, one login dialog
    /// at a time, and gives them to both.
    pub(crate) fn external_tables(&mut self, ctx: &egui::Context) {
        self.reread_external(ctx);
        let Some(d) = self.doc.as_ref() else { return };
        // A file never saved has no folder, a hosted one and the web
        // version no other file at hand: no data there.
        let Some(dir) = d.path.as_deref().and_then(Path::parent) else {
            return;
        };
        let mut used: BTreeSet<u32> = d.db.occurrences.iter().map(|o| o.source()).collect();
        if let Some(m) = &self.manage_db {
            used.extend(m.external_sources());
        }
        used.remove(&0);
        used.retain(|s| !self.external.files.contains_key(s));
        if used.is_empty() && !self.external.changed {
            return;
        }
        let (bytes, dir) = (d.file.bytes().to_vec(), dir.to_path_buf());
        for source in used {
            if self.security.login.is_some() {
                break;
            }
            match source_path(&bytes, Some(&dir), source) {
                Ok(p) => self.open_external(source, &p),
                Err(code) => {
                    let name = fmstore::occurrences::read_sources(&bytes)
                        .ok()
                        .and_then(|mut s| s.remove(&source))
                        .map_or(String::new(), |s| s.name);
                    self.external_failed(source, code, &name);
                }
            }
        }
        if std::mem::take(&mut self.external.changed) {
            self.attach_external();
        }
    }

    /// Reads again the other files changed on disk, while nothing is being
    /// edited: their records move, so no field stays active.
    fn reread_external(&mut self, ctx: &egui::Context) {
        let idle = self.editing.is_none()
            && self.created.is_none()
            && self.active.is_none()
            && self.held.is_empty()
            && self.security.login.is_none()
            && self.manage_db.is_none();
        let Some(d) = self.doc.as_ref().filter(|_| idle) else {
            return;
        };
        let focus = ctx.memory(|m| m.focused());
        let changed = |s: &Source| match s.stamp {
            None => true,
            Some(was) => focus.is_none() && stamp(&s.path).is_some_and(|now| now != was),
        };
        let sources: Vec<u32> = self
            .external
            .sources
            .iter()
            .filter(|(_, s)| changed(s))
            .map(|(s, _)| *s)
            .collect();
        if sources.is_empty() || d.db.foreign_pending() {
            return;
        }
        if let Some(f) = focus {
            ctx.memory_mut(|m| m.surrender_focus(f));
        }
        self.edits.undo.clear();
        for source in sources {
            let (Some(d), Some(s)) = (self.doc.as_ref(), self.external.sources.get_mut(&source))
            else {
                continue;
            };
            // Not readable now (being written, or gone): what was read
            // stays, and is not written over it.
            s.stamp = Some(stamp(&s.path).unwrap_or((std::time::UNIX_EPOCH, 0)));
            let file = fmstore::session::read_path(&s.path)
                .ok()
                .and_then(|b| fmp12::File::from_bytes(b).ok());
            let Some(file) = file else { continue };
            match d.db.reload_foreign(source, &file) {
                Ok(mut db) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Some(dir) = s.path.parent() {
                        db.read_external_containers(dir);
                    }
                    #[cfg(target_arch = "wasm32")]
                    let _ = &mut db;
                    let db = db.into_writable_external(source, &d.db.locale);
                    s.file = file;
                    self.external.files.insert(source, Ok(Arc::new(db)));
                    self.external.changed = true;
                    self.external.reread.insert(source);
                }
                // The account is gone, or its password changed.
                Err(fmp12::Error::LoginRequired) => self.forget_external(source),
                Err(_) => {}
            }
        }
    }

    /// Commits the changed records of other files: their files' validation
    /// and the write. False, with an alert, when one is refused.
    pub(crate) fn commit_foreign(&mut self) -> bool {
        let Some(d) = self.doc.as_mut() else {
            return true;
        };
        let errs = d.db.validate_foreign(true);
        if !errs.is_empty() {
            self.invalid(&errs);
            return false;
        }
        self.save_foreign()
    }

    /// [`Self::commit_foreign`], the validation overridden.
    pub(crate) fn save_foreign(&mut self) -> bool {
        match self.write_foreign() {
            Ok(()) => true,
            Err(e) => {
                self.alert = Some((e.text, false));
                false
            }
        }
    }

    fn write_foreign(&mut self) -> Result<(), Refusal> {
        let open = self.open_paths();
        match self.doc.as_mut() {
            Some(d) => self.external.save(&mut d.db, &open),
            None => Ok(()),
        }
    }

    /// Drops the changes of other files' records not saved yet.
    pub(crate) fn revert_foreign(&mut self) {
        let ids = self.found_ids();
        if let Some(d) = self.doc.as_mut() {
            d.db.revert_foreign();
        }
        self.restore_found(ids);
        self.created
            .take_if(|c| fmp12::graph::external_source(c.0).is_some());
    }

    /// Deletes record `r` of another file's table and writes that file;
    /// the record stays when it cannot be. What is being edited is
    /// committed first: the two go to the same file.
    pub(crate) fn delete_foreign(&mut self, t: u32, r: usize) {
        let records = |a: &Self| -> Vec<u32> {
            let t = a.doc.as_ref().and_then(|d| d.db.table(t));
            t.map_or(Vec::new(), |t| t.records.iter().map(|r| r.id).collect())
        };
        let id = records(self).get(r).copied();
        if !self.commit_record() {
            return;
        }
        // OnRecordCommit's script may have deleted records, this one too.
        let Some(r) = records(self).iter().position(|x| Some(*x) == id) else {
            return;
        };
        let ids = self.found_ids();
        // Queued while the record can be read; refused, nothing went.
        let queued = self.trigger_queue.len();
        self.window_transaction("Deleted", t, &[r]);
        let Some(d) = self.doc.as_mut() else { return };
        d.db.delete_record(t, r);
        if d.db.access.denied.is_some() {
            self.trigger_queue.truncate(queued);
            return;
        }
        if let Err(e) = self.write_foreign() {
            self.trigger_queue.truncate(queued);
            self.revert_foreign();
            self.messages.push((String::new(), e.text));
        }
        self.restore_found(ids);
    }

    /// The data of table `t` changed: this file is to be written, unless
    /// the table is another file's.
    pub(crate) fn changed(&mut self, t: u32) {
        self.dirty |= fmp12::graph::external_source(t).is_none();
    }

    /// The same for a commit, which a click may bring while the layout is
    /// drawn: it is no typing, so the record does not open again.
    pub(crate) fn committed(&mut self, t: u32) {
        match self.dirty_before.as_mut() {
            Some(d) => *d |= fmp12::graph::external_source(t).is_none(),
            None => self.changed(t),
        }
    }

    fn open_external(&mut self, source: u32, path: &Path) {
        let name = path
            .file_stem()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let file = fmstore::session::read_path(path)
            .ok()
            .filter(|b| !fmp12::ear::is_encrypted(b))
            .and_then(|b| fmp12::File::from_bytes(b).ok());
        let Some(file) = file else {
            return self.external_failed(source, 802, &name);
        };
        let opened = match Database::load(&file) {
            Err(fmp12::Error::LoginRequired) => self
                .session_login()
                .and_then(|(a, p)| Database::load_as(&file, &a, &p).ok()),
            Ok(db) => Some(db),
            Err(_) => return self.external_failed(source, 802, &name),
        };
        match opened {
            Some(db) => self.external_opened(source, Some(path), db, file),
            None => {
                self.ask_login(name, file);
                if let Some(l) = self.security.login.as_mut() {
                    l.path = Some(path.to_path_buf());
                    l.source = Some(source);
                }
            }
        }
    }

    /// The credentials of the current session's account: those typed, or
    /// the current file's automatic login.
    fn session_login(&self) -> Option<(String, String)> {
        let db = &self.doc.as_ref()?.db;
        let account = db.session()?.account_name();
        let auto = db.security().and_then(|s| s.auto_login.as_ref());
        [self.external.login.as_ref(), auto]
            .into_iter()
            .flatten()
            .find(|(a, _)| a.eq_ignore_ascii_case(account))
            .cloned()
    }

    /// The file of data source `source`, its account logged in.
    pub(crate) fn external_opened(
        &mut self,
        source: u32,
        path: Option<&Path>,
        mut db: Database,
        file: fmp12::File,
    ) {
        let Some(d) = self.doc.as_ref() else { return };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = path.and_then(Path::parent) {
            db.read_external_containers(dir);
        }
        #[cfg(target_arch = "wasm32")]
        let _ = &mut db;
        let db = db.into_writable_external(source, &d.db.locale);
        if let Some(path) = path {
            let (path, stamp) = (path.to_path_buf(), stamp(path));
            let s = Source { path, file, stamp };
            self.external.sources.insert(source, s);
        }
        self.external.files.insert(source, Ok(Arc::new(db)));
        self.external.fresh.insert(source);
        self.external.changed = true;
    }

    /// The file of data source `source` stays closed: 100 missing, 802 not
    /// readable, 212 login refused (no alert after the login dialog).
    pub(crate) fn external_failed(&mut self, source: u32, code: u32, name: &str) {
        if code != 212 {
            // 🔸 The specs have the missing file's words for a PDF only.
            let text = match (code, i18n::french()) {
                (100, true) => fmstore::pdfsteps::missing_text(name),
                (100, false) => format!(
                    "The file “{name}” is required to complete this operation but could not be found."
                ),
                _ => format!("{} “{name}”.", l("Impossible d'ouvrir", "Could not open")),
            };
            self.messages.push((String::new(), text));
        }
        self.external.files.insert(source, Err(code));
        self.external.fresh.insert(source);
        self.external.changed = true;
    }

    /// Data source `source` was edited or deleted: its file is looked for
    /// again when an occurrence uses it.
    pub(crate) fn forget_external(&mut self, source: u32) {
        self.external.changed |= self.external.files.remove(&source).is_some();
        self.external.sources.remove(&source);
    }

    fn attach_external(&mut self) {
        let ids = self.found_ids();
        let fresh = std::mem::take(&mut self.external.fresh);
        let reread = std::mem::take(&mut self.external.reread);
        let files = &mut self.external.files;
        // The open file's have the changes made since they were attached:
        // all but those just read.
        if let Some(d) = self.doc.as_ref() {
            let kept = |s: &u32| !fresh.contains(s) && !reread.contains(s);
            for (s, f) in files.iter_mut().filter(|(s, _)| kept(s)) {
                if let Some(now) = d.db.external.get(s) {
                    f.clone_from(now);
                }
            }
        }
        let files = &*files;
        let Some(d) = self.doc.as_mut() else { return };
        let mut r = d.db.attach_external(&mut d.file, files.clone());
        d.related_cache = Default::default();
        if let Some(m) = self.manage_db.as_mut() {
            r = r.and(m.attach_external(files));
        }
        if let Err(e) = r {
            self.error = Some(e.to_string());
        }
        // Found sets of the files' former records.
        let kept = |t: &u32| {
            fmp12::graph::external_source(*t)
                .is_none_or(|s| files.contains_key(&s) && !fresh.contains(&s))
        };
        self.found.retain(|t, _| kept(t));
        self.current.retain(|t, _| kept(t));
        self.sorted.retain(|t, _| kept(t));
        let ids = ids.into_iter().filter(|(t, _)| kept(t)).collect();
        self.restore_found(ids);
    }
}
