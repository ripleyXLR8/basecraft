//! Table occurrences of other FileMaker files in the app (SCH-04 §2.5,
//! SCH-05): the file of each data source an occurrence uses is opened
//! once, read-only, and shared by its occurrences
//! ([`engine::Database::attach_external`]). Its own accounts decide: its
//! automatic login, else the current session's account where it is valid
//! there, else the login dialog (`security_ui.rs`), whose refusal leaves
//! the occurrences without data (212).
//!
//! 🔸 FileMaker opens the other file when its data is first needed and
//! keeps it open; here it is read when the current file opens. A file
//! encrypted at rest is not asked for its password (802).

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use engine::{Database, ExternalFiles};

use crate::sources_ui::{l, source_path};
use crate::{App, i18n};

#[derive(Default)]
pub(crate) struct State {
    /// The files opened, by data source, or why one is not.
    files: ExternalFiles,
    /// Changed since the open file and Manage Database were given them.
    changed: bool,
    /// The account name and password typed to open the current file, in
    /// memory only, to try on the other files.
    pub login: Option<(String, String)>,
}

impl App {
    /// Each frame: opens the files of the data sources newly used by an
    /// occurrence of the open file or of Manage Database, one login dialog
    /// at a time, and gives them to both.
    pub(crate) fn external_tables(&mut self) {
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

    fn open_external(&mut self, source: u32, path: &Path) {
        let name = path
            .file_stem()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let file = std::fs::read(path)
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
            Some(db) => self.external_opened(source, Some(path), db),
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
    pub(crate) fn external_opened(&mut self, source: u32, path: Option<&Path>, mut db: Database) {
        let Some(d) = self.doc.as_ref() else { return };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(dir) = path.and_then(Path::parent) {
            db.read_external_containers(dir);
        }
        #[cfg(target_arch = "wasm32")]
        let _ = (path, &mut db);
        let db = db.into_external(source, &d.db.locale);
        self.external.files.insert(source, Ok(Arc::new(db)));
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
        self.external.changed = true;
    }

    /// Data source `source` was edited or deleted: its file is looked for
    /// again when an occurrence uses it.
    pub(crate) fn forget_external(&mut self, source: u32) {
        self.external.changed |= self.external.files.remove(&source).is_some();
    }

    fn attach_external(&mut self) {
        let files = &self.external.files;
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
        let own = |t: &u32| fmp12::graph::external_source(*t).is_none();
        self.found.retain(|t, _| own(t));
        self.current.retain(|t, _| own(t));
        self.sorted.retain(|t, _| own(t));
    }
}
