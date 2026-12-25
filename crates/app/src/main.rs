//! BaseCraft desktop application (egui).
//!
//! Browse, Find and Layout modes over a `.fmp12` file: layouts drawn at
//! their real coordinates, editable fields, new/delete record, find
//! requests, sort, and layout editing (`design.rs`). Scripts run
//! interactively (custom dialogs and pauses wait for the user), script
//! triggers fire on layout, record, mode and field events, and the Script
//! Workspace (`workspace.rs`) edits scripts. File › Save writes records,
//! layouts and scripts back to the `.fmp12`.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::Rc;

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};
use engine::{Database, Order};
use fmp12::layouts::Layout;
use fmstore::copies::CopyKind;
#[cfg(not(target_arch = "wasm32"))]
use fmstore::session::{content_mark, same_file, write_atomic};

mod addons_ui;
#[cfg(test)]
mod app13_tests;
mod app15;
mod browse;
mod chart;
mod chrome;
mod container;
mod containers_ui;
mod controls;
#[cfg(test)]
mod coverage_tests;
mod custom_functions;
mod custom_menus_ui;
mod ddr;
mod debugger;
mod design;
#[cfg(test)]
mod design_kittests;
mod display;
mod editing;
#[cfg(test)]
mod entry_tests;
#[cfg(test)]
mod external_tests;
mod external_ui;
mod fmclip;
mod fonts;
mod fr_names;
mod i18n;
#[cfg(test)]
mod journey2_tests;
#[cfg(test)]
mod journey3_tests;
#[cfg(test)]
mod journey_tests;
#[cfg(test)]
mod large_tests;
mod launch;
#[cfg(test)]
mod lay02_tests;
#[cfg(test)]
mod lay12_tests;
mod layout_setup;
mod layout_toolbar;
mod look;
#[cfg(test)]
mod m4_tests;
mod manage_db;
mod manage_layouts;
mod manage_themes;
mod memo;
#[cfg(test)]
mod menu_tests;
mod menus;
mod objects;
#[cfg(test)]
mod perf_tests;
mod phone;
mod prefs;
mod preview;
mod records;
#[cfg(not(target_arch = "wasm32"))]
mod recover_ui;
mod remote_ui;
mod script_ui;
mod security_ui;
mod sources_ui;
mod spelling_ui;
mod svg;
mod textstyle;
mod toolbar;
#[cfg(test)]
mod trigger_tests;
mod triggers;
#[cfg(test)]
mod ui_tests;
mod value_lists_ui;
mod views;
#[cfg(test)]
mod visual_tests;
mod webview;
mod windows;
mod workspace;
mod wpf;
use fmp12::triggers::event;
use i18n::tr;
use look::Look;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    Browse,
    Find,
    Layout,
    Preview,
}

struct Doc {
    /// File name shown in the title bar.
    name: String,
    db: Database,
    /// Layouts that have a table occurrence (folders excluded).
    layouts: Vec<Layout>,
    /// The file as last opened or saved; saving rebuilds from it.
    file: fmp12::File,
    /// Where the file came from (desktop only).
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    path: Option<std::path::PathBuf>,
    /// Script triggers of layouts, objects and the file.
    triggers: fmp12::triggers::Triggers,
    /// What drawing keeps until the data changes ([`Doc::related`]…).
    related_cache: memo::Memo,
    /// File › Print Setup…: the paper and orientation (PRN-01 v1.9 §2.8).
    /// ponytail: kept while the file is open, not written into it (the
    /// specs give no storage for it outside the Print step).
    page_setup: print::PageSetup,
}

/// A script run waiting for the user (custom dialog or pause).
struct Active {
    run: script::Run,
    wait: script::Suspend,
    /// Text typed in the dialog's input fields.
    inputs: Vec<String>,
    /// When a timed pause started (seconds, `egui` input time).
    since: f64,
}

use script::View;

/// A find request as the app keeps it: criteria by field, omit.
type FindRequest = (BTreeMap<u32, String>, bool);

/// A file picked asynchronously (browser), waiting to be opened.
type Incoming = Rc<RefCell<Option<(String, Vec<u8>)>>>;

#[derive(Default)]
struct App {
    /// The open file's number in `Get ( CacheFileName )` (CAL-31 v1.2):
    /// taken when it opened, kept by its windows.
    cache_number: u32,
    /// Tools › Data Viewer: open flag, watched expressions, new expression.
    data_viewer: bool,
    watches: Vec<String>,
    watch_input: String,
    incoming: Incoming,
    view: View,
    doc: Option<Doc>,
    error: Option<String>,
    layout: usize,
    /// Found set per base table (record indexes), and the current position.
    found: BTreeMap<u32, Vec<usize>>,
    current: BTreeMap<u32, usize>,
    sorted: BTreeMap<u32, bool>,
    mode: Option<Mode>,
    /// Find request being edited: field id → criterion.
    request: BTreeMap<u32, String>,
    /// Whether the request being edited omits records.
    omit: bool,
    /// Find mode was entered or a record made: the first field drawn
    /// takes the insertion point.
    find_focus: bool,
    /// All find requests (the one being edited is copied in on change).
    requests: Vec<(BTreeMap<u32, String>, bool)>,
    /// Index of the request being edited.
    req: usize,
    /// APP-13 §2.3: the request being edited as it was when it became the
    /// current request (Revert Request), with its index.
    req_was: Option<(usize, FindRequest)>,
    /// Changes not written to disk yet (see [`App::flush`]).
    dirty: bool,
    /// `dirty` as it was before the layout being drawn, where it then means
    /// typing in a field; `None` between frames.
    dirty_before: Option<bool>,
    /// File › Close of a file that cannot be written with changes: the
    /// "save changes?" question is showing.
    ask_close: bool,
    /// The question was asked while the app was quitting.
    quit_after: bool,
    /// Writing to the file's own path failed (read-only): Save asks for
    /// a path, Close asks before dropping changes.
    write_failed: bool,
    /// The file on disk while it is written to (STO-05).
    #[cfg(not(target_arch = "wasm32"))]
    disk: OnDisk,
    /// Record modified since its last commit (table, record index).
    editing: Option<(u32, usize)>,
    /// Record made by New Record and not committed yet: its first commit
    /// leaves Get ( RecordModificationCount ) at 0.
    created: Option<(u32, usize)>,
    /// Validation failure waiting for the user: message and whether it may be overridden.
    alert: Option<(String, bool)>,
    /// Script engine of the open file (keeps `$$globals` between runs).
    engine: Option<script::Engine>,
    /// Button action clicked this frame, run after drawing.
    pending_step: Option<fmp12::scripts::Step>,
    /// Script chosen in the Scripts menu, run after drawing.
    pending_script: Option<u32>,
    /// Messages for the user (title, message).
    messages: Vec<(String, String)>,
    /// Script run suspended on a dialog or a pause.
    active: Option<Active>,
    /// LAY-02 v1.14 §2.5: paused runs set aside while a button's script
    /// runs, and whether each goes on (`true`) or stays paused when it
    /// ends; the last is the most recent.
    held: Vec<(Active, bool)>,
    /// Scripts started by triggers, run one after the other: (script,
    /// parameter calculation).
    trigger_queue: VecDeque<(u32, Option<fmp12::scripts::Calc>)>,
    /// Field object events of this frame (object id, trigger event).
    obj_events: Vec<(u64, u16)>,
    /// Script Workspace window.
    workspace: workspace::Workspace,
    /// The running script was started by a trigger: its layout changes do
    /// not fire more triggers (no trigger loops).
    from_trigger: bool,
    /// Sort last applied to each table's found set, read through
    /// [`App::current_sort`] (sub-summaries, exports).
    last_sort: BTreeMap<u32, Vec<(u32, Order)>>,
    /// The user's last sort of each table: the Sort dialog opens on it.
    kept_sorts: BTreeMap<u32, browse::Kept>,
    /// Preview mode: current page and page count.
    page: usize,
    pages: usize,
    /// Front panel chosen by the user, per tab control or slide control id.
    tabs: BTreeMap<u64, u64>,
    /// Popovers, web viewers and the tab order in Browse mode (`objects.rs`).
    objs: objects::State,
    /// Layout mode state (the layout being edited).
    designer: Option<design::Designer>,
    /// Records menu, Find/Replace, import and export dialogs (`records.rs`).
    m8: records::Dialogs,
    /// Sort, Go to Record, Saved Finds, Revert dialogs (`browse.rs`).
    m5: browse::Dialogs,
    /// Script steps done by the app (`script_ui.rs`).
    steps_ui: script_ui::State,
    /// Tools › Script Debugger (`debugger.rs`).
    debugger: debugger::Debugger,
    /// The window as scripts last left it: name, zoom, toolbar…
    win: script::Window,
    /// Login dialog and File › Manage › Security (`security_ui.rs`).
    security: security_ui::State,
    /// File › Open Remote… and the hosted file's session (`remote_ui.rs`).
    remote: remote_ui::State,
    /// The other files whose tables this one shows (`external_ui.rs`).
    external: external_ui::State,
    /// Background windows of this file (`windows.rs`).
    wins: windows::State,
    /// Other files open at once, each in its own OS window.
    others: Vec<App>,
    /// Status toolbar, Quick Find, find operators (`toolbar.rs`).
    bar: toolbar::State,
    /// Dialogs opened from the menu bar (`menus.rs`).
    menu_state: menus::State,
    /// APP-15: ruler, About box, colour, mail and report dialogs.
    app15: app15::State,
    /// Edit › Spelling, File Options (`spelling_ui.rs`).
    spell: spelling_ui::State,
    /// File › Manage › Database… (`manage_db.rs`).
    manage_db: Option<Box<manage_db::Dialog>>,
    /// APP-05 §2.6: the tab Manage Database was left on (OK or Annuler).
    manage_db_tab: Option<manage_db::Tab>,
    /// File › Manage › Containers… (`containers_ui.rs`).
    containers: Option<containers_ui::Dialog>,
    /// File › Manage › Themes… (`manage_themes.rs`).
    manage_themes: Option<manage_themes::Dialog>,
    /// Tools › Add-ons… (`addons_ui.rs`).
    addons: addons_ui::State,
    /// Undo/Redo of field edits, auto-complete (`editing.rs`).
    edits: editing::State,
    /// Table view columns, widths, totals (`views.rs`).
    views: views::State,
    /// Layout Setup's default view, per window and layout (`layout_setup.rs`).
    layout_views: layout_setup::Views,
    /// Edit › Preferences… being edited (`prefs.rs`).
    prefs: Option<prefs::Prefs>,
    /// Launch Center (`launch.rs`).
    launch: launch::State,
    /// The window as last drawn: content size, screen, modifier keys
    /// (`Get ( WindowContentWidth )`, `Get ( ScreenWidth )`…).
    seen: script::HostInfo,
    /// CAL-34: the field the user is in ([`app_focus`]), read each frame.
    focus_seen: Option<(fmp12::scripts::FieldRef, String, (usize, usize))>,
    /// Content size of each window last frame (OnLayoutSizeChange).
    sizes: BTreeMap<String, egui::Vec2>,
    /// File › Recover… (`recover_ui.rs`).
    #[cfg(not(target_arch = "wasm32"))]
    recovery: recover_ui::State,
    /// Phone mode (`phone.rs`): narrow or touch-first web page.
    phone: bool,
    /// View › Fit Width: the zoom follows the screen width (phone mode).
    fit_width: bool,
}

/// Who makes a change through `fmstore` (`FC01`, `FC02`): the user name
/// of the preferences (else the system's) and the account.
pub(crate) fn author_names(d: &Doc) -> (String, String) {
    let user = Some(prefs::get().user)
        .filter(|u| !u.trim().is_empty())
        .or_else(|| std::env::var("USERNAME").ok())
        .or_else(|| std::env::var("USER").ok())
        .unwrap_or_default();
    let account = d.db.session().map_or("Admin", |s| s.account_name());
    (user, account.to_string())
}

/// The bytes File › Save writes for `d`: records, globals and containers
/// (`Database::save`), then layouts, then the scripts when given.
pub(crate) fn saved_bytes(
    d: &Doc,
    scripts: Option<&[fmp12::scripts::Script]>,
) -> Result<Vec<u8>, fmp12::Error> {
    let b = d.db.save(&d.file)?;
    // Button icons added in Layout mode go to the icon library first.
    let b = fmp12::save::save_layouts_with_icons(
        &fmp12::File::from_bytes(b)?,
        &d.db.layouts,
        &d.db.pictures,
    )?;
    // Graphics' pictures.
    let b = fmp12::containers::save_layout_pictures(
        &fmp12::File::from_bytes(b)?,
        &d.file,
        &d.db.pictures,
    )?;
    // Layout Setup › Printing (LAY-11 §2.4.1).
    let b = layout_setup::write_print_setups(b, &d.file, d);
    match scripts {
        Some(list) => fmp12::scripts_save::save_scripts(&fmp12::File::from_bytes(b)?, list),
        None => Ok(b),
    }
}

/// The open file as FileMaker writes it (STO-05, `fmstore::session`): a
/// session opened at the first write to the file's own path; each write
/// puts only the pages that changed, in place, each with a new stamp,
/// after the header flag went to `00`; closing the window closes the
/// session (counter, flag `AC`, page 0 last). A crash in between leaves
/// flag `00`: the next opening checks the file ([`unclean_check`]).
/// The default ([`prefs::in_place_saves`]); with it off, the file is
/// replaced whole ([`fmstore::session::write_atomic`]).
#[cfg(not(target_arch = "wasm32"))]
#[derive(Default)]
struct OnDisk {
    held: Option<(
        std::path::PathBuf,
        fmstore::session::Session<fmstore::session::FileIo>,
    )>,
    /// The file as last read or written here ([`content_mark`]): a write
    /// is refused when another program changed it since.
    seen: Option<(std::path::PathBuf, u64)>,
}

/// 🔸 Our wording: the specs do not give FileMaker's.
#[cfg(not(target_arch = "wasm32"))]
fn changed_elsewhere() -> std::io::Error {
    std::io::Error::other(if i18n::french() {
        "Un autre programme a modifié ce fichier depuis son ouverture. Enregistrez-le sous un autre nom pour garder les deux versions."
    } else {
        "Another program changed this file since it was opened. Save it under another name to keep both versions."
    })
}

#[cfg(not(target_arch = "wasm32"))]
impl OnDisk {
    /// Writes `bytes` (a plain image) as the file at `path`. `Ok(false)`
    /// when no session opens on it (no file there yet, or one damaged or not ours):
    /// the caller replaces it whole. A write that fails leaves the file as
    /// it was (`fmstore::session`).
    fn commit(&mut self, path: &std::path::Path, bytes: &[u8]) -> std::io::Result<bool> {
        use fmstore::session::{Session, SessionError};
        // A file deleted, moved away or replaced since: its session is left.
        if self
            .held
            .as_ref()
            .is_none_or(|(p, s)| p != path || !s.io().is_at(path))
        {
            self.close();
            // No file there yet (a new path): written whole.
            match std::fs::metadata(path) {
                Ok(m) if m.permissions().readonly() => {
                    return Err(std::io::ErrorKind::PermissionDenied.into());
                }
                Ok(_) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
                Err(e) => return Err(e),
            }
            match Session::open_path(path) {
                Ok(s) => {
                    self.check(path, s.image())?;
                    self.held = Some((path.to_path_buf(), s));
                }
                Err(SessionError::Io(e)) => return Err(e),
                Err(_) => return Ok(false),
            }
        }
        let Some((_, s)) = self.held.as_mut() else {
            return Ok(false);
        };
        let r = s.commit(|img| {
            img.clear();
            img.extend_from_slice(bytes);
            Ok::<_, std::convert::Infallible>(())
        });
        match r {
            Ok(()) => Ok(true),
            Err(e) => {
                self.close();
                Err(std::io::Error::other(e.to_string()))
            }
        }
    }

    /// Writes `bytes`, as they go to the disk, over the whole file at
    /// `path`; it is refused when it changed since [`Self::seen`].
    fn replace(&mut self, path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
        self.close();
        if self.seen.as_ref().is_some_and(|(p, _)| p == path) {
            match std::fs::read(path) {
                Ok(now) => self.check(path, &now)?,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(e),
            }
        }
        write_atomic(path, bytes)?;
        self.saw(path, bytes);
        Ok(())
    }

    /// The file at `path` holds `bytes`, as read or written here.
    fn saw(&mut self, path: &std::path::Path, bytes: &[u8]) {
        self.seen = Some((path.to_path_buf(), content_mark(bytes)));
    }

    /// Refuses `now`, the content of `path`, when it is not what
    /// [`Self::saw`] was told.
    fn check(&self, path: &std::path::Path, now: &[u8]) -> std::io::Result<()> {
        match &self.seen {
            Some((p, m)) if p == path && *m != content_mark(now) => Err(changed_elsewhere()),
            _ => Ok(()),
        }
    }

    /// Closes the session, if any: the file is consistent on disk again.
    fn close(&mut self) {
        if let Some((p, s)) = self.held.take() {
            self.saw(&p, s.image());
            let _ = s.close();
        }
    }

    /// Opens a session on `path` now, before any write (a file opened
    /// after a crash: closing the window then closes it cleanly, §2.4).
    fn hold(&mut self, path: &std::path::Path) {
        self.close();
        if let Ok(s) = fmstore::session::Session::open_path(path)
            && self.check(path, s.image()).is_ok()
        {
            self.held = Some((path.to_path_buf(), s));
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Drop for OnDisk {
    fn drop(&mut self) {
        self.close();
    }
}

/// STO-05 v1.1 §2.4.2: a file left open (flag `00`, a crash) is checked
/// when it is opened again (`fmstore::session::recover_at_open`): every
/// page but page 0, nothing written to the file, the lines appended to
/// `Recuperer.log` next to it (also for a read-only file; none when the
/// folder takes no new file). Returns whether it was unclean, and the
/// alert when the check finds damage: the file is then not opened (else
/// nothing: FileMaker opens it without a message).
#[cfg(not(target_arch = "wasm32"))]
fn unclean_check(path: &std::path::Path, bytes: &[u8]) -> (bool, Option<String>) {
    let r = fmstore::session::recover_at_open(
        &mut fmstore::runtime::RealFs,
        path,
        bytes,
        recover_ui::now(),
    );
    let name = || {
        path.file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default()
    };
    match r {
        Some(r) => (
            true,
            (!r.ok()).then(|| fmstore::session::damaged_alert(&name())),
        ),
        None => (false, None),
    }
}

/// In the browser a file is written only by File › Save (a download):
/// closing or reloading the tab with changes asks the browser's own
/// "leave site?" question.
#[cfg(target_arch = "wasm32")]
fn web_unsaved_warning(dirty: bool) {
    use std::cell::Cell;
    use wasm_bindgen::{JsCast, closure::Closure};
    thread_local! {
        static DIRTY: Cell<bool> = const { Cell::new(false) };
        static INSTALLED: Cell<bool> = const { Cell::new(false) };
    }
    DIRTY.with(|d| d.set(dirty));
    if INSTALLED.with(|i| i.replace(true)) {
        return;
    }
    let Some(w) = web_sys::window() else { return };
    let f = Closure::<dyn FnMut(web_sys::Event)>::new(|e: web_sys::Event| {
        if DIRTY.with(Cell::get) {
            e.prevent_default();
        }
    });
    w.set_onbeforeunload(Some(f.as_ref().unchecked_ref()));
    f.forget();
}

/// The bytes of a Save a Copy as of `d` (`bytes`: the file as saved), and
/// the records it holds when they differ from `d.db`'s. The bytes are
/// `fmstore`'s copy of `kind` (STO-07): a clone has the schema and no
/// records. A copy with or without encryption at rest (the
/// file's encryption, set for the copy) carries the containers kept
/// outside over as FMDeveloperTool does (FORMAT.md §13): new keys, and
/// open storage, its fields included, into secure storage unless Keep
/// Open Storage.
fn copy_bytes(
    d: &Doc,
    bytes: &[u8],
    kind: CopyKind,
    keep_open: bool,
) -> Result<(Vec<u8>, Option<engine::Database>), String> {
    let clone = kind == CopyKind::Clone;
    use fmp12::containers::{Storage, set_field_storage};
    let at_rest = d.file.encryption().is_some();
    let mut db = d.db.clone();
    if clone {
        db.tables.iter_mut().for_each(|t| t.records.clear());
    }
    let rekeyed = db
        .rekey_external_containers(at_rest, keep_open)
        .map_err(|e| format!("{} {e}", security_ui::t("Container file not found:")))?;
    let mut out = bytes.to_vec();
    if rekeyed {
        out = fmp12::File::from_bytes(out)
            .and_then(|f| db.save(&f))
            .map_err(|e| e.to_string())?;
    }
    if at_rest && !keep_open {
        let secure = Storage::Secure {
            fewer_folders: false,
        };
        out = fmp12::File::from_bytes(out)
            .and_then(|f| set_field_storage(&f, Storage::Open, secure))
            .map_err(|e| e.to_string())?;
    }
    let out = fmstore::copies::save_copy(&out, kind).map_err(|e| e.to_string())?;
    Ok((out, (clone || rekeyed).then_some(db)))
}

impl App {
    fn mode(&self) -> Mode {
        self.mode.unwrap_or(Mode::Browse)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn open_dialog(&mut self, _ctx: &egui::Context) {
        // The tests answer with `value_lists_ui::OPEN_FILE`.
        #[cfg(test)]
        let picked = value_lists_ui::OPEN_FILE.with(|p| p.borrow_mut().take());
        #[cfg(not(test))]
        let picked = rfd::FileDialog::new()
            .add_filter("FileMaker", &["fmp12", "fmpsl"])
            .pick_file();
        if let Some(p) = picked {
            self.open_path(&p);
        }
    }

    /// In the browser the picker is asynchronous: the file lands in
    /// `incoming` and is opened on the next frame.
    #[cfg(target_arch = "wasm32")]
    fn open_dialog(&mut self, ctx: &egui::Context) {
        let slot = self.incoming.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(h) = rfd::AsyncFileDialog::new()
                .add_filter("FileMaker", &["fmp12"])
                .pick_file()
                .await
            {
                let data = h.read().await;
                *slot.borrow_mut() = Some((h.file_name(), data));
                ctx.request_repaint();
            }
        });
    }

    /// Whether a file is open (or waiting for its login) in this window.
    fn busy(&self) -> bool {
        self.doc.is_some() || self.security.login.is_some() || self.security.ear.is_some()
    }

    /// Files dropped onto a container field in Browse mode go into it
    /// (Insert › Picture / File…'s `insert_file`, the first file only);
    /// the others are returned, to be opened. The pointer is not known
    /// while the system drags (the window gets no moves): the drop waits
    /// for it, a second at most, then opens.
    fn drop_on_container(
        &mut self,
        ctx: &egui::Context,
        new: Vec<egui::DroppedFileHandle>,
    ) -> Vec<egui::DroppedFileHandle> {
        type Pending = (Vec<egui::DroppedFileHandle>, f64);
        let id = egui::Id::NULL.with("basecraft-pending-drops");
        let now = ctx.input(|i| i.time);
        let (mut files, since) = ctx
            .data_mut(|d| d.remove_temp::<Pending>(id))
            .unwrap_or((Vec::new(), now));
        files.extend(new);
        if files.is_empty() || self.mode() != Mode::Browse || !prefs::get().drag_drop {
            return files;
        }
        let Some(pos) = ctx.input(|i| i.pointer.hover_pos()) else {
            if now - since < 1.0 {
                ctx.data_mut(|d| d.insert_temp::<Pending>(id, (files, since)));
                ctx.request_repaint();
                return Vec::new();
            }
            return files;
        };
        let Some((t, rec, field, rep)) = container::at(ctx, pos) else {
            return files;
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            let f = &files[0];
            let name = f
                .path()
                .file_name()
                .map_or(String::new(), |n| n.to_string_lossy().into_owned());
            match f.bytes() {
                Ok(data) => {
                    if let Some(d) = self.doc.as_mut() {
                        d.db.insert_file(t, rec, field, rep, &name, data);
                        self.dirty = true;
                    }
                }
                Err(e) => self.error = Some(e),
            }
            Vec::new()
        }
        // ponytail: the browser reads dropped files asynchronously; they
        // are opened as before.
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (t, rec, field, rep);
            files
        }
    }

    /// Opens a file; with a file already open, in a window of its own
    /// (FileMaker keeps several files open).
    fn open_more(&mut self, name: String, bytes: Vec<u8>) {
        if !self.busy() {
            return self.open_any(name, bytes);
        }
        let mut a = App::default();
        a.open_any(name, bytes);
        self.others.push(a);
    }

    /// A `.fmp12` file, or a CSV, tab-separated or Excel file converted
    /// into a new one.
    fn open_any(&mut self, name: String, bytes: Vec<u8>) {
        if launch::convertible(&name) {
            self.convert(name, bytes);
        } else {
            self.open(name, bytes);
        }
    }

    /// File › Open, File › Open Recent, the command line and dropped files.
    #[cfg(not(target_arch = "wasm32"))]
    fn open_path(&mut self, p: &std::path::Path) {
        // APP-15 §2.3.3: a Snapshot Link opens its file.
        if p.extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("fmpsl"))
        {
            return self.open_snapshot(p);
        }
        // Converted files get no path: saving must not overwrite the source.
        if launch::convertible(&p.to_string_lossy()) {
            match std::fs::read(p) {
                Ok(b) => {
                    let name = p
                        .file_name()
                        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
                    self.open_more(name, b);
                }
                Err(e) => self.error = Some(e.to_string()),
            }
            return;
        }
        if self.busy() {
            if self.others.iter().chain([&*self]).any(|a| a.is_file(p)) {
                return;
            }
            let mut a = App::default();
            a.load_path(p);
            self.others.push(a);
        } else {
            self.load_path(p);
        }
        prefs::add_recent(p);
    }

    /// Whether this window has the file at `p` open.
    fn is_file(&self, p: &std::path::Path) -> bool {
        self.doc
            .as_ref()
            .and_then(|d| d.path.as_ref())
            .is_some_and(|q| fmstore::session::same_file(q, p))
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn load_path(&mut self, p: &std::path::Path) {
        // A commit cut by a crash is undone first.
        fmstore::session::repair_path(p);
        match fmstore::session::read_path(p) {
            Ok(b) => {
                let name = p
                    .file_stem()
                    .map_or("BaseCraft".into(), |s| s.to_string_lossy().into_owned());
                let writable = std::fs::metadata(p).is_ok_and(|m| !m.permissions().readonly());
                let (unclean, damaged) = unclean_check(p, &b);
                // §2.4.2: a damaged file is not opened; one OK button.
                if let Some(alert) = damaged {
                    self.messages.push((String::new(), alert));
                    return;
                }
                // In-place saves hold the file from now on, so that the
                // next clean close writes the counter and flag `AC` (§2.4,
                // T09, T13). A read-only file is never written (T12).
                let hold =
                    unclean && writable && prefs::in_place_saves() && !fmp12::ear::is_encrypted(&b);
                self.disk.close();
                self.disk.saw(p, &b);
                self.open(name, b);
                if let Some(d) = self.doc.as_mut() {
                    if hold {
                        self.disk.hold(p);
                    }
                    d.path = Some(p.to_path_buf());
                    // SEC-01 v1.2 L20: account steps give 6.
                    d.db.access.read_only = !writable;
                    // Container files kept in open external storage.
                    if let Some(dir) = p.parent() {
                        d.db.read_external_containers(dir);
                    }
                }
                self.load_cleared_finds();
                // SCH-06: the lists of other files this file's lists show.
                self.refresh_external_lists();
                if let Some(l) = self.security.login.as_mut() {
                    l.path = Some(p.to_path_buf());
                }
                if let Some(e) = self.security.ear.as_mut() {
                    e.path = Some(p.to_path_buf());
                }
            }
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    fn open(&mut self, name: String, bytes: Vec<u8>) {
        let name = name.trim_end_matches(".fmp12").to_string();
        // Encryption at rest: the password dialog decrypts it (`security_ui.rs`).
        if fmp12::ear::is_encrypted(&bytes) {
            return self.ask_encryption_password(name, bytes);
        }
        match fmp12::File::from_bytes(bytes) {
            Ok(f) => self.open_file(name, f),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Opens a parsed file: logs in, or asks for an account.
    fn open_file(&mut self, name: String, file: fmp12::File) {
        match Database::load(&file) {
            Ok(db) => self.opened(name, db, file),
            // A protected file: the login dialog opens it (`security_ui.rs`).
            Err(fmp12::Error::LoginRequired) => self.ask_login(name, file),
            Err(e) => self.error = Some(e.to_string()),
        }
    }

    /// Shows a file once it is loaded (and its account logged in).
    fn opened(&mut self, name: String, db: Database, file: fmp12::File) {
        // LOC-01 §2.3: the file's Data entry choice sets Use System Formats.
        calc::functions::set_use_system_formats(db.system_formats_on_open());
        {
            {
                // Layouts the account has no access to are not listed.
                let layouts = db
                    .layouts
                    .iter()
                    .filter(|l| {
                        l.is_layout() && db.layout_access(l.id) != fmp12::security::NO_ACCESS
                    })
                    .cloned()
                    .collect();
                let engine = script::Engine::load(&file).ok();
                let triggers = fmp12::triggers::triggers(&file).unwrap_or_default();
                // APP-02 §2.2: « Masquer toutes les barres d'outils ».
                let hide = fmp12::triggers::file_options(file.bytes())
                    .ok()
                    .flatten()
                    .is_some_and(|o| o.flags.hide_toolbars);
                let win = script::Window {
                    name: name.clone(),
                    ..Default::default()
                };
                *self = App {
                    engine,
                    win: script::Window {
                        toolbar: win.toolbar && !hide,
                        ..win
                    },
                    doc: Some(Doc {
                        name,
                        db,
                        layouts,
                        file,
                        path: None,
                        triggers,
                        related_cache: Default::default(),
                        page_setup: Default::default(),
                    }),
                    incoming: self.incoming.clone(),
                    others: std::mem::take(&mut self.others),
                    wins: windows::State::new(),
                    // Read before a password was asked for.
                    #[cfg(not(target_arch = "wasm32"))]
                    disk: OnDisk {
                        held: None,
                        seen: self.disk.seen.take(),
                    },
                    cache_number: calc::functions::next_cache_number(),
                    ..Default::default()
                };
                calc::functions::set_cache_number(self.cache_number);
                // APP-15 v1.2 §2.6.1: the Browse ruler survives a restart.
                self.app15.ruler = prefs::get().flag(prefs::BROWSE_RULER);
                // The first window opens on File Options' "Switch to
                // layout" (else the first layout): its layout triggers,
                // then the file's OnFirstWindowOpen.
                if let Some(d) = self.doc.as_ref()
                    && let Some(i) = d
                        .triggers
                        .open_layout
                        .and_then(|id| d.layouts.iter().position(|l| l.id == id))
                {
                    self.layout = i;
                }
                self.fire(event::LAYOUT_ENTER);
                self.fire(event::MODE_ENTER);
                self.fire(event::RECORD_LOAD);
                self.fire_file(event::FIRST_WINDOW_OPEN);
                self.fire_file(event::WINDOW_OPEN);
            }
        }
    }

    /// Saves the records into a new `.fmp12` image.
    fn save(&mut self, ctx: &egui::Context) {
        self.save_to(ctx, false, None, CopyKind::Copy, true);
    }

    /// Save a Copy as with `enc` as the copy's encryption (`None`: plain);
    /// the open file keeps its own. `keep_open`: Keep Open Storage.
    pub(crate) fn save_copy_encrypted(
        &mut self,
        ctx: &egui::Context,
        enc: Option<fmp12::ear::Encryption>,
        keep_open: bool,
        target: Option<std::path::PathBuf>,
    ) {
        let Some(d) = self.doc.as_mut() else { return };
        let own = d.file.encryption().cloned();
        d.file.set_encryption(enc);
        self.save_to(ctx, true, target, CopyKind::Copy, keep_open);
        if let Some(d) = self.doc.as_mut() {
            d.file.set_encryption(own);
        }
    }

    /// [`Self::save`]; a copy goes to `target` when given (Save a Copy as
    /// with a stored path), of `kind` ([`copy_bytes`]), and a copy
    /// with encryption at rest moves open storage into secure storage
    /// unless `keep_open` ([`copy_bytes`]).
    pub(crate) fn save_to(
        &mut self,
        ctx: &egui::Context,
        as_copy: bool,
        target: Option<std::path::PathBuf>,
        kind: CopyKind,
        keep_open: bool,
    ) {
        if self.remote_save() || !self.commit_record() {
            return;
        }
        let Some(d) = self.doc.as_mut() else { return };
        // In Layout mode, saving the file saves the layout first; an open
        // Script Workspace saves its scripts.
        if let Some(ds) = self.designer.as_mut() {
            ds.apply(d);
        }
        if self.workspace.dirty
            && let Some(e) = self.engine.as_mut()
        {
            e.scripts = self.workspace.scripts.clone();
            self.workspace.dirty = false;
        }
        let _ = ctx;
        self.write(as_copy, target, kind, keep_open);
        // A saved file is in Recent (a new one was not); not at each flush.
        #[cfg(not(target_arch = "wasm32"))]
        if !as_copy
            && !self.dirty
            && let Some(p) = self.doc.as_ref().and_then(|d| d.path.as_ref())
        {
            prefs::add_recent(p);
        }
    }

    /// Whether changes reach the disk by themselves: a file opened from
    /// (or saved to) a path that could be written, on desktop. A new
    /// file, a read-only one and the browser's need Save; a hosted file
    /// is sent to its host.
    fn writable(&self) -> bool {
        cfg!(not(target_arch = "wasm32"))
            && !self.write_failed
            && !self.hosted()
            && self.doc.as_ref().is_some_and(|d| d.path.is_some())
    }

    /// FileMaker saves as it goes (STO-05 §2.2: a commit is on disk before
    /// the next user action; an open record writes nothing). Called at the
    /// end of each frame, so a burst of commits in one frame (a script
    /// loop, an import) is written once. Layout mode's and the Script
    /// Workspace's unsaved edits stay out: they are written when saved.
    /// ponytail: rewrites the whole file per flush; write only the changed
    /// pages if large files make commits slow.
    fn flush(&mut self) {
        if !self.dirty
            || self.editing.is_some()
            || !self.writable()
            || self.designer.as_ref().is_some_and(|ds| ds.changed())
        {
            return;
        }
        let error = self.error.take();
        self.write(false, None, CopyKind::Copy, true);
        if self.dirty {
            // Not written (read-only file, full disk): Close will ask.
            self.write_failed = true;
        } else {
            self.error = error;
        }
    }

    /// Writes the file as it is (or a copy), atomically: a temporary file
    /// next to the target, then renamed over it.
    fn write(
        &mut self,
        as_copy: bool,
        target: Option<std::path::PathBuf>,
        kind: CopyKind,
        keep_open: bool,
    ) {
        #[cfg(not(target_arch = "wasm32"))]
        let open = self.open_paths();
        let Some(d) = self.doc.as_mut() else { return };
        let scripts = self.engine.as_ref().map(|e| e.scripts.clone());
        let bytes = match saved_bytes(d, scripts.as_deref()) {
            Ok(b) => b,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        // A clone (Save a Copy as) has the schema and no records. A copy
        // with or without encryption at rest carries the containers kept
        // outside over as FMDeveloperTool does (new keys, open storage
        // into secure storage unless Keep Open Storage).
        let (copy, copy_db) = if as_copy {
            match copy_bytes(d, &bytes, kind, keep_open) {
                Ok(c) => c,
                Err(e) => {
                    self.error = Some(e);
                    return;
                }
            }
        } else {
            (bytes.clone(), None)
        };
        // An encrypted file is written encrypted again (FORMAT.md §17).
        let disk = d.file.to_disk(copy);
        match d.file.replaced(bytes) {
            Ok(f) => {
                // Scripts as written (steps get their parameter nodes).
                if let (Some(e), Ok(list)) = (self.engine.as_mut(), fmp12::scripts::scripts(&f)) {
                    e.scripts = list;
                    if !self.workspace.dirty {
                        self.workspace.scripts = e.scripts.clone();
                    }
                }
                d.file = f;
                // Layouts as written (new parts get their node keys).
                if let Ok(ls) = fmp12::layouts::layouts(&d.file) {
                    d.db.layouts = ls;
                    design::reload_layouts(d);
                    // Unsaved Layout mode edits (a flush) stay.
                    if let Some(ds) = self.designer.as_mut().filter(|ds| !ds.changed()) {
                        ds.reloaded(d);
                    }
                }
            }
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        }

        let bytes = match disk {
            Ok(b) => b,
            Err(e) => {
                self.error = Some(e.to_string());
                return;
            }
        };
        let file_name = format!("{}.fmp12", d.name);
        #[cfg(not(target_arch = "wasm32"))]
        {
            let target = match (&d.path, as_copy, target) {
                (_, true, Some(t)) => Some(t),
                (Some(p), false, _) if !self.write_failed => Some(p.clone()),
                _ => {
                    let t = launch::save_file(
                        rfd::FileDialog::new()
                            .add_filter("FileMaker", &["fmp12"])
                            .set_file_name(&file_name),
                    );
                    // The dialog asked before replacing what is there.
                    if t.is_some() && !as_copy {
                        self.disk.close();
                        self.disk.seen = None;
                    }
                    t
                }
            };
            let Some(t) = target else { return };
            // A copy over an open file (this one or another window's), or
            // this file over another open one, would lose that file.
            let own = d.path.as_deref();
            if windows::is_open(&open, &t) && (as_copy || own.is_none_or(|p| !same_file(p, &t))) {
                self.error = Some(windows::open_already(&t));
                return;
            }
            // The file's own pages in place (STO-05, the default); a whole
            // new file swapped in with in-place saves off. Copies, new and
            // encrypted files are always written whole.
            let own = prefs::in_place_saves()
                && !as_copy
                && d.path.as_ref() == Some(&t)
                && !d.file.is_encrypted();
            let in_place = match own {
                true => self.disk.commit(&t, &bytes),
                false => Ok(false),
            };
            let r = match in_place {
                Ok(true) => Ok(()),
                Ok(false) if as_copy => write_atomic(&t, &bytes),
                Ok(false) => self.disk.replace(&t, &bytes),
                Err(e) => Err(e),
            };
            if let Err(e) = r {
                self.error = Some(e.to_string());
                return;
            }
            if let Some(dir) = t.parent()
                && let Err(e) = copy_db
                    .as_ref()
                    .unwrap_or(&d.db)
                    .write_external_containers(dir)
            {
                self.error = Some(e.to_string());
                return;
            }
            if !as_copy {
                d.path = Some(t);
                self.write_failed = false;
            }
        }
        // In the browser, saving downloads the file.
        #[cfg(target_arch = "wasm32")]
        {
            let _ = (as_copy, target, copy_db);
            wasm_bindgen_futures::spawn_local(async move {
                if let Some(h) = rfd::AsyncFileDialog::new()
                    .set_file_name(&file_name)
                    .save_file()
                    .await
                {
                    let _ = h.write(&bytes).await;
                }
            });
        }
        // A copy leaves the file's own changes to write.
        self.dirty &= as_copy;
        self.error = None;
    }

    /// Tools › Save a Copy as XML (IO-07): the file as it would be saved,
    /// as `fmstore::xmlcopy` writes it; the open file is not written.
    /// ponytail: FileMaker's dialog options (details for analysis tools,
    /// binary data) are left off; add a dialog when they are wanted.
    fn save_xml(&mut self) {
        // IO-07 §2: files open with full access only.
        if self.doc.as_ref().is_some_and(|d| !d.db.full_access()) {
            return self.deny();
        }
        if !self.commit_record() {
            return;
        }
        let Some(d) = self.doc.as_mut() else { return };
        if let Some(ds) = self.designer.as_mut() {
            ds.apply(d);
        }
        let scripts = match (&self.engine, self.workspace.dirty) {
            (_, true) => Some(self.workspace.scripts.clone()),
            (Some(e), false) => Some(e.scripts.clone()),
            (None, false) => None,
        };
        let xml = saved_bytes(d, scripts.as_deref())
            .and_then(|b| d.file.replaced(b))
            .map_err(|e| e.to_string())
            .and_then(|f| {
                script::xmlcopy::save_as_xml(&f, &format!("{}.fmp12", d.name), false, false)
            });
        let xml = match xml {
            Ok(x) => x.into_bytes(),
            Err(e) => {
                self.error = Some(e);
                return;
            }
        };
        let name = format!("{}.xml", d.name);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(t) = rfd::FileDialog::new()
            .add_filter("XML", &["xml"])
            .set_file_name(&name)
            .save_file()
            && let Err(e) = std::fs::write(&t, &xml)
        {
            self.error = Some(e.to_string());
        }
        #[cfg(target_arch = "wasm32")]
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(h) = rfd::AsyncFileDialog::new()
                .set_file_name(&name)
                .save_file()
                .await
            {
                let _ = h.write(&xml).await;
            }
        });
    }

    /// Leaves the record being edited: commits it, or with Layout Setup's
    /// "Save record changes automatically" off asks Save / Don't Save /
    /// Cancel first (`browse::save_ui`; false: the action is not done).
    fn commit(&mut self) -> bool {
        if self.editing.is_some() && !self.auto_save() {
            self.ask_save();
            return false;
        }
        self.commit_record()
    }

    /// Commits the record being edited: runs OnRecordCommit, then field
    /// validation like FileMaker. Returns false when the trigger returns
    /// False or validation fails (with a message).
    fn commit_record(&mut self) -> bool {
        if self.editing.is_none() {
            // A new record left without typing is committed too.
            if let (Some((t, r)), Some(d)) = (self.created.take(), self.doc.as_mut()) {
                d.db.assign_serials(t, r, engine::When::Commit);
                self.committed(t);
                self.keep_sort();
            }
            return self.commit_foreign();
        }
        // OnRecordCommit runs before the commit, the record still open: a
        // False result keeps it open and uncommitted, as in FileMaker.
        let trig = self.layout_trigger(event::RECORD_COMMIT);
        if !self.run_pre(trig, Default::default()) {
            return false;
        }
        // The trigger's script may have committed or reverted it.
        let Some((t, r)) = self.editing else {
            return self.commit_foreign();
        };
        let lines = self.open_lines();
        let Some(d) = self.doc.as_mut() else {
            return true;
        };
        let own = std::iter::once((t, r)).chain(lines.iter().map(|l| (l.0, l.1)));
        let mut errs: Vec<(u32, usize, engine::Invalid)> = Vec::new();
        for (t, r) in own {
            errs.extend(d.db.validate(t, r).into_iter().map(|e| (t, r, e)));
        }
        errs.extend(d.db.validate_foreign(true));
        if errs.is_empty() {
            return self.finish_commit(t, r);
        }
        self.invalid(&errs);
        false
    }

    /// The commit of records `own` takes the records scripts left open with
    /// them: a later script's Revert Record gives none of them back.
    fn scripts_committed(&mut self, own: &[(u32, usize)]) {
        let me = self.win.id;
        if let (Some(e), Some(d)) = (self.engine.as_mut(), self.doc.as_mut())
            && e.host_committed(&mut d.db, me, own)
            && let Some(&(t, _)) = own.first()
        {
            self.committed(t);
        }
    }

    /// The alert for fields (table, record) that fail validation.
    fn invalid(&mut self, errs: &[(u32, usize, engine::Invalid)]) {
        let Some(d) = self.doc.as_ref() else { return };
        let msg: Vec<String> = errs
            .iter()
            .map(|(t, r, e)| {
                let (t, r) = (*t, *r);
                let tbl = d.db.table(t);
                // A custom message replaces FileMaker's.
                if let Some(m) = d.db.validation_message(t, r, e.field) {
                    return m;
                }
                let f = tbl.and_then(|x| x.field(e.field));
                let name = f.map_or(String::new(), |f| f.name.clone());
                let rule = match e.rule {
                    // VIS-57: the question when the user may leave it empty.
                    engine::Rule::NotEmpty if e.can_override => format!(
                        "{} {}",
                        tr("must not be empty."),
                        tr("Do you want to leave this field empty?")
                    ),
                    engine::Rule::NotEmpty => tr("must not be empty.").to_string(),
                    engine::Rule::Unique => tr("must contain a unique value.").to_string(),
                    engine::Rule::Existing => tr("must contain an existing value.").to_string(),
                    engine::Rule::Numeric => tr("must contain a number.").to_string(),
                    engine::Rule::Date => {
                        tr("must contain a date with a four-digit year.").to_string()
                    }
                    engine::Rule::Time => tr("must contain a time of day.").to_string(),
                    engine::Rule::Range => {
                        let (lo, hi) = f.and_then(|f| f.range.clone()).unwrap_or_default();
                        format!("{} {lo} – {hi}", tr("must contain a value in the range"))
                    }
                    engine::Rule::Calculation => {
                        tr("does not pass its validation calculation.").to_string()
                    }
                    engine::Rule::ValueList => {
                        tr("must contain a value from the value list.").to_string()
                    }
                    engine::Rule::MaxChars => format!(
                        "{} {}",
                        tr("must contain at most this many characters:"),
                        f.and_then(|f| f.def.max_size()).unwrap_or(0)
                    ),
                };
                format!("\u{201C}{name}\u{201D} {rule}")
            })
            .collect();
        self.alert = Some((msg.join("\n"), errs.iter().all(|e| e.2.can_override)));
    }

    /// Records of other files have changes not saved.
    pub(crate) fn foreign_pending(&self) -> bool {
        self.doc.as_ref().is_some_and(|d| d.db.foreign_pending())
    }

    /// Record `r` of table `t`, being edited, and the related records
    /// changed with it are committed: their serial numbers on commit,
    /// modification counts and place in the kept sort. False, with an
    /// alert, when another file changed with them is refused: all stay open.
    fn finish_commit(&mut self, t: u32, r: usize) -> bool {
        // Only other files' records were typed into (a portal's rows).
        let elsewhere = self.foreign_pending() && !self.dirty;
        // The other files first: refused, the record stays open.
        if !self.save_foreign() {
            return false;
        }
        let mut all = self.open_lines();
        all.push((t, r, self.created.take() == Some((t, r))));
        self.m8.lines.clear();
        self.m8.removed.clear();
        for &(at, i, new) in &all {
            let Some(d) = self.doc.as_mut() else {
                return true;
            };
            if new {
                // REC-06 §2.1: a new record's serials on commit.
                d.db.assign_serials(at, i, engine::When::Commit);
                self.committed(at);
            } else if (at, i) != (t, r) || !elsewhere {
                d.db.commit_record(at, i);
            }
        }
        self.editing = None;
        let own: Vec<(u32, usize)> = all.iter().rev().map(|x| (x.0, x.1)).collect();
        self.scripts_committed(&own);
        // APP-04 §2.2: a commit empties the field's history.
        self.edits.undo.clear();
        self.window_transaction("Modified", t, &[r]);
        self.keep_sort();
        true
    }

    /// The window as scripts see it: layout, mode, found set, record.
    fn script_window(&mut self) -> Option<script::Window> {
        let t = self.table()?;
        let found = self.found(t).clone();
        let d = self.doc.as_ref()?;
        let mut window = script::Window {
            view: self.view,
            page: self.page,
            pages: self.pages,
            saved: BTreeMap::new(),
            ..self.win.clone()
        };
        window.layout = d.layouts.get(self.layout)?.id;
        if window.name.is_empty() {
            // Get ( WindowName ) of the file's window: the file name.
            window.name = d.name.clone();
        }
        window.found = found.into();
        window.current = *self.current.get(&t).unwrap_or(&0);
        window.sorted = self.sorted.get(&t).copied().unwrap_or(false);
        window.sort = self.current_sort().iter().map(|(f, _)| *f).collect();
        window.host = script::HostInfo {
            file_name: d.name.clone(),
            file_path: d.path.as_ref().map_or_else(String::new, |p| {
                format!("file:{}", calc::functions::fm_path(p))
            }),
            file_size: d
                .path
                .as_ref()
                .and_then(|p| std::fs::metadata(p).ok())
                .map(|m| m.len()),
            quick_find: self.bar.quick.clone(),
            // Get ( RecordOpenState ): the record being edited, if current.
            record_open: match self.editing {
                Some(e)
                    if e == (
                        t,
                        window
                            .found
                            .get(window.current)
                            .copied()
                            .unwrap_or(usize::MAX),
                    ) =>
                {
                    if self.created == Some(e) {
                        1
                    } else {
                        2
                    }
                }
                _ => 0,
            },
            web_pages: webview::pages(),
            ..self.seen.clone()
        };
        // CAL-34: the field the user is in is the active field.
        if let Some((f, name, sel)) = self.focus_seen.clone() {
            window.field = Some(f);
            window.object = name;
            window.selection = sel;
        }
        // The row the user or a script (Go to Portal Row) picked.
        let row = self.active_row();
        window.portal_row = row.map_or(0, |r| r.1);
        window.portal_record = row.map(|r| r.0);
        window.mode = match self.mode() {
            Mode::Find => script::Mode::Find,
            Mode::Browse | Mode::Layout => script::Mode::Browse,
            Mode::Preview => script::Mode::Preview,
        };
        Some(window)
    }

    /// [`App::script_window`] with the found sets of the other tables, for
    /// the layouts a script goes to (SCR-11 §2.1).
    // ponytail: the app keeps one found set per table, the script engine
    // one per occurrence ([`script::Window::saved`], kept in `win`): once
    // the user changes a table's set, its occurrences share it.
    fn whole_window(&mut self) -> Option<script::Window> {
        let mut w = self.script_window()?;
        let t = self.table();
        let d = self.doc.as_ref()?;
        let db = &d.db;
        let here = (d.layouts.get(self.layout)?.table_occurrence & 0xFFF) as u32;
        // Each table's set as the last run left it: the one then shown, or
        // the last one put aside.
        let mut last: BTreeMap<u32, (u32, &Vec<usize>)> = BTreeMap::new();
        for (to, s) in in_order(&self.win.saved) {
            last.insert(s.table, (to, &s.found));
        }
        if let Some(l) = db.layouts.iter().find(|l| l.id == self.win.layout) {
            let to = (l.table_occurrence & 0xFFF) as u32;
            if let Some(b) = db.table_of(to) {
                last.insert(b.id, (to, &self.win.found));
            }
        }
        for l in &db.layouts {
            let to = (l.table_occurrence & 0xFFF) as u32;
            if to == here || w.saved.contains_key(&to) {
                continue;
            }
            let Some(b) = db.table_of(to).map(|x| x.id) else {
                continue;
            };
            let Some(found) = self.found.get(&b) else {
                continue;
            };
            let own = self.win.saved.get(&to).filter(|s| s.table == b);
            // The last one is the app's, with its current record.
            let kept = own.filter(|_| last.get(&b).is_some_and(|l| l.0 != to && l.1 == found));
            // Another occurrence of the layout's table without one takes the
            // window's when it is shown.
            if kept.is_none() && Some(b) == t {
                continue;
            }
            let set = kept.cloned().unwrap_or_else(|| {
                let sorted = self.sorted.get(&b) == Some(&true);
                let sort = self.last_sort.get(&b).filter(|_| sorted);
                std::sync::Arc::new(script::FoundState {
                    table: b,
                    found: found.clone().into(),
                    current: self.current.get(&b).copied().unwrap_or(0),
                    sorted,
                    sort: sort.map_or(Vec::new(), |s| s.iter().map(|k| k.0).collect()),
                    sorted_now: false,
                    left: script::stack_stamp(),
                })
            });
            w.saved.insert(to, set);
        }
        Some(w)
    }

    /// Takes a window's found sets back: its layout's and, of the other
    /// tables, the last one shown.
    fn take_found(&mut self, window: script::Window) {
        let t = self.table();
        for (_, s) in in_order(&window.saved).filter(|(_, s)| Some(s.table) != t) {
            self.found.insert(s.table, s.found.to_vec());
            self.current.insert(s.table, s.current);
            self.sorted.insert(s.table, s.sorted);
            self.take_sort(s.table, s.sorted.then_some(&s.sort), s.sorted_now);
        }
        if let Some(t) = t {
            self.found.insert(t, window.found.into_inner());
            self.current.insert(t, window.current);
            self.sorted.insert(t, window.sorted);
            let sort = window.sorted.then_some(&window.sort);
            self.take_sort(t, sort, window.sorted_now);
        }
        // Read once: a sort the user makes later is his.
        self.win.sorted_now = false;
        for s in self.win.saved.values_mut().filter(|s| s.sorted_now) {
            std::sync::Arc::make_mut(s).sorted_now = false;
        }
    }

    /// LAY-12 §2.4: the script's sort of table `t` (its fields; none when
    /// unsorted) is the found set's (sub-summaries in List view and
    /// Preview). `now`: a script made it, so the order is not the one the
    /// user kept.
    fn take_sort(&mut self, t: u32, sort: Option<&Vec<u32>>, now: bool) {
        if now {
            self.kept_sorts.remove(&t);
        }
        let last = self.last_sort.entry(t).or_default();
        match sort {
            None => last.clear(),
            // ponytail: `sort` has no directions; the groups only need the
            // fields.
            Some(s) if last.iter().map(|k| k.0).ne(s.iter().copied()) => {
                *last = s.iter().map(|f| (*f, Order::Ascending)).collect();
            }
            Some(_) => {}
        }
    }

    /// The active portal row: its record and row number.
    fn active_row(&mut self) -> Option<(script::PortalRecord, usize)> {
        let (pto, _, id, portal) = self.m8.portal_row?;
        let ri = self.portal_row().map(|r| r.1);
        let rec = self.current_record()?;
        let d = self.doc.as_ref()?;
        let l = d.layouts.get(self.layout)?;
        let p = l.objects.iter().find(|o| o.id == portal)?;
        let lto = (l.table_occurrence & 0xFFF) as u32;
        let found = self
            .found
            .get(&d.db.table_of(lto)?.id)
            .cloned()
            .unwrap_or_default();
        let row = script::PortalRecord {
            to: pto,
            record: id,
            portal,
            layout: l.id,
            parent: rec,
        };
        // The creation row, or a record its portal does not show (its
        // filter): still the row the script left.
        let left = (self.win.portal_record == Some(row)).then_some(self.win.portal_row);
        let n = portal_rows(d, p, lto, rec, pto, &found)
            .iter()
            .position(|&x| Some(x) == ri)
            .map(|n| n + 1)
            .or(left.filter(|n| *n > 0))?;
        Some((row, n))
    }

    /// Runs `f` with the app as script host: the window state (layout,
    /// mode, found set, record) goes in, and comes back out changed.
    fn with_host<R>(
        &mut self,
        f: impl FnOnce(&mut script::Engine, &mut AppHost) -> R,
    ) -> Option<R> {
        let mode = self.mode();
        let window = self.whole_window()?;
        let other_windows = self.other_windows();
        let open_files = self.open_paths();
        let open = self.open_ids();
        let d = self.doc.as_mut()?;
        let mut engine = self.engine.take()?;
        let before = d.related_cache.fingerprint(&d.db);
        let mut disk = std::mem::take(&mut self.steps_ui.disk);
        disk.folder = d
            .path
            .as_ref()
            .and_then(|p| p.parent().map(|x| x.to_path_buf()));
        // Steps fire triggers (`script::triggers`), except in a script a
        // trigger started (no trigger loops).
        let mut host = AppHost {
            db: &mut d.db,
            file: &d.file,
            window,
            disk,
            finds: Vec::new(),
            triggers: (!self.from_trigger).then_some(&d.triggers),
            page_setup: d.page_setup,
            other_windows,
            raised: Vec::new(),
            closed: Vec::new(),
            external: std::mem::take(&mut self.external),
            open_files,
        };
        // Step 45 works on the field history the user's typing fills.
        engine.edits = std::mem::take(&mut self.edits.undo);
        let out = f(&mut engine, &mut host);
        self.edits.undo = std::mem::take(&mut engine.edits);
        self.steps_ui.disk = host.disk;
        self.external = host.external;
        let finds = host.finds;
        let window = host.window;
        let (raised, closed) = (host.raised, host.closed);
        d.db.windows.portal_row = None;
        let row = window.portal_record.filter(|_| window.portal_row > 0);
        self.m8.portal_row = row.and_then(|p| {
            let t = d.db.table_of(p.to)?;
            Some((p.to, t.id, p.record, p.portal))
        });
        self.engine = Some(engine);
        // New Window: the window left behind keeps its sorts.
        if window.id != self.win.id {
            self.leave_sorts();
        }
        let d = self.doc.as_ref()?;
        self.view = window.view;
        (self.page, self.pages) = (window.page, window.pages);
        self.win = window.clone();
        if let Some(i) = d.layouts.iter().position(|l| l.id == window.layout) {
            self.layout = i;
        }
        self.mode = Some(match window.mode {
            script::Mode::Find => Mode::Find,
            script::Mode::Preview => Mode::Preview,
            script::Mode::Browse => Mode::Browse,
        });
        // A script run in Layout mode leaves it (LAY-12 N06: the report's
        // script from the Scripts menu). ponytail: FileMaker would ask
        // about unsaved layout changes; they are kept.
        if let Some(mut ds) = self.designer.take() {
            if ds.changed()
                && let Some(d) = self.doc.as_mut()
            {
                ds.apply(d);
            }
            self.edits.layout = Some(ds.into_history());
        }
        if mode == Mode::Find && window.mode == script::Mode::Find {
            // Requests built by the script show in the find form.
            self.requests = window
                .requests
                .iter()
                .map(|r| (r.criteria.iter().cloned().collect(), r.omit))
                .collect();
        }
        self.take_found(window);
        self.find_open(open);
        self.settle_lines();
        // FND-08: the script's Perform Finds join the recent finds (🔸
        // §5; fmstore's runtime records them too), on the layout now front.
        for (reqs, n) in finds {
            self.remember_find(None, &reqs, n);
        }
        // Only data changes need saving; a sort or a find does not.
        if self
            .doc
            .as_ref()
            .is_some_and(|d| d.related_cache.fingerprint(&d.db) != before)
        {
            self.dirty = true;
        }
        self.other_files_changed(&raised, &closed);
        Some(out)
    }

    /// Starts a script or a button step and runs it until it ends or waits.
    fn start_run(
        &mut self,
        trigger: bool,
        start: impl FnOnce(&mut script::Engine, &mut AppHost) -> script::Run,
    ) {
        if self.active.is_some() || !self.commit_record() {
            return;
        }
        self.from_trigger = trigger;
        // Tools › Script Debugger open: stop at the first step and at
        // the workspace's breakpoints.
        let debug = self
            .debugger
            .open
            .then(|| self.workspace.breakpoints.clone());
        let r = self.with_host(|e, h| {
            let mut run = start(e, h);
            if let Some(bps) = debug {
                run.set_debug(true);
                run.breakpoints = bps;
            }
            let st = run.resume(e, h, script::Answer::Start);
            (run, st)
        });
        if let Some((run, st)) = r {
            self.after(run, st, 0.0);
        }
    }

    /// A button's step, clicked in Browse mode. While a script is paused,
    /// a Perform Script button's « current script » option (LAY-02 v1.14
    /// §2.5, 16.3.2) says what becomes of it: 1 halt it, 2 exit it (its
    /// callers go on afterwards), 3 resume it after the button's script,
    /// 4 leave it paused. Other buttons, and any while a dialog waits, do
    /// nothing until the run ends.
    // ponytail: the engine has one transaction slot, so a paused script's
    // open transaction is reverted when the button's script ends; keep one
    // per run if a spec shows FileMaker keeping it.
    fn run_button(&mut self, step: fmp12::scripts::Step, now: f64) {
        let paused = matches!(
            self.active.as_ref().map(|a| &a.wait),
            Some(script::Suspend::Pause(_))
        );
        let option = (step.id == fmp12::scripts::id::PERFORM_SCRIPT).then_some(step.arg);
        match option.filter(|_| paused) {
            Some(1) => self.answer(script::Answer::Cancel, now),
            Some(o @ 2..=4) => {
                let Some(mut act) = self.active.take() else {
                    return;
                };
                if o == 2 {
                    self.with_host(|e, h| act.run.exit_paused(e, h));
                }
                self.held.push((act, o != 4));
            }
            _ => {}
        }
        self.start_run(false, |e, h| e.start_step(h, &step));
        if self.active.is_none() {
            self.unhold(now);
        }
    }

    /// The last held run back once nothing else runs: continued, or
    /// paused again.
    fn unhold(&mut self, now: f64) {
        if self.active.is_some() {
            return;
        }
        let Some((act, go_on)) = self.held.pop() else {
            return;
        };
        self.active = Some(act);
        if go_on {
            self.answer(script::Answer::Continue, now);
        }
    }

    /// Answers the waiting run and continues it.
    fn answer(&mut self, a: script::Answer, now: f64) {
        let Some(mut act) = self.active.take() else {
            return;
        };
        if let Some(st) = self.with_host(|e, h| act.run.resume(e, h, a)) {
            self.after(act.run, st, now);
        }
    }

    fn after(&mut self, run: script::Run, st: script::Status, now: f64) {
        match st {
            script::Status::Finished(o) => {
                // A user's abort (Esc, Cancel: 1) is no error to show.
                if o.last_error > 1 && o.halted {
                    self.error = Some(format!("{} {}", tr("Script error"), o.last_error));
                }
                // Other files' records the script left uncommitted: saved,
                // or the alert says why not. Under a record still open
                // they go with its commit.
                if self.editing.is_none() && self.held.is_empty() && self.foreign_pending() {
                    self.commit_foreign();
                }
                self.unhold(now);
            }
            script::Status::Suspended(wait) => {
                let inputs = match &wait {
                    script::Suspend::Dialog(d) => d.inputs.iter().map(|i| i.2.clone()).collect(),
                    _ => Vec::new(),
                };
                self.active = Some(Active {
                    run,
                    wait,
                    inputs,
                    since: now,
                });
            }
        }
    }

    /// Queues the current layout's trigger for `ev` (in the current mode).
    fn fire(&mut self, ev: u16) {
        if let Some(t) = self.layout_trigger(ev) {
            self.trigger_queue.push_back((t.script, t.parameter));
        }
    }

    /// Queues an object's trigger for `ev`.
    fn fire_object(&mut self, object: u64, ev: u16) {
        if let Some(t) = self.object_trigger(object, ev) {
            self.trigger_queue.push_back((t.script, t.parameter));
        }
    }

    /// Runs the next `FileMaker.PerformScript` call of a web viewer's page
    /// in the file and window of its web viewer (the front window when
    /// windows are embedded). 🔸 PerformScriptWithOption's option is not
    /// used: every call waits for its file's running script (option 0).
    fn web_calls(&mut self, embedded: bool) {
        let Some((vp, name, parameter)) = webview::take_call() else {
            return;
        };
        let file_root = |a: &App| egui::ViewportId::from_hash_of(("bc_file", a.wins.file));
        let found = match self.window_at(vp, egui::ViewportId::ROOT, embedded) {
            Some(w) => Some((None, w)),
            None => self
                .others
                .iter()
                .enumerate()
                .find_map(|(i, a)| Some((Some(i), a.window_at(vp, file_root(a), embedded)?))),
        };
        let Some((i, window)) = found else { return };
        let app = match i {
            None => self,
            Some(i) => match self.others.get_mut(i) {
                Some(a) => a,
                None => return,
            },
        };
        if app.active.is_some() {
            webview::put_back((vp, name, parameter));
            return;
        }
        if window != app.front_name() {
            app.select_window(&window);
        }
        if let Some(id) = app.engine.as_ref().and_then(|e| e.script_named(&name)) {
            let p = calc::Value::text(parameter);
            app.start_run(false, |e, h| e.start(h, id, Some(p)));
        }
    }

    /// Starts the next triggered script when nothing runs.
    fn run_triggers(&mut self) {
        if self.active.is_some() {
            return;
        }
        let Some((script, param)) = self.trigger_queue.pop_front() else {
            return;
        };
        let value = self.trigger_value(param);
        if let Some(e) = self.engine.as_mut() {
            e.trigger = Default::default();
        }
        self.start_run(true, |e, h| e.start(h, script, value));
    }

    /// Does `f`, with [Full Access] when `full`: what a full-access
    /// script's step leaves to the application (CAL-30 §2.3).
    fn elevated<T>(&mut self, full: bool, f: impl FnOnce(&mut App) -> T) -> T {
        let set = |app: &mut App, on| {
            if let Some(d) = app.doc.as_mut() {
                d.db.access.elevated = on;
            }
        };
        set(self, full);
        let out = f(self);
        set(self, false);
        out
    }

    /// Whether [`App::elevated`] is on: kept by a dialog the step opens.
    fn is_elevated(&self) -> bool {
        self.doc.as_ref().is_some_and(|d| d.db.access.elevated)
    }

    /// The dialog or the pause bar of the waiting script.
    fn script_wait_ui(&mut self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let mut answer = None;
        if let Some(script::Suspend::Ui(r)) = self.active.as_ref().map(|a| a.wait.clone()) {
            let full = (self.active.as_ref().zip(self.engine.as_ref()))
                .is_some_and(|(a, e)| a.run.elevates(e, &r));
            if let Some(a) = self.elevated(full, |app| app.ui_request(ctx, &r)) {
                self.answer(a, now);
            }
            return;
        }
        let user_abort = self.engine.as_ref().is_some_and(|e| e.session.user_abort);
        let Some(act) = self.active.as_mut() else {
            return;
        };
        // Esc (and Ctrl+.) halts a paused or busy script that allows user
        // abort (Allow User Abort, on by default); off, the keys do nothing.
        if user_abort
            && matches!(act.wait, script::Suspend::Pause(_) | script::Suspend::Busy)
            && ctx.input_mut(|i| {
                i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)
                    || i.consume_key(egui::Modifiers::COMMAND, egui::Key::Period)
            })
        {
            self.answer(script::Answer::Cancel, now);
            return;
        }
        let mut alert = None;
        match &act.wait {
            script::Suspend::Dialog(d) if d.account.is_some() => {
                if let Some(a) = security_ui::change_password_step_ui(ctx, d, &mut act.inputs) {
                    match a {
                        Ok(a) => answer = Some(a),
                        Err(e) => alert = Some(e),
                    }
                }
            }
            script::Suspend::Dialog(d) => {
                let d = d.clone();
                // VIS-75: a 337 px wide WPF dialog titled by the step; the
                // message in a 322 × 62 px panel (taller when it wraps
                // longer), SCR-21 v1.2 §2.3.2's inputs 1→3 stacked under
                // it, each under its label, then the buttons, 100 × 22 px,
                // button 1 (the default) on the right.
                let msg_h = wpf::wrapped_height(ctx, &d.message, 322.0).max(62.0);
                let input_h = 45.0 * d.inputs.len() as f32;
                let size = [337.0, 41.0 + msg_h + input_h];
                wpf::dialog_no_close(ctx, "script_dialog", &d.title, size, |ui| {
                    use wpf::at;
                    let o = wpf::origin(ui);
                    let r = at(o, [8.0, 39.0, 322.0, msg_h]);
                    wpf::para(ui, r, &d.message);
                    let mut y = 39.0 + msg_h;
                    for (i, (_, label, _)) in d.inputs.iter().enumerate() {
                        wpf::text(ui, o, 8.0, y + 4.0, label, wpf::INK);
                        let Some(v) = act.inputs.get_mut(i) else {
                            continue;
                        };
                        // « Use password character »: bullets, and no
                        // text for accessibility (read back as empty).
                        let pw = d.password.get(i).copied().unwrap_or(false);
                        let edit = egui::TextEdit::singleline(v)
                            .password(pw)
                            .font(chrome::font(wpf::PX))
                            .min_size(egui::vec2(322.0, 22.0));
                        let r = ui.put(at(o, [8.0, y + 20.0, 322.0, 22.0]), edit);
                        if pw {
                            hide_password_text(ui.ctx(), r.id, v.chars().count());
                        }
                        let name = label.clone();
                        ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
                        y += 45.0;
                    }
                    let enter = ui.input(|x| x.key_pressed(egui::Key::Enter));
                    for (i, b) in d.buttons.iter().enumerate() {
                        let x = 220.0 - 104.0 * i as f32;
                        let r = at(o, [x, y + 4.0, 100.0, 22.0]);
                        if wpf::button(ui, r, b, true, i == 0).clicked() || i == 0 && enter {
                            answer = Some(script::Answer::Dialog(script::DialogAnswer {
                                button: i + 1,
                                inputs: act.inputs.clone(),
                            }));
                        }
                    }
                });
            }
            script::Suspend::Pause(secs) => {
                if let Some(s) = secs {
                    if act.since == 0.0 {
                        act.since = now;
                    }
                    let left = act.since + s - now;
                    if left <= 0.0 {
                        answer = Some(script::Answer::Continue);
                    } else {
                        ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
                    }
                }
            }
            // Keys were looked at above: the run goes on next frame.
            script::Suspend::Busy => {
                answer = Some(script::Answer::Continue);
                ctx.request_repaint();
            }
            // Driven by the debugger window; Ui requests are handled above.
            script::Suspend::Breakpoint | script::Suspend::Ui(_) => {}
        }
        if let Some(e) = alert {
            self.messages.push((String::new(), e));
        }
        if let Some(a) = answer {
            self.answer(a, now);
        }
    }

    /// Tools › Data Viewer: watch expressions evaluated on the current record.
    fn data_viewer_window(&mut self, ctx: &egui::Context) {
        if !self.data_viewer {
            return;
        }
        // Evaluated like FileMaker's: in the window's context (Get
        // functions see the found set and record) with the script globals.
        let window = self.script_window();
        let other_windows = self.other_windows();
        let values: Vec<String> = match (self.doc.as_mut(), self.engine.as_mut(), window) {
            (Some(d), Some(e), Some(window)) => {
                let mut host = AppHost {
                    db: &mut d.db,
                    file: &d.file,
                    window,
                    disk: Default::default(),
                    finds: Vec::new(),
                    triggers: None,
                    page_setup: d.page_setup,
                    other_windows,
                    raised: Vec::new(),
                    closed: Vec::new(),
                    // Nothing is committed here.
                    external: Default::default(),
                    open_files: Vec::new(),
                };
                self.watches
                    .iter()
                    .map(|w| {
                        let names = script::text::Names {
                            db: host.db,
                            scripts: &e.scripts,
                        };
                        match names.compile_typed(w) {
                            Ok(c) => e.evaluate(&mut host, &c).map_or_else(
                                |code| format!("{} {code}", tr("Error")),
                                |v| v.to_text(),
                            ),
                            Err(err) => err.to_string(),
                        }
                    })
                    .collect()
            }
            _ => Vec::new(),
        };
        use crate::chrome::rgb;
        use crate::debugger::t;
        use wpf::{INK, ROW_INK, at};
        let mut open = true;
        let sel_id = egui::Id::NULL.with("dv_selected");
        let edit_id = egui::Id::NULL.with("dv_edit");
        let mut sel = ctx
            .data(|d| d.get_temp::<usize>(sel_id))
            .filter(|i| *i < self.watches.len());
        // The expression being edited: `None` a new one.
        let mut edit = ctx.data(|d| d.get_temp::<Option<usize>>(edit_id));
        let mut op: Option<char> = None;
        // VIS-60: a 367 × 268 px client area, the Watch tab.
        wpf::tool_window(
            ctx,
            DATA_VIEWER,
            tr("Data Viewer"),
            [367.0, 268.0],
            &mut open,
            |ui| {
                let o = wpf::origin(ui);
                let names = [t("Current"), t("Watch")];
                let tab = usize::from(!self.debugger.current_tab);
                let page = at(o, [11.0, 61.0, 347.0, 228.0]);
                wpf::tab_captions(ui, o, 13.0, 41.0, &names, tab);
                if let Some(i) = wpf::tabs(ui, o, 13.0, 41.0, &names, tab, page) {
                    self.debugger.current_tab = i == 0;
                }
                if self.debugger.current_tab {
                    let mut child =
                        ui.new_child(egui::UiBuilder::new().max_rect(page.shrink(12.0)));
                    self.data_viewer_current(&mut child);
                    return;
                }
                // ponytail: no authentication, so the padlock stays greyed.
                wpf::tool_button(
                    ui,
                    at(o, [324.0, 69.0, 21.0, 22.0]),
                    t("Authenticate"),
                    false,
                    [rgb(0xE3E3E3), rgb(0xADB2B5)],
                    |p, r, ink| {
                        let c = r.center();
                        let body = egui::Rect::from_center_size(
                            c + egui::vec2(0.0, 2.0),
                            egui::vec2(9.0, 7.0),
                        );
                        p.rect_filled(body, 0.0, ink);
                        p.circle_stroke(c + egui::vec2(0.0, -2.0), 3.0, (1.5, ink));
                    },
                );
                let intro = t("Watch the value of fields, variables and expressions.");
                let shown = if i18n::french() {
                    "Surveillez la valeur des rubriques, variables et\nexpressions."
                } else {
                    intro
                };
                wpf::para_lines(ui, at(o, [24.0, 70.0, 295.0, 34.0]), intro, shown);
                wpf::list_box(ui, at(o, [24.0, 105.0, 321.0, 145.0]), rgb(0xB7D9ED));
                wpf::text(ui, o, 30.0, 109.0, t("Expression"), INK);
                wpf::text(ui, o, 120.0, 109.0, t("Value"), INK);
                let list = at(o, [25.0, 126.0, 319.0, 123.0]);
                let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(list));
                rows.set_clip_rect(list);
                // ponytail: six rows show, no scroll bar; add one past six.
                for (i, w) in self.watches.iter().enumerate() {
                    let y = 127.0 + 21.0 * i as f32;
                    let row = at(o, [26.0, y, 300.0, 20.0]);
                    if wpf::row(&rows, row, ("dv_row", i)).clicked() {
                        sel = Some(i);
                    }
                    if sel == Some(i) {
                        rows.painter().rect_filled(row, 0.0, rgb(0xCBE8F6));
                    }
                    wpf::handle(&rows, at(o, [30.0, y + 2.0, 16.0, 16.0]), INK);
                    let r = at(o, [48.0, y + 2.0, 0.0, 15.0]);
                    wpf::column_cell(&rows, r, 68.0, t("Expression"), w, ROW_INK);
                    // FileMaker shows paragraph returns as the pilcrow.
                    let v = values
                        .get(i)
                        .map_or(String::new(), |v| v.replace('\r', "\u{b6}"));
                    let r = at(o, [126.0, y + 2.0, 0.0, 15.0]);
                    wpf::column_cell(&rows, r, 180.0, t("Value"), &v, ROW_INK);
                }
                // Values are evaluated each frame: nothing to refresh.
                wpf::button(
                    ui,
                    at(o, [24.0, 256.0, 115.0, 22.0]),
                    t("Refresh Values"),
                    true,
                    false,
                );
                let face = [rgb(0xDDDDDD), rgb(0x707070)];
                for (x, k, name) in [
                    (247.0, '+', t("Add Expression")),
                    (273.0, 'd', t("Duplicate Expression")),
                    (298.0, 'e', t("Edit Expression")),
                    (324.0, 'x', t("Delete Expression")),
                ] {
                    let on = k == '+' || sel.is_some();
                    let r = at(o, [x, 256.0, 21.0, 22.0]);
                    let icon = |p: &egui::Painter, r: egui::Rect, ink: egui::Color32| {
                        let ink = if k == '+' { rgb(0x2FA84F) } else { ink };
                        let c = r.center();
                        let s = egui::Stroke::new(3.0, ink);
                        match k {
                            '+' | 'd' => {
                                p.hline(c.x - 6.0..=c.x + 6.0, c.y, s);
                                p.vline(c.x, c.y - 6.0..=c.y + 6.0, s);
                            }
                            'e' => {
                                let d = egui::vec2(5.0, -5.0);
                                p.line_segment([c - d, c + d], s);
                            }
                            _ => {
                                let b = egui::Rect::from_center_size(c, egui::vec2(10.0, 12.0));
                                p.rect_stroke(b, 1.0, (1.5, ink), egui::StrokeKind::Inside);
                            }
                        }
                    };
                    if wpf::tool_button(ui, r, name, on, face, icon).clicked() {
                        op = Some(k);
                    }
                }
            },
        );
        match (op, sel) {
            (Some('+'), _) => {
                self.watch_input.clear();
                edit = Some(None);
            }
            (Some('d'), Some(i)) => self.watches.push(self.watches[i].clone()),
            (Some('e'), Some(i)) => {
                self.watch_input = self.watches[i].clone();
                edit = Some(Some(i));
            }
            (Some('x'), Some(i)) => {
                self.watches.remove(i);
                sel = None;
            }
            _ => {}
        }
        if let Some(which) = edit {
            let mut done = None;
            let shut = wpf::dialog(ctx, "dv_edit", t("Edit Expression"), [420.0, 110.0], |ui| {
                let o = wpf::origin(ui);
                wpf::text(ui, o, 12.0, 42.0, t("Expression:"), INK);
                let r = at(o, [12.0, 62.0, 397.0, 23.0]);
                let input = wpf::text_box(ui, r, &mut self.watch_input, t("Expression:"), true);
                let enter = input.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if wpf::button(ui, at(o, [254.0, 104.0, 75.0, 22.0]), "OK", true, true).clicked()
                    || enter
                {
                    done = Some(true);
                }
                if wpf::button(
                    ui,
                    at(o, [335.0, 104.0, 75.0, 22.0]),
                    tr("Cancel"),
                    true,
                    false,
                )
                .clicked()
                {
                    done = Some(false);
                }
            });
            if shut {
                done = Some(false);
            }
            if let Some(ok) = done {
                edit = None;
                let w = std::mem::take(&mut self.watch_input);
                if ok && !w.trim().is_empty() {
                    match which {
                        Some(i) if i < self.watches.len() => self.watches[i] = w,
                        _ => self.watches.push(w),
                    }
                }
            }
        }
        ctx.data_mut(|d| {
            match sel {
                Some(i) => {
                    d.insert_temp(sel_id, i);
                }
                None => {
                    d.remove_temp::<usize>(sel_id);
                }
            }
            match edit {
                Some(e) => {
                    d.insert_temp(edit_id, e);
                }
                None => {
                    d.remove_temp::<Option<usize>>(edit_id);
                }
            }
        });
        self.data_viewer = open;
    }

    /// Base table id of the current layout.
    fn table(&self) -> Option<u32> {
        let d = self.doc.as_ref()?;
        let l = d.layouts.get(self.layout)?;
        Some(d.db.table_of((l.table_occurrence & 0xFFF) as u32)?.id)
    }

    fn found(&mut self, t: u32) -> &mut Vec<usize> {
        let n = self
            .doc
            .as_ref()
            .and_then(|d| d.db.table(t))
            .map_or(0, |t| t.records.len());
        self.found.entry(t).or_insert_with(|| (0..n).collect())
    }

    /// The sort the current table's found set is in; none when it is not
    /// sorted (any more).
    fn current_sort(&self) -> &[(u32, Order)] {
        self.table()
            .filter(|t| self.sorted.get(t) == Some(&true))
            .and_then(|t| self.last_sort.get(&t))
            .map_or(&[], Vec::as_slice)
    }

    fn current_record(&mut self) -> Option<usize> {
        let t = self.table()?;
        let pos = *self.current.get(&t).unwrap_or(&0);
        self.found(t).get(pos).copied()
    }

    /// The current layout's table and current record.
    fn layout_record(&mut self) -> Option<(u32, usize)> {
        Some((self.table()?, self.current_record()?))
    }

    fn new_record(&mut self) {
        if !self.commit() {
            return;
        }
        let Some(t) = self.table() else { return };
        let Some(d) = self.doc.as_mut() else { return };
        let Some(r) = d.db.new_record(t) else {
            return;
        };
        let f = self.found(t);
        f.push(r);
        let n = f.len();
        self.current.insert(t, n - 1);
        self.created = Some((t, r));
        self.changed(t);
        // As FileMaker: typing goes into the new record's first field.
        self.find_focus = true;
        self.fire(event::RECORD_LOAD);
    }

    fn show_all(&mut self) {
        if !self.commit() {
            return;
        }
        let Some(t) = self.table() else { return };
        let pos = *self.current.get(&t).unwrap_or(&0);
        let found = self.found(t).clone();
        let Some(d) = self.doc.as_ref() else { return };
        let (_, pos) = engine::show_all(&d.db, t, &found, pos);
        // No entry is every record, in creation order.
        self.found.remove(&t);
        self.sorted.remove(&t);
        self.current.insert(t, pos);
    }

    fn enter_find(&mut self) {
        if !self.commit() || !self.mode_exit() {
            return;
        }
        self.start_find();
    }

    /// Find mode: one empty request, its first field entered.
    fn start_find(&mut self) {
        self.mode = Some(Mode::Find);
        self.find_focus = true;
        self.request.clear();
        self.omit = false;
        self.requests = vec![(BTreeMap::new(), false)];
        self.req = 0;
        self.mark_request();
        self.fire(event::MODE_ENTER);
    }

    /// Stores the edited request and switches to request `i` (a new one past the end).
    fn switch_request(&mut self, i: usize) {
        let cur = (std::mem::take(&mut self.request), self.omit);
        if self.req < self.requests.len() {
            self.requests[self.req] = cur;
        } else {
            self.requests.push(cur);
        }
        if i >= self.requests.len() {
            self.requests.push((BTreeMap::new(), false));
        }
        self.req = i.min(self.requests.len() - 1);
        (self.request, self.omit) = self.requests[self.req].clone();
        self.mark_request();
    }

    fn perform_find(&mut self) {
        self.perform_find_as(None);
    }

    /// Perform Find, recorded in the file's recent finds (FND-08 §2.2);
    /// `saved`: the saved find being run, which moves to the top.
    pub(crate) fn perform_find_as(&mut self, saved: Option<u32>) {
        if !self.commit() {
            return;
        }
        let reqs = self.requests_now();
        if let Some(n) = self.find_combined(None) {
            self.remember_find(saved, &reqs, n);
        }
    }

    /// Records › Omit Record: removes the current record from the found set.
    fn omit_record(&mut self) {
        let Some(t) = self.table() else { return };
        if !self.commit() {
            return;
        }
        let pos = *self.current.get(&t).unwrap_or(&0);
        let mut pos = pos;
        let _ = engine::omit(self.found(t), &mut pos, 1);
        self.current.insert(t, pos);
    }

    /// Records › Show Omitted Only: swaps the found set with its complement.
    fn show_omitted(&mut self) {
        let Some(t) = self.table() else { return };
        if !self.commit() {
            return;
        }
        let f = self.found(t).clone();
        let Some(d) = self.doc.as_ref() else { return };
        let omitted = engine::show_omitted(&d.db, t, &f);
        self.found.insert(t, omitted);
        self.sorted.remove(&t);
        self.current.insert(t, 0);
    }

    /// View › Layout Mode: edits a copy of the current layout.
    fn enter_layout(&mut self) {
        if self.mode() != Mode::Layout && self.doc.is_some() && !self.may_edit_layout(self.layout) {
            return self.deny();
        }
        // Phone mode: no Layout mode (no room for the inspector).
        if self.phone
            || self.mode() == Mode::Layout
            || self.remote_refuses(tr("Layout Mode"))
            || !self.commit()
            || !self.mode_exit()
        {
            return;
        }
        let Some(d) = self.doc.as_ref() else { return };
        if self.layout >= d.layouts.len() {
            return;
        }
        let kept = self.edits.layout.take();
        self.designer = Some(design::Designer::new(d, self.layout).with_history(kept));
        self.mode = Some(Mode::Layout);
    }

    /// Leaves the layout (exit, other layout, new layout): FileMaker asks
    /// whether to save the changes first.
    fn leave_layout(&mut self, then: design::Then) {
        let silent = prefs::get().flag(SAVE_LAYOUTS_SILENTLY);
        match (self.designer.as_mut(), self.doc.as_mut()) {
            // VIS-58's check box: saved without asking.
            (Some(ds), Some(d)) if ds.changed() && silent => {
                ds.apply(d);
                self.dirty = true;
                self.finish_layout(then);
            }
            (Some(ds), _) if ds.changed() => ds.ask = Some(then),
            _ => self.finish_layout(then),
        }
    }

    fn finish_layout(&mut self, then: design::Then) {
        match then {
            design::Then::Exit => {
                self.edits.layout = self.designer.take().map(|ds| ds.into_history());
                self.mode = Some(Mode::Browse);
            }
            // APP-01 §2.3: the same layout and record; Preview at page 1.
            design::Then::Find | design::Then::Preview => {
                self.edits.layout = self.designer.take().map(|ds| ds.into_history());
                if then == design::Then::Find {
                    self.start_find();
                } else {
                    self.mode = Some(Mode::Preview);
                    self.page = 0;
                    self.fire(event::MODE_ENTER);
                }
            }
            design::Then::Switch(i) if !self.may_edit_layout(i) => self.deny(),
            design::Then::Switch(i) => {
                self.layout = i;
                self.designer = self.doc.as_ref().map(|d| design::Designer::new(d, i));
            }
            // Layouts menu: written to the file (unsaved edits of the
            // current layout were saved or dropped by the question before).
            design::Then::Op(op) => {
                // The Report assistant's script is made with the layout,
                // or neither.
                if matches!(&op, design::LayoutOp::Report { def, .. } if def.script.is_some())
                    && !self.may_edit_scripts()
                {
                    return self.deny();
                }
                let Some(d) = self.doc.as_mut() else { return };
                // Layouts are made and deleted with « Tous modifiables »
                // (id 0: the set's choice for all of them), full access or not.
                d.db.access.elevated = d.db.layout_access(0) == fmp12::security::MODIFIABLE;
                let done = design::run_layout_op(d, self.layout, &op);
                d.db.access.elevated = false;
                match done {
                    Ok(i) => {
                        self.layout = i;
                        self.designer = Some(design::Designer::new(d, i));
                        self.dirty = true;
                        // LAY-12: the Report assistant's script joins the
                        // Scripts menu.
                        if let (Some(e), Ok(list)) =
                            (self.engine.as_mut(), fmp12::scripts::scripts(&d.file))
                            && list.len() != e.scripts.len()
                        {
                            e.scripts = list;
                            if !self.workspace.dirty {
                                self.workspace.scripts = e.scripts.clone();
                            }
                        }
                    }
                    Err(e) => self.error = Some(e),
                }
            }
        }
    }

    /// The menu bar; in phone mode one ☰ button with the menus inside.
    fn menu_bar(&mut self, ui: &mut egui::Ui) {
        self.track_active_field(&ui.ctx().clone());
        egui::MenuBar::new().ui(ui, |ui| {
            if self.phone {
                // ☰, drawn: egui's web fonts lack U+2630.
                let r = ui.menu_button("     ", |ui| self.menus(ui)).response;
                r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Menu"));
                let stroke = ui.style().interact(&r).fg_stroke;
                let c = r.rect.center();
                for dy in [-5.0, 0.0, 5.0] {
                    ui.painter().hline(c.x - 8.0..=c.x + 8.0, c.y + dy, stroke);
                }
            } else {
                self.menus(ui);
            }
        });
        // Dialogs the menus open (also when the ☰ menu is closed).
        let ctx = ui.ctx().clone();
        self.copy_dialog(&ctx);
        self.customize_toolbar(&ctx);
    }

    fn open_workspace(&mut self) {
        if self.engine.is_some() && !self.may_edit_scripts() {
            return self.deny();
        }
        if let Some(e) = self.engine.as_ref() {
            self.workspace.show_scripts(&e.scripts);
        }
    }

    /// The first field of the current layout's tab order, 0 without one.
    fn first_field(&self) -> Option<u64> {
        let l = self.doc.as_ref()?.layouts.get(self.layout)?;
        let field = |id: &&u64| l.objects.iter().any(|o| o.id == **id && o.kind == 1);
        Some(l.tab_order.iter().find(field).copied().unwrap_or(0))
    }

    /// Draws the current layout: form (current record), list (body part
    /// repeated per record) or table (one row per record).
    fn content(&mut self, ui: &mut egui::Ui) {
        let Some(t) = self.table() else { return };
        // The tab order's first field; when it did not take the insertion
        // point (hidden, view only), the first drawn.
        let entry = std::mem::take(&mut self.find_focus)
            .then(|| self.first_field())
            .flatten();
        ui.ctx().data_mut(|d| {
            if entry.is_some() || d.get_temp::<u64>(find_focus_id()).is_some() {
                d.insert_temp(find_focus_id(), entry.unwrap_or(0));
            }
        });
        let record = self.current_record();
        let found = self.found(t).clone();
        let pos = self.current.get(&t).copied().unwrap_or(0);
        let mode = self.mode();
        let view = self.view;
        let globals = self
            .engine
            .as_ref()
            .map(|e| e.session.globals.clone())
            .unwrap_or_default();
        let sort = self.current_sort().to_vec();
        let Some(doc) = self.doc.as_mut() else { return };
        // Layout calculations (hide, labels, portal filters) see `$$`.
        doc.db.windows.globals = globals.clone();
        doc.db.access.layout = doc.layouts.get(self.layout).map(|l| l.id);
        doc.related_cache.refresh(&doc.db);
        let Some(layout) = doc.layouts.get(self.layout).cloned() else {
            return;
        };
        if mode == Mode::Preview {
            self.pages = preview::draw(ui, doc, &layout, &found, &sort, self.page);
            self.page = self.page.min(self.pages.saturating_sub(1));
            return;
        }
        let theme = doc
            .db
            .themes
            .iter()
            .find(|x| x.number == layout.theme)
            .cloned()
            // With the styles saved in the layout itself.
            .map(|mut t| {
                let own = fmp12::theme::Theme::parse_styles(&layout.styles_raw);
                t.styles.extend(own);
                t
            });
        let looks: Vec<Look> = layout
            .objects
            .iter()
            .map(|o| {
                look::resolve(
                    theme.as_ref(),
                    &fmp12::theme::ObjectStyle::parse(&o.style_raw),
                )
            })
            .collect();
        let layout_look = look::resolve(
            theme.as_ref(),
            &fmp12::theme::ObjectStyle::of_layout(&layout),
        );
        if view == View::Table && mode == Mode::Browse {
            self.table_view(ui, t, &layout, &found, &looks);
            return;
        }
        let (btop, bh) = layout
            .parts
            .iter()
            .find(|p| p.kind == 4)
            .map_or((0.0, 0.0), |p| (p.top, p.height));
        let list = view == View::List && mode == Mode::Browse;
        // LAY-12 §2.4: List view's body rows and sub-summary bands, from
        // `flow_top`; the flowed sub-summaries show only as bands.
        let sort_fields: Vec<u32> = sort.iter().map(|k| k.0).collect();
        let sort_keys: &[(u32, Order)] = &sort;
        let flow_kept = if list {
            let shown = doc.shown(t, &found, sort_keys);
            shown.flow(&doc.db, &layout, &sort_fields)
        } else {
            std::rc::Rc::new((btop, Vec::new(), Vec::new()))
        };
        let (flow_top, flowed, flow) = (flow_kept.0, &flow_kept.1, &flow_kept.2);
        let part_h = |i: usize| layout.parts.get(i).map_or(0.0, |p| p.height);
        let body_y: Vec<f64> = flow
            .iter()
            .filter(|e| layout.parts.get(e.0).is_some_and(|p| p.kind == 4))
            .map(|e| e.2)
            .collect();
        let extra = if list {
            flow.last().map_or(0.0, |e| e.2 + part_h(e.0) - (btop + bh))
        } else {
            0.0
        };
        let height = layout
            .parts
            .iter()
            .map(|p| p.top + p.height)
            .fold(0.0, f64::max)
            + extra;
        // List view: a 3 pt margin on the left for the active record's
        // indicator (VIS-32).
        let margin = if view == View::List && mode == Mode::Browse {
            3.0
        } else {
            0.0
        };
        let (resp, painter) = ui.allocate_painter(
            Vec2::new(layout.width as f32 + margin, height as f32),
            egui::Sense::hover(),
        );
        let origin = resp.rect.min + Vec2::new(margin, 0.0);
        // The journeys find the fields' boxes from it.
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(egui::Id::NULL.with("bc_browse_origin"), origin));
        // APP-10: the empty area's menu (the objects are drawn over it).
        let area = ui.interact(
            resp.rect,
            ui.scope_id().with("bc_record_area"),
            egui::Sense::click(),
        );
        menus::context::offer(&area, || match mode {
            Mode::Browse => Some(menus::context::Target::Record),
            Mode::Find => Some(menus::context::Target::Request),
            _ => None,
        });
        // A click on the layout outside every object (drawn over it)
        // leaves the field and commits the record, as in FileMaker.
        let background_click = area.clicked() && mode == Mode::Browse;
        // Find mode keeps the layout's colours (VIS-09).
        let bg = layout_look.background.unwrap_or(Color32::WHITE);
        painter.rect_filled(resp.rect, 0.0, bg);
        // Beyond the layout's width: FileMaker's grey; the navigation
        // parts span the window (VIS-01 §5).
        let window = ui.clip_rect();
        let beyond = resp.rect.right()..=window.right().max(resp.rect.right());
        let live = matches!(mode, Mode::Browse | Mode::Find);
        if live && view != View::Table {
            ui.painter().rect_filled(
                Rect::from_x_y_ranges(beyond.clone(), resp.rect.y_range()),
                0.0,
                chrome::rgb(0xE6E6E6),
            );
        }
        // Parts below the body move down by the extra list rows.
        let shift = |y: f64| if y >= btop + bh { y + extra } else { y };
        // The navigation parts stay at the window's top and bottom while
        // the rest scrolls: each one's (top, bottom, kind, offset).
        use fmp12::layouts::part::{BOTTOM_NAVIGATION, TOP_NAVIGATION};
        let pins: Vec<(f64, f64, u64, f32)> = layout
            .parts
            .iter()
            .filter(|_| live)
            .filter_map(|p| {
                let (a, b) = (shift(p.top) as f32, shift(p.top + p.height) as f32);
                let dy = match p.kind {
                    TOP_NAVIGATION => (window.top() - origin.y - a).max(0.0),
                    BOTTOM_NAVIGATION => window.bottom() - origin.y - b,
                    _ => return None,
                };
                Some((p.top, p.top + p.height, p.kind, dy))
            })
            .collect();
        let pin = |y: f64| pins.iter().find(|x| y >= x.0 && y < x.1).map(|x| x.3);
        // Everything else is cut at the pinned parts' edges.
        let mut free = window;
        for &(a, b, k, dy) in &pins {
            if k == TOP_NAVIGATION {
                free.min.y = free.min.y.max(origin.y + shift(b) as f32 + dy);
            } else {
                free.max.y = free.max.y.min(origin.y + shift(a) as f32 + dy);
            }
        }
        let full = painter.clone();
        let painter = painter.with_clip_rect(free);
        for (pi, p) in layout.parts.iter().enumerate() {
            if flowed.contains(&pi) {
                continue;
            }
            let pinned = pin(p.top);
            let (painter, dy) = match pinned {
                Some(dy) => (&full, dy),
                None => (&painter, 0.0),
            };
            if live {
                let pl = look::resolve(
                    theme.as_ref(),
                    &fmp12::theme::ObjectStyle::parse(&p.style_raw),
                );
                // A pinned part hides what scrolls under it.
                if let Some(c) = pl.background.or(pinned.map(|_| bg)) {
                    let (top, bottom) = if p.kind == 4 {
                        (p.top.min(flow_top), p.top + p.height + extra)
                    } else {
                        (shift(p.top), shift(p.top + p.height))
                    };
                    let r = Rect::from_min_max(
                        origin + Vec2::new(0.0, top as f32 + dy),
                        origin + Vec2::new(layout.width as f32, bottom as f32 + dy),
                    );
                    painter.rect_filled(r, 0.0, c);
                    if pinned.is_some() && pl.background.is_some() {
                        let r = Rect::from_x_y_ranges(beyond.clone(), r.y_range());
                        ui.painter().rect_filled(r, 0.0, c);
                    }
                }
            }
            let y = origin.y + shift(p.top + p.height) as f32 + dy;
            painter.line_segment(
                [
                    Pos2::new(origin.x, y),
                    Pos2::new(origin.x + layout.width as f32, y),
                ],
                Stroke::new(0.5, Color32::from_gray(210)),
            );
        }
        // Only the rows in sight are drawn, with some around them: what
        // overflows its row (turned objects), the next row a Tab enters.
        let near = {
            let sizes = layout.objects.iter().map(|o| layout.absolute(o));
            let over = sizes
                .map(|b| (b.right - b.left).max(b.bottom - b.top))
                .fold(bh, f64::max)
                + bh;
            let y = |y: f32| f64::from(y - origin.y);
            let a = flow.partition_point(|e| e.2 + part_h(e.0) < y(free.top()) - over);
            let b = flow.partition_point(|e| e.2 <= y(free.bottom()) + over);
            a..b.max(a)
        };
        // The sub-summary bands' backgrounds.
        let bands = flow[near.clone()].iter();
        for &(pi, _, y) in bands.filter(|e| flowed.contains(&e.0)) {
            let p = &layout.parts[pi];
            let pl = look::resolve(
                theme.as_ref(),
                &fmp12::theme::ObjectStyle::parse(&p.style_raw),
            );
            let r = Rect::from_min_size(
                origin + Vec2::new(0.0, y as f32),
                Vec2::new(layout.width as f32, p.height as f32),
            );
            painter.rect_filled(r, 0.0, pl.background.unwrap_or(bg));
        }
        // List view: the current record's band highlighted, with
        // FileMaker's dark bar on its left; a click selects a record.
        let mut clicked_row = None;
        if list && bh > 0.0 && !body_y.is_empty() {
            let band = |i: usize| {
                Rect::from_min_size(
                    origin + Vec2::new(0.0, body_y[i.min(body_y.len() - 1)] as f32),
                    Vec2::new(layout.width as f32, bh as f32),
                )
            };
            let cur = band(pos);
            painter.rect_filled(cur, 0.0, chrome::rgb(0xEBF2F9));
            // Layout Setup › "Show current record indicator in List view":
            // a black bar filling the left margin.
            let bar = Rect::from_min_size(
                cur.min - Vec2::new(margin, 0.0),
                Vec2::new(margin, cur.height()),
            );
            if layout_setup::record_indicator(&layout) {
                painter.rect_filled(bar, 0.0, Color32::BLACK);
            }
            chrome::region(ui, bar.intersect(window), tr("Left margin"));
            if let Some(g) =
                ui.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed()))
                && ui.ctx().layer_id_at(g) == Some(ui.layer_id())
                && let p = phone::to_global(ui).inverse() * g
                && resp.rect.contains(p)
                && free.contains(p)
            {
                let y = (p.y - origin.y) as f64;
                clicked_row = body_y.iter().position(|t| y >= *t && y < t + bh);
            }
        }
        let layout_to = (layout.table_occurrence & 0xFFF) as u32;
        // The active record: the one being edited or with a field entered.
        let active = self
            .editing
            .or_else(|| {
                toolbar::last_focus(ui.ctx())
                    .filter(|f| ui.memory(|m| m.has_focus(f.id)))
                    .and_then(|f| f.record)
                    .map(|r| (r.0, r.1))
            })
            .filter(|a| a.0 == t)
            .map(|a| a.1);
        // The rows drawn: the current record's and the active one's too,
        // wherever they are (egui takes the focus from an editor not shown).
        let drawn_rows: Vec<(usize, usize, f64)> = {
            let kept = |r: Option<usize>| {
                let i = r.and_then(|r| found.iter().position(|x| *x == r))?;
                // The body comes last among the entries of a record.
                let k = flow.partition_point(|e| e.1 <= i).checked_sub(1)?;
                (!near.contains(&k)).then_some(flow[k])
            };
            let (cur, act) = (kept(record), kept(active.filter(|a| Some(*a) != record)));
            let mut v: Vec<_> = flow[near.clone()]
                .iter()
                .copied()
                .chain(cur)
                .chain(act)
                .collect();
            v.sort_by_key(|e| e.1);
            v
        };
        let row_ctx = |rec: Option<usize>| {
            let (frames, plain) = if mode == Mode::Browse {
                let list = view == View::List;
                layout_setup::field_marks(layout.options, list, rec, active, record)
            } else {
                (false, false)
            };
            DrawCtx {
                table: t,
                mode,
                frames,
                plain,
                record: rec,
                current: rec == record,
                globals: &globals,
                layout_to,
                found: &found,
                sort: sort_keys,
            }
        };
        let by_id: BTreeMap<u64, usize> = layout
            .objects
            .iter()
            .enumerate()
            .map(|(i, o)| (o.id, i))
            .collect();
        let ancestors = |o: &fmp12::layouts::LayoutObject| {
            let mut v = Vec::new();
            let mut p = o.parent;
            while let Some(id) = p {
                let Some(&i) = by_id.get(&id) else { break };
                v.push(&layout.objects[i]);
                p = layout.objects[i].parent;
            }
            v
        };
        // Front panel of each tab control: the user's choice, else field 6, else the first panel.
        let front = |tc: &fmp12::layouts::LayoutObject, tabs: &BTreeMap<u64, u64>| {
            tabs.get(&tc.id).copied().or(tc.active_child).or_else(|| {
                layout
                    .objects
                    .iter()
                    .find(|x| x.parent == Some(tc.id) && x.kind == 12)
                    .map(|x| x.id)
            })
        };
        // In a panel that is not the front one.
        let behind = |o: &fmp12::layouts::LayoutObject, tabs: &BTreeMap<u64, u64>| {
            ancestors(o).iter().any(|a| {
                a.kind == 12
                    && a.parent
                        .and_then(|tc| by_id.get(&tc))
                        .is_some_and(|&i| front(&layout.objects[i], tabs) != Some(a.id))
            })
        };
        let mut clicked_tab = None;
        // Portal rows drawn: (occurrence, table, record id).
        let mut rows_shown: Vec<(u32, u32, u32, u64)> = Vec::new();
        // A field of the layout's own record entered: no portal row is active.
        if toolbar::last_focus(ui.ctx())
            .filter(|f| ui.memory(|m| m.has_focus(f.id)))
            .and_then(|f| f.record)
            .is_some_and(|f| f.0 == t)
        {
            self.m8.portal_row = None;
        }
        let tabs_before = self.tabs.clone();
        let browse = mode == Mode::Browse;
        let mut tabbed = false;
        if browse {
            let oc = objects::context(t, layout_to, record);
            let (tabs, open) = (&self.tabs, self.objs.popover);
            tabbed = objects::tab_navigation(ui, &layout, &mut self.objs, |o| {
                use fmstore::layouts::FieldEntry;
                print::objects::hidden(&doc.db, o, oc)
                    || behind(o, tabs)
                    || objects::popover_of(&layout, o).is_some_and(|p| open != Some(p))
                    || o.button.is_some()
                    || FieldEntry::of(o.field_flags, false) == FieldEntry::ViewOnly
                    || !tab_stop(doc, o, ancestors(o), (t, layout_to, record), &found)
            });
        }
        // The object list runs front to back: paint it in reverse (the open
        // popover last). A portal queues its objects once per row, right
        // after itself, through the same steps.
        let order = objects::paint_order(&layout, &self.objs);
        let mut queue: std::collections::VecDeque<(usize, Option<PortalRow>)> =
            order.iter().map(|&i| (i, None)).collect();
        while let Some((i, prow)) = queue.pop_front() {
            let (o, lk) = (&layout.objects[i], &looks[i]);
            let anc = ancestors(o);
            // Hidden behind another tab, or drawn by its portal.
            let hidden = behind(o, &self.tabs);
            // Panels are drawn by their tab control; portal rows by their portal.
            if hidden || o.kind == 12 || prow.is_none() && anc.iter().any(|a| a.kind == 9) {
                continue;
            }
            let ab = layout.absolute(o);
            let pinned = pin(ab.top);
            // A pinned part's objects are not cut by its own edges.
            ui.set_clip_rect(if pinned.is_some() { window } else { free });
            let in_body = ab.top >= btop && ab.top < btop + bh;
            // In List view an object of the body or of a flowed
            // sub-summary is drawn in each of its part's rows.
            let in_flow = flowed.iter().copied().find(|&i| {
                let p = &layout.parts[i];
                ab.top >= p.top && ab.top < p.top + p.height
            });
            let instances: Vec<(f64, Option<usize>)> = if let Some(w) = prow {
                vec![(w.dy, w.rec)]
            } else if list && (in_body || in_flow.is_some()) {
                let (part, top) = match in_flow {
                    Some(i) => (i, layout.parts[i].top),
                    None => (usize::MAX, btop),
                };
                drawn_rows
                    .iter()
                    .filter(|e| e.0 == part || part == usize::MAX && layout.parts[e.0].kind == 4)
                    .map(|e| (e.2 - top, found.get(e.1).copied()))
                    .collect()
            } else if in_body {
                vec![(0.0, record)]
            } else {
                let dy = pinned.unwrap_or(0.0) as f64;
                vec![(shift(ab.top) - ab.top + dy, record)]
            };
            // A portal row's object: its calculations in the row's record.
            let (ct, cto) = prow.map_or((t, layout_to), |w| (w.table, w.to));
            let dx = prow.map_or(0.0, |w| w.dx);
            let painter = if pinned.is_some() { &full } else { &painter };
            let painter = prow.map_or_else(|| painter.clone(), |w| painter.with_clip_rect(w.clip));
            for (dy, rec) in instances {
                let r = Rect::from_min_max(
                    origin + Vec2::new(ab.left as f32 + dx, (ab.top + dy) as f32),
                    origin + Vec2::new(ab.right as f32 + dx, (ab.bottom + dy) as f32),
                );
                // The layout's record (a portal row's record is `rec`).
                let lrec = prow.map_or(rec, |w| w.outer);
                let owner = |doc: &Doc| match prow {
                    Some(w) => Some((w.table, w.rec)),
                    None => owner_of(doc, o, t, layout_to, rec),
                };
                let oc = objects::context(ct, cto, rec);
                let find = mode == Mode::Find;
                // The conditions' context: in Find mode no record is
                // behind the request (LAY-05 v1.2).
                let cc = objects::context(ct, cto, if find { None } else { rec });
                let skip = if browse {
                    objects::skipped(doc, &layout, o, &self.objs, &self.tabs, oc)
                } else {
                    o.kind == fmp12::layouts::kind::SLIDE_PANEL
                        || objects::popover_of(&layout, o)
                            .is_some_and(|p| self.objs.popover != Some(p))
                        || find && objects::hidden_in_find(&doc.db, &layout, o, cc)
                };
                if skip {
                    continue;
                }
                // LAY-06 v1.7: a rotated object is drawn turned, text
                // included. v1.8 (V30): a field turned by quarters takes
                // clicks in its rotated rectangle; while it is edited it is
                // drawn unrotated at that rectangle's top-left, the
                // rectangle outlined in dots.
                let rotated = r;
                let turned = (browse && prow.is_none())
                    .then(|| turned_field(ui, doc, o, (t, layout_to, rec), r))
                    .flatten();
                let editing = turned
                    .as_ref()
                    .is_some_and(|(ids, ..)| ids.iter().any(|id| ui.memory(|m| m.has_focus(*id))));
                let (r, _turn) = match &turned {
                    Some((_, _, size)) if editing => {
                        let (a, b, c, d) = (
                            r.left_top(),
                            r.right_top(),
                            r.right_bottom(),
                            r.left_bottom(),
                        );
                        let dots = Stroke::new(1.0, Color32::from_gray(90));
                        painter.extend(egui::Shape::dotted_line(
                            &[a, b, c, d, a],
                            dots.color,
                            3.0,
                            0.5,
                        ));
                        (Rect::from_min_size(r.min, *size), None)
                    }
                    _ => display::Turn::start(&painter, o, r),
                };
                // LAY-04 v1.2 §2.6: the object's own hover, pressed and
                // focus rules (a button's from its theme and style too).
                let state = browse
                    .then(|| object_state(ui, doc, theme.as_ref(), o, (ct, cto, rec), r))
                    .flatten();
                // LAY-05 v1.2 §2.5: conditional formatting applies in
                // Find mode too, `Self` being the typed request; it stays
                // on in the state (its rules are the object's own normal
                // ones, over the theme's and style's state rules).
                let cond_look;
                let lk = if (browse || find) && !o.conditions.is_empty() {
                    let v = if find {
                        objects::request_value(&doc.db, o, t, &self.request)
                    } else {
                        objects::object_value(doc, o, owner(doc))
                    };
                    let s = state.as_ref().map_or(fmp12::theme::NORMAL, |s| s.0);
                    cond_look = objects::conditional_look(doc, theme.as_ref(), o, &v, cc, s);
                    &cond_look
                } else if let Some((s, style)) = &state {
                    cond_look = look::resolve_in(theme.as_ref(), style, *s);
                    &cond_look
                } else {
                    lk
                };
                match o.kind {
                    // Popovers, slide controls, web viewers, charts and
                    // buttons: the app's own painting (not in LAY-08's
                    // display list yet).
                    14 => objects::popover_button(ui, &painter, doc, o, lk, r, &mut self.objs, oc),
                    15 => objects::popover(ui, &painter, doc, o, lk, r, &mut self.objs, oc),
                    16 => objects::slide_control(ui, &painter, &layout, o, lk, r, &mut self.tabs),
                    13 if objects::web_viewer(
                        ui,
                        &painter,
                        doc,
                        o,
                        lk,
                        r,
                        &mut self.objs,
                        oc,
                        (browse
                            || mode == Mode::Find
                                && o.external
                                    .is_some_and(|e| e.1 & fmp12::layouts::web::FIND_MODE != 0))
                        .then_some((layout.id, o.id, dy as i64)),
                    ) => {}
                    // Tab control: one clickable tab per panel. The app's own
                    // painting: tab panels are not in LAY-08's display list.
                    11 => {
                        lk.paint_box(&painter, r);
                        let active = front(o, &self.tabs);
                        let mut x = r.left();
                        let mut panels: Vec<_> = layout
                            .objects
                            .iter()
                            .filter(|p| p.parent == Some(o.id))
                            .collect();
                        // In the order and at the place of their tabs (offset,
                        // width); a panel without them after the others.
                        panels.sort_by_key(|p| (p.tab.is_none(), p.tab.map(|t| t.0), p.id));
                        for p in panels {
                            let label = p.text.clone().unwrap_or_default();
                            let w = (label.chars().count() as f32 * 8.0 + 32.0).max(60.0);
                            let (tx, w) = match p.tab {
                                Some((off, tw)) if tw > 0 => (r.left() + off as f32, tw as f32),
                                _ => (x, w),
                            };
                            let tab =
                                Rect::from_min_size(egui::pos2(tx, r.top()), Vec2::new(w, 30.0));
                            let on = active == Some(p.id);
                            painter.rect_filled(
                                tab,
                                0.0,
                                if on {
                                    Color32::WHITE
                                } else {
                                    Color32::from_gray(232)
                                },
                            );
                            painter.rect_stroke(
                                tab,
                                0.0,
                                Stroke::new(1.0, Color32::from_gray(200)),
                                StrokeKind::Inside,
                            );
                            painter.text(
                                tab.center(),
                                egui::Align2::CENTER_CENTER,
                                &label,
                                lk.font(),
                                Color32::from_gray(if on { 20 } else { 110 }),
                            );
                            let id = ui.scope_id().with(("tab", o.id, p.id));
                            let hit = ui.interact(tab, id, egui::Sense::click());
                            // Named (screen readers, UI tests), as FileMaker's tabs.
                            hit.widget_info(|| {
                                egui::WidgetInfo::selected(egui::Role::Tab, true, on, &label)
                            });
                            if hit.clicked() {
                                clicked_tab = Some((o.id, p.id));
                            }
                            x = tab.right();
                        }
                    }
                    // Portal (LAY-08 §2.6): its box and row bands from the
                    // display list, then one row per related record.
                    9 => {
                        use fmp12::layouts::portal_flags as pf;
                        chrome::object_node(ui, doc, o, lk, r);
                        display::draw(&painter, o, lk, r, None, true);
                        let Some((pto, nrows, first)) = o.portal else {
                            continue;
                        };
                        let pto = (pto & 0xFFF) as u32;
                        let Some(ptable) = doc.db.table_of(pto).map(|x| x.id) else {
                            continue;
                        };
                        let related = match (mode, rec) {
                            (Mode::Browse, Some(rr)) => {
                                portal_rows(doc, o, layout_to, rr, pto, &found)
                            }
                            _ => Vec::new(),
                        };
                        let nrows = nrows.max(1) as usize;
                        let mut skip = first.saturating_sub(1) as usize;
                        let creates = rec
                            .filter(|_| mode == Mode::Browse)
                            .filter(|_| doc.db.creates_related(layout_to, pto).is_some());
                        // The rows scrolled past, up to the last one.
                        let row = if list { rec.unwrap_or(0) } else { 0 };
                        let key = (layout.id, o.id, row);
                        let all = related.len() + usize::from(creates.is_some());
                        let max = all.saturating_sub(skip + nrows) as f32;
                        let past = self.m8.portal_scroll.get(&key).copied();
                        let (mut past, wanted) = past
                            .filter(|p| p.0 == rec || o.portal_flags & pf::NO_RESET != 0)
                            .map_or((0.0, None), |p| (p.1.min(max), p.2));
                        // The field edited in it was left for this scroll,
                        // unless its entry was refused or a trigger kept it.
                        let refused = entry_refused(ui.ctx());
                        let focus = objects::focus_id();
                        let kept = refused || ui.data(|d| d.get_temp::<u64>(focus)).is_some();
                        if let Some(to) = wanted.filter(|_| !kept) {
                            past = to.min(max);
                        }
                        let mut wanted = None;
                        skip += past.round() as usize;
                        // The empty last row of a relationship that creates
                        // records: typing in it creates one.
                        let new_row = creates
                            .map(|_| related.len().saturating_sub(skip))
                            .filter(|n| *n < nrows);
                        // Equal rows inside the border.
                        let bw = display::style(lk, o.kind).border.map_or(0.0, |s| s.width);
                        let row_h = (o.bounds.bottom - o.bounds.top - 2.0 * bw) / nrows as f64;
                        // Windows' scroll column; the rows' fields are cut
                        // at its edge (VIS-01 §6).
                        let rows_right = chrome::portal_bar(&painter, o, r, bw as f32);
                        // 🔸 Without the scroll bar option FileMaker's wheel
                        // was not observed: such a portal stays as it is.
                        if mode == Mode::Browse && o.portal_flags & pf::SCROLL_BAR != 0 {
                            let by = portal_scrolled(ui, o.id, r, rows_right, row_h as f32, max);
                            let to = (past + by).clamp(0.0, max);
                            if to != past && !refused {
                                // The field being edited in it is left first,
                                // this frame; its row goes on the next.
                                if let Some(f) = toolbar::last_focus(ui.ctx())
                                    && f.record.is_some_and(|x| x.0 == ptable)
                                    && ui.memory(|m| m.has_focus(f.id))
                                {
                                    ui.memory_mut(|m| m.surrender_focus(f.id));
                                    wanted = Some(to);
                                } else {
                                    past = to;
                                }
                                ui.ctx().request_repaint();
                            }
                        }
                        self.m8.portal_scroll.insert(key, (rec, past, wanted));
                        let painter = painter.with_clip_rect(Rect::from_x_y_ranges(
                            r.left()..=rows_right,
                            r.y_range(),
                        ));
                        let children: Vec<usize> = layout
                            .objects
                            .iter()
                            .enumerate()
                            .filter(|(_, c)| c.parent == Some(o.id))
                            .map(|(i, _)| i)
                            .collect();
                        let inside: Vec<usize> = order
                            .iter()
                            .copied()
                            .filter(|&j| ancestors(&layout.objects[j]).iter().any(|a| a.id == o.id))
                            .collect();
                        let mut jobs = Vec::new();
                        for row in 0..nrows {
                            let related_rec = related.get(skip + row).copied();
                            // Rows start inside the border, their objects too.
                            let y0 = r.top() + (bw + row as f64 * row_h) as f32;
                            let child_rect = |c: &fmp12::layouts::LayoutObject| {
                                Rect::from_min_size(
                                    egui::pos2(
                                        r.left() + (bw + c.bounds.left) as f32,
                                        y0 + c.bounds.top as f32,
                                    ),
                                    Vec2::new(
                                        (c.bounds.right - c.bounds.left) as f32,
                                        (c.bounds.bottom - c.bounds.top) as f32,
                                    ),
                                )
                            };
                            // Find mode: the first row takes criteria.
                            let rr = match (related_rec, rec) {
                                (Some(rr), _) => Some(rr),
                                (None, _) if mode == Mode::Find && row == 0 => None,
                                (None, Some(from)) if new_row == Some(row) => {
                                    for &ci in &children {
                                        let c = &layout.objects[ci];
                                        let made = new_portal_row(
                                            ui,
                                            doc,
                                            c,
                                            &looks[ci],
                                            child_rect(c),
                                            (o.id, layout_to, from, pto),
                                            related.is_empty(),
                                        );
                                        match made {
                                            Some(true) => typed(ui, ptable, &mut self.dirty),
                                            Some(false) => self.messages.push((
                                                String::new(),
                                                tr("This operation could not be completed because the target field is not modifiable.")
                                                    .to_string(),
                                            )),
                                            None => {}
                                        }
                                    }
                                    continue;
                                }
                                (None, _) => continue,
                            };
                            // APP-07 §2.2: a click outside the row's fields selects it.
                            let rid =
                                rr.and_then(|x| Some(doc.db.table(ptable)?.records.get(x)?.id));
                            if let Some(id) = rid.filter(|_| mode == Mode::Browse) {
                                let band = Rect::from_min_size(
                                    egui::pos2(r.left(), y0),
                                    Vec2::new(r.width(), row_h as f32),
                                );
                                if self.m8.portal_row == Some((pto, ptable, id, o.id)) {
                                    let tint = Color32::from_rgba_unmultiplied(0, 90, 180, 40);
                                    painter.rect_filled(band, 0.0, tint);
                                }
                                let sense = egui::Sense::click();
                                let key = ui.scope_id().with(("portal_row", o.id, id));
                                if ui.interact(band, key, sense).clicked() {
                                    ui.memory_mut(|m| {
                                        if let Some(f) = m.focused() {
                                            m.surrender_focus(f);
                                        }
                                    });
                                    self.m8.portal_row = Some((pto, ptable, id, o.id));
                                    // A master-detail row makes its record the current one.
                                    if pto == layout_to {
                                        clicked_row = found.iter().position(|&x| Some(x) == rr);
                                    }
                                }
                            }
                            // Every object inside the portal, in this row's
                            // record, after the row bands (a button wins
                            // over the band's click).
                            let w = PortalRow {
                                dx: bw as f32,
                                dy: dy + bw + row as f64 * row_h,
                                table: ptable,
                                to: pto,
                                rec: rr,
                                outer: rec,
                                id: rid.map(|id| (pto, ptable, id, o.id)),
                                clip: painter.clip_rect(),
                            };
                            jobs.extend(inside.iter().map(|&j| (j, Some(w))));
                            // The row whose field has the focus is the active
                            // one, in the portal holding that field: another
                            // may show the same record.
                            let id = rid;
                            let focus = toolbar::last_focus(ui.ctx())
                                .filter(|f| ui.memory(|m| m.has_focus(f.id)))
                                .filter(|f| {
                                    let Some((ft, r, key)) = f.record else {
                                        return false;
                                    };
                                    let rep = engine::split_rep_key(key).1;
                                    let id = |j: usize| {
                                        let o = layout.objects[j].id;
                                        ui.scope_id().with(("field", o, r, rep))
                                    };
                                    (ft, Some(r)) == (ptable, rr)
                                        && inside.iter().any(|&j| id(j) == f.id)
                                });
                            if let Some(id) = id {
                                if let Some(f) = focus {
                                    self.m8.portal_row = Some((pto, ptable, id, o.id));
                                    // A master-detail row's field just entered
                                    // (not merely still focused, or record
                                    // navigation would be undone): its record
                                    // is the current one.
                                    let entered = f.id.with("entered");
                                    if pto == layout_to
                                        && ui.data_mut(|d| d.remove_temp::<bool>(entered)).is_some()
                                    {
                                        clicked_row = found.iter().position(|&x| Some(x) == rr);
                                    }
                                }
                                rows_shown.push((pto, ptable, id, o.id));
                            }
                        }
                        for j in jobs.into_iter().rev() {
                            queue.push_front(j);
                        }
                    }
                    13 if prow.is_none()
                        && chart::draw(ui.ctx(), &painter, doc, &layout, o, r, &found, rec) => {}
                    _ => {
                        let text = o
                            .label
                            .as_ref()
                            .map(|l| doc.db.eval_tokens(l, ct, cto, rec).to_text());
                        if let Some(step) = o.button.as_ref().filter(|_| mode == Mode::Browse) {
                            let id = ui.scope_id().with(("button", o.id, rec));
                            let b = ui.interact(r, id, egui::Sense::click());
                            // Screen readers (and UI tests) see it by its
                            // label, else its text, else its name.
                            let label = text.as_deref().or(o.text.as_deref());
                            let label = label.filter(|s| !s.is_empty()).unwrap_or(&o.name);
                            b.widget_info(|| {
                                egui::WidgetInfo::labeled(egui::Role::Button, true, label)
                            });
                            let cursor = if o.arrow_cursor {
                                egui::CursorIcon::Default
                            } else {
                                egui::CursorIcon::PointingHand
                            };
                            if b.on_hover_cursor(cursor).clicked() {
                                // A button in a portal row makes the row active.
                                if let Some(id) = prow.and_then(|w| w.id) {
                                    self.m8.portal_row = Some(id);
                                    if id.0 == layout_to {
                                        clicked_row = found.iter().position(|&x| Some(x) == rec);
                                    }
                                }
                                self.pending_step = Some(step.clone());
                            }
                        }
                        let icon =
                            o.kind == 10 && svg::button_icon(o, &[&doc.db.pictures]).is_some();
                        if o.label.is_some() && matches!(o.kind, 10 | 18) || icon {
                            // An icon button's label is its text when it
                            // has no label calculation.
                            let text = text.or_else(|| o.text.clone()).unwrap_or_default();
                            lk.paint_box(&painter, r);
                            objects::segment_highlight(&painter, &layout, o, r);
                            let w = (o.bounds.right - o.bounds.left) as f32;
                            let scale = if w > 0.0 { r.width() / w } else { 1.0 };
                            svg::paint_button(
                                ui.ctx(),
                                &painter,
                                lk,
                                o,
                                &[&doc.db.pictures],
                                r,
                                scale,
                                &text,
                            );
                            continue;
                        }
                        if o.text
                            .as_ref()
                            .is_some_and(|x| x.contains("<<") || x.contains("{{"))
                            || !o.text_runs.is_empty()
                        {
                            let live = o.live_text();
                            draw_text(&painter, o, lk, r, |s| {
                                if !live {
                                    return s.to_string();
                                }
                                // LAY-09 §2.2 (M02, M03), v1.11 §2.1.3–
                                // §2.1.4: symbols (the page number `?`)
                                // and layout calculations.
                                let s = s.replace("{{1015}}", "?");
                                let found = engine::FoundSet {
                                    table: t,
                                    records: &found,
                                    sort: &[],
                                };
                                let s = print::placeholders(&doc.db, o, &s, cto, rec, Some(found));
                                merge_fields(doc, &globals, &s, o.merges_names(), cto, rec)
                            });
                            continue;
                        }
                        let owner = owner(doc);
                        let events = self.obj_events.len();
                        draw_object(
                            ui,
                            &painter,
                            doc,
                            &row_ctx(lrec),
                            o,
                            lk,
                            r,
                            owner,
                            &mut self.request,
                            &mut self.dirty,
                            &mut self.obj_events,
                        );
                        let mut new = self.obj_events[events..].iter();
                        if new.any(|e| e.1 == event::OBJECT_ENTER) {
                            self.m8.entered_row = prow.and_then(|w| w.id);
                        }
                    }
                }
                // V30: over the field's own widgets, a click in the
                // unrotated frame only does nothing, one in the rotated
                // rectangle enters the field.
                if let Some((_, click, _)) = turned.filter(|_| !editing) {
                    let id = ui.scope_id().with(("turned", o.id, rec));
                    ui.interact(r, id.with(0), egui::Sense::click());
                    let hit = ui.interact(rotated, id.with(1), egui::Sense::click());
                    if hit.clicked() {
                        ui.memory_mut(|m| m.request_focus(click));
                        // V32: where the insertion point goes (`draw_field`).
                        if let Some(p) = hit.interact_pointer_pos() {
                            ui.data_mut(|d| d.insert_temp(click.with("click_at"), p));
                        }
                    }
                }
            }
        }
        ui.set_clip_rect(window);
        if let Some(i) = clicked_row.filter(|i| *i != pos) {
            self.go_to(i);
        }
        if let Some((tc, p)) = clicked_tab {
            self.tabs.insert(tc, p);
        }
        // A script waiting keeps its row, even of a portal not drawn (a
        // back tab panel): its next Go to Portal Row goes on from there.
        if self.active.is_none() && self.m8.portal_row.is_some_and(|p| !rows_shown.contains(&p)) {
            self.m8.portal_row = None;
        }
        self.panel_switches(&tabs_before);
        if background_click && self.editing.is_some() {
            if let Some(id) = ui.memory(|m| m.focused()) {
                ui.memory_mut(|m| m.surrender_focus(id));
            }
            self.commit();
        }
        // Tab's field did not take the focus: no later one has it.
        if tabbed {
            objects::focus_taken(ui.ctx());
        }
        if browse {
            objects::close_popover_on_click(ui, &mut self.objs);
            // Going to another layout (a button in the popover) closes it.
            if self
                .objs
                .popover
                .is_some_and(|p| !layout.objects.iter().any(|o| o.id == p))
            {
                self.objs.popover = None;
            }
            for (id, ev) in &self.obj_events {
                if *ev == event::OBJECT_ENTER {
                    self.objs.focus = Some(*id);
                }
            }
        }
    }
}

impl App {
    /// Script changes from Layout mode (*Définir le script*'s + and −,
    /// « Convertir en script… »), on the engine's scripts and the Script
    /// Workspace's copy; a new script's id goes back to the designer.
    fn layout_script_ops(&mut self, ops: Vec<design::controls_ui::ScriptOp>) {
        use design::controls_ui::ScriptOp;
        for op in ops {
            let Some(e) = self.engine.as_mut() else {
                return;
            };
            let ws = &mut self.workspace;
            match op {
                ScriptOp::New { steps, button } => {
                    let id = e.scripts.iter().chain(&ws.scripts).map(|s| s.id).max();
                    let id = id.unwrap_or(0) + 1;
                    let s = workspace::fresh_script(&e.scripts, id, steps);
                    e.scripts.push(s.clone());
                    if ws.dirty {
                        ws.scripts.push(s);
                    }
                    if let Some(ds) = self.designer.as_mut() {
                        ds.script_created(id, button);
                    }
                }
                ScriptOp::Delete(id) => {
                    e.scripts.retain(|s| s.id != id);
                    ws.scripts.retain(|s| s.id != id);
                }
            }
            if !self.workspace.dirty {
                self.workspace.scripts = e.scripts.clone();
            }
            self.dirty = true;
        }
    }

    /// Layout mode dialogs: the designer's own, and "save changes?".
    fn layout_dialogs(&mut self, ctx: &egui::Context) {
        let scripts: Vec<(u32, String)> = self
            .engine
            .as_ref()
            .map(|e| {
                e.scripts
                    .iter()
                    .filter(|s| !s.is_folder() && !s.is_separator())
                    .map(|s| (s.id, s.name.clone()))
                    .collect()
            })
            .unwrap_or_default();
        let (Some(ds), Some(d)) = (self.designer.as_mut(), self.doc.as_mut()) else {
            return;
        };
        ds.dialogs(ctx, d, &scripts);
        ds.keep_view();
        let ops = std::mem::take(&mut ds.controls.script_ops);
        self.layout_script_ops(ops);
        let (Some(ds), Some(d)) = (self.designer.as_mut(), self.doc.as_mut()) else {
            return;
        };
        ds.theme_actions(d);
        if std::mem::take(&mut ds.open_addons) {
            self.open_addons();
            return;
        }
        if let Some(t) = ds.pending.take() {
            // Deleting the layout needs no "save changes?" first.
            if t == design::Then::Op(design::LayoutOp::Delete) {
                self.finish_layout(t);
            } else {
                self.leave_layout(t);
            }
            return;
        }
        let Some(then) = ds.ask.clone() else { return };
        // VIS-58: 511 × 131 px, Non on the left, the check box above.
        let silent = egui::Id::NULL.with("save_layout_silently");
        let mut on = ctx.data(|x| x.get_temp(silent)).unwrap_or(false);
        let hit = wpf::alert(
            ctx,
            "save_layout",
            [511.0, 131.0],
            (i18n::save_layout_question(), [61.0, 39.0]),
            Some((
                tr("Save layout changes automatically (do not ask)"),
                [62.0, 73.0, 447.0, 16.0],
                &mut on,
            )),
            &[
                (tr("No"), [59.0, 99.0, 75.0, 22.0]),
                (tr("Save"), [347.0, 99.0, 75.0, 22.0]),
                (tr("Cancel"), [428.0, 99.0, 75.0, 22.0]),
            ],
        );
        ctx.data_mut(|x| x.insert_temp(silent, on));
        let Some(i) = hit else { return };
        ds.ask = None;
        if i > 1 {
            return;
        }
        if i == 1 {
            ds.apply(d);
            self.dirty = true;
            if on {
                let mut p = prefs::get();
                p.extra.insert(SAVE_LAYOUTS_SILENTLY.into(), "true".into());
                prefs::set(p);
            }
        }
        self.finish_layout(then);
    }
}

/// A text object, its text passed through `f`: from LAY-08's display
/// list, or with the app's own painting when it has style runs or
/// paragraph alignments (not in the display list yet).
/// LAY-12 §2.4: List view's flow. Leading sub-summaries placed above the
/// body are drawn as bands: before each group of `found` (sorted by
/// `sort`, fields of the layout's table), one band per sub-summary whose
/// break field is a sort key, outer categories first; then the body once
/// per record. Returns the flow's top, the flowed parts, and the entries
/// (part index, found-set index, top).
#[allow(clippy::type_complexity)]
pub(crate) fn list_flow(
    db: &Database,
    layout: &fmp12::layouts::Layout,
    found: &[usize],
    sort: &[u32],
) -> (f64, Vec<usize>, Vec<(usize, usize, f64)>) {
    use fmp12::layouts::part;
    let Some(body) = layout.parts.iter().position(|p| p.kind == part::BODY) else {
        return (0.0, Vec::new(), Vec::new());
    };
    let (btop, bh) = (layout.parts[body].top, layout.parts[body].height);
    let flowed: Vec<usize> = (0..layout.parts.len())
        .filter(|&i| {
            let p = &layout.parts[i];
            p.kind == part::LEADING_SUB_SUMMARY && p.top < btop
        })
        .collect();
    let top = flowed
        .iter()
        .map(|&i| layout.parts[i].top)
        .fold(btop, f64::min);
    let table = db
        .table_of((layout.table_occurrence & 0xFFF) as u32)
        .map_or(0, |t| t.id);
    // Each shown sub-summary's group starts.
    let starts: Vec<(usize, BTreeSet<usize>)> = flowed
        .iter()
        .filter_map(|&i| {
            let f = layout.parts[i].break_field?.1;
            let level = sort.iter().position(|s| *s == f)?;
            let groups = engine::groups(db, table, found, &sort[..=level]);
            Some((i, groups.into_iter().map(|g| g.start).collect()))
        })
        .collect();
    let mut y = top;
    let mut out = Vec::new();
    for i in 0..found.len() {
        for (p, _) in starts.iter().filter(|(_, s)| s.contains(&i)) {
            out.push((*p, i, y));
            y += layout.parts[*p].height;
        }
        out.push((body, i, y));
        y += bh;
    }
    (top, flowed, out)
}

fn draw_text(
    painter: &egui::Painter,
    o: &fmp12::layouts::LayoutObject,
    lk: &Look,
    r: Rect,
    f: impl Fn(&str) -> String,
) {
    if o.char_runs().is_empty() && o.paragraph_aligns().iter().all(|a| *a == 0) {
        let text = o.text.as_deref().map(&f);
        display::draw(painter, o, lk, r, text.as_deref(), true);
    } else {
        lk.paint_box(painter, r);
        lk.paint_styled(painter, r, o, f);
    }
}

/// Replaces `<<Field>>` and `<<TO::Field>>` merge fields in layout text.
/// LAY-09 v1.6 §2.5 (P07): only the stored identifier form is merged
/// unless `by_name` ([`fmp12::layouts::LayoutObject::merges_names`]); a
/// name form is then drawn as text.
fn merge_fields(
    doc: &Doc,
    globals: &Globals,
    text: &str,
    by_name: bool,
    layout_to: u32,
    rec: Option<usize>,
) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(a) = rest.find("<<") {
        out.push_str(&rest[..a]);
        let Some(b) = rest[a..].find(">>") else {
            out.push_str(&rest[a..]);
            return out;
        };
        let name = &rest[a + 2..a + b];
        // Merge variable `<<$$name>>` (globals keep lower-case names).
        if name.starts_with("$$") {
            if let Some(v) = globals.get(&(name.to_lowercase(), 1)) {
                out.push_str(&v.to_text());
            }
            rest = &rest[a + b + 2..];
            continue;
        }
        let found = if by_name {
            doc.db.merge_field(name, layout_to)
        } else {
            let Some(r) = fmp12::layouts::merge_ref(name) else {
                out.push_str(&rest[a..a + b + 2]);
                rest = &rest[a + b + 2..];
                continue;
            };
            Some(r)
        };
        let value = found.and_then(|(to, f)| {
            let tbl = doc.db.table_of(to)?;
            let r = if to == layout_to {
                rec?
            } else {
                *doc.related(layout_to, rec?, to).first()?
            };
            let v = doc.db.shown_value(tbl.id, r, f, 1, None);
            Some(v.map_or(tr(engine::NO_ACCESS_TEXT).into(), |v| v.to_text()))
        });
        out.push_str(&value.unwrap_or_default());
        rest = &rest[a + b + 2..];
    }
    out.push_str(rest);
    out
}

/// `$$` variables of the script engine, by (lower-case name, repetition).
pub(crate) type Globals = std::collections::HashMap<(String, i64), calc::Value>;

/// Table and record whose value a field object shows: the layout's own
/// record, or the first related record for a field of another occurrence.
fn owner_of(
    doc: &Doc,
    o: &fmp12::layouts::LayoutObject,
    t: u32,
    layout_to: u32,
    rec: Option<usize>,
) -> Option<(u32, Option<usize>)> {
    let (to, _, _) = o.field?;
    let to = (to & 0xFFF) as u32;
    let ft = doc.db.table_of(to)?.id;
    // Another occurrence of the layout's table shows the layout's record
    // only when no relationship leads to it.
    let same = ft == t && doc.db.table_of(layout_to).map(|x| x.id) == Some(ft);
    if to == layout_to || same && !doc.db.is_related(layout_to, to) {
        return Some((t, rec));
    }
    let first = rec.and_then(|r| doc.related(layout_to, r, to).first().copied());
    Some((ft, first))
}

/// Hash of every record value, to tell whether a script changed data.
/// An empty value is no value: Set Field "" on an empty field (an
/// OnLayoutEnter clearing a filter) changes nothing to save.
fn data_fingerprint(db: &Database) -> u64 {
    use std::hash::{Hash, Hasher};
    #[cfg(test)]
    large_tests::HASHED.with(|n| n.set(n.get() + 1));
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let values = |m: &BTreeMap<u32, String>, h: &mut std::collections::hash_map::DefaultHasher| {
        for (k, v) in m.iter().filter(|(_, v)| !v.is_empty()) {
            k.hash(h);
            v.hash(h);
        }
    };
    for t in &db.tables {
        t.id.hash(&mut h);
        values(&t.globals, &mut h);
        for r in &t.records {
            r.id.hash(&mut h);
            values(&r.values, &mut h);
        }
    }
    h.finish()
}

/// The found sets a window keeps ([`script::Window::saved`]), the one shown
/// last at the end.
fn in_order(
    saved: &BTreeMap<u32, std::sync::Arc<script::FoundState>>,
) -> impl Iterator<Item = (u32, &script::FoundState)> {
    let mut v: Vec<_> = saved.iter().map(|(to, s)| (*to, &**s)).collect();
    v.sort_by_key(|s| s.1.left);
    v.into_iter()
}

/// The app as a script host. Dialogs and pauses suspend the run (see
/// `App::start_run`), so `Host::dialog` is not used.
struct AppHost<'a> {
    db: &'a mut Database,
    /// The open file, for Save a Copy as XML ([`script::Host::file_bytes`]).
    file: &'a fmp12::File,
    window: script::Window,
    /// Data file steps: the file's folder and the writes the user agreed to.
    disk: script::files::Disk,
    /// Perform Find steps that found records, for the recent finds
    /// (FND-08): requests and found count.
    finds: Vec<(Vec<engine::Request>, usize)>,
    /// The file's script triggers, fired by steps (`None` in a triggered
    /// script).
    triggers: Option<&'a fmp12::triggers::Triggers>,
    /// The file's Print Setup, for the page count.
    page_setup: print::PageSetup,
    /// SCH-05 v1.2: the other open files' windows ([`App::other_windows`]).
    other_windows: Vec<(String, String, u64)>,
    /// SCH-05 v1.4: other files' windows Select Window brought forward,
    /// and files Close File closed, for [`App::other_files_changed`].
    raised: Vec<(String, String, u64)>,
    closed: Vec<std::path::PathBuf>,
    /// The other files a commit writes, and the files open in BaseCraft.
    external: external_ui::State,
    open_files: Vec<std::path::PathBuf>,
}

impl script::Host for AppHost<'_> {
    fn db(&mut self) -> &mut Database {
        self.db
    }
    fn save_external(&mut self) -> Result<(), (u32, String)> {
        let r = self.external.save(self.db, &self.open_files);
        r.map_err(|e| (e.code, e.text))
    }
    fn error_alerts(&mut self, _: &fmp12::scripts::Step, code: u32) -> Vec<script::Dialog> {
        script_ui::error_alerts(code)
    }
    fn other_windows(&mut self) -> Vec<(String, String, u64)> {
        self.other_windows.clone()
    }
    fn raise_window(&mut self, name: &str) -> bool {
        let w = self
            .other_windows
            .iter_mut()
            .filter(|w| w.1.eq_ignore_ascii_case(name))
            .max_by_key(|w| w.2);
        let Some(w) = w else { return false };
        w.2 = script::stack_stamp();
        self.raised.push(w.clone());
        true
    }
    fn close_source_file(&mut self, path: &std::path::Path) {
        let name = path.file_stem().map(|s| s.to_string_lossy().into_owned());
        self.other_windows.retain(|w| Some(&w.0) != name.as_ref());
        self.closed.push(path.to_path_buf());
    }
    fn preview_pages(&mut self) -> usize {
        let w = &self.window;
        let Some(l) = self.db.layouts.iter().find(|l| l.id == w.layout) else {
            return 1;
        };
        let sort: Vec<(u32, engine::Order)> = w
            .sort
            .iter()
            .map(|f| (*f, engine::Order::Ascending))
            .collect();
        print::paginate(
            self.db,
            l,
            &w.found,
            &sort,
            &preview::paper(self.page_setup, l),
        )
        .len()
    }
    fn window(&mut self) -> &mut script::Window {
        &mut self.window
    }
    fn file_bytes(&mut self) -> Option<Vec<u8>> {
        let b = fmp12::File::from_bytes(self.db.save(self.file).ok()?).ok()?;
        fmp12::save::save_layouts_with_icons(&b, &self.db.layouts, &self.db.pictures).ok()
    }
    /// Step 96 (ADD-01): into BaseCraft's own extensions folder.
    fn save_addon(&mut self, bytes: &[u8]) -> u32 {
        let name = match self.window.host.file_name.as_str() {
            "" => "Untitled",
            n => n,
        };
        let folder = self.disk.folder.clone().unwrap_or_default();
        let path = folder.join(format!("{name}.fmp12"));
        let dir = addons_ui::dir();
        let mut fs = fmstore::runtime::RealFs;
        u32::from(fmstore::addons::run_step(
            bytes,
            &path,
            dir.as_deref(),
            &mut fs,
        ))
    }
    fn background_requests(&self) -> bool {
        true
    }
    fn find_performed(&mut self, _to: u32, requests: &[engine::Request], found: usize) {
        self.finds.push((requests.to_vec(), found));
    }
    fn trigger(
        &mut self,
        ev: u16,
        object: Option<u64>,
    ) -> Option<(u32, Option<fmp12::scripts::Calc>)> {
        let t = self.triggers?;
        let l = self.window.layout;
        let bit = match self.window.mode {
            script::Mode::Browse => fmp12::triggers::mode::BROWSE,
            script::Mode::Find => fmp12::triggers::mode::FIND,
            script::Mode::Preview => fmp12::triggers::mode::PREVIEW,
        };
        let found = match object {
            Some(o) => t.object(l, o, ev, bit),
            None if ev >= 200 => t.file(ev),
            None => t.layout(l, ev, bit),
        };
        found.map(|t| (t.script, t.parameter.clone()))
    }
    fn pick_file(&mut self, picture: bool) -> Option<(String, Vec<u8>)> {
        container::pick_file(picture)
    }
    fn save_file(&mut self, name: &str, data: &[u8]) -> bool {
        container::save_file(name, data)
    }
    fn file_stat(&mut self, path: &str) -> Result<Option<script::FileStat>, u32> {
        self.disk.stat(path)
    }
    fn file_read(&mut self, path: &str) -> Result<Vec<u8>, u32> {
        self.disk.read(path)
    }
    fn database_folder(&mut self) -> Option<std::path::PathBuf> {
        self.disk.folder.clone()
    }
    fn folder_source(
        &mut self,
        path: &str,
        o: fmstore::textio::FolderOptions,
    ) -> Result<engine::import::FolderSource, u32> {
        self.disk.folder(path, o)
    }
    fn file_write(&mut self, path: &str, data: &[u8], folders: bool) -> Result<(), u32> {
        self.disk.write(path, data, folders)
    }
    fn file_write_at(&mut self, path: &str, pos: usize, data: &[u8]) -> Result<(), u32> {
        self.disk.write_at(path, pos, data)
    }
    fn file_delete(&mut self, path: &str) -> Result<(), u32> {
        self.disk.delete(path)
    }
    fn file_rename(&mut self, from: &str, to: &str) -> Result<(), u32> {
        self.disk.rename(from, to)
    }
    fn file_confirm(&mut self, path: &str) {
        self.disk.confirm(path);
    }
    fn web_viewer(&mut self, name: &str, action: script::WebAction) -> u32 {
        webview::command(self.window.layout, name, action)
    }
}

/// A portal row its objects are drawn in: their offset from where the
/// layout puts them, the row's table, occurrence and record, the layout's
/// record, the row's id for `m8.portal_row`, and the rows' area.
#[derive(Clone, Copy)]
struct PortalRow {
    dx: f32,
    dy: f64,
    table: u32,
    to: u32,
    rec: Option<usize>,
    outer: Option<usize>,
    id: Option<(u32, u32, u32, u64)>,
    clip: Rect,
}

struct DrawCtx<'a> {
    table: u32,
    mode: Mode,
    /// Field frames drawn (the active record, Layout Setup).
    frames: bool,
    /// Fields drawn without fill or border (a list row other than the
    /// current one, "Delineate fields on current row only").
    plain: bool,
    /// The layout's record behind this instance (a list row's).
    record: Option<usize>,
    /// This instance is in the current record's row: a field given the
    /// focus by its object takes it here.
    current: bool,
    /// The script globals (`$$`), for LAY-02 v1.19's entry calculation.
    globals: &'a Globals,
    /// The layout's occurrence, the found set and its sort: with `record`,
    /// what summary fields summarise.
    layout_to: u32,
    found: &'a [usize],
    sort: &'a [(u32, Order)],
}

/// The script globals as a calculation's variables (read only).
struct GlobalsEnv<'a>(&'a Globals);

impl engine::Env for GlobalsEnv<'_> {
    fn variable(&mut self, name: &str, repetition: usize) -> calc::Value {
        fmstore::runtime::callstack::variable(self.0, None, name, repetition as i64)
            .cloned()
            .unwrap_or_else(calc::Value::empty)
    }
    fn set_variable(&mut self, _: &str, _: usize, _: calc::Value) {}
    fn get(&mut self, _: &str) -> Option<calc::Value> {
        None
    }
}

/// LAY-02 v1.19 §2.11: *Défini par calcul* in Browse mode: the field is
/// entered while its calculation is true for record `rec`. Evaluated as
/// the user tries to enter it: an entered field (`editing`) stays
/// entered; without a calculation the field is editable. v1.21: the same
/// in Find mode (no record), an entry condition only.
fn entry_allowed(
    doc: &Doc,
    c: &DrawCtx,
    o: &fmp12::layouts::LayoutObject,
    t: u32,
    rec: Option<usize>,
    editing: bool,
) -> bool {
    let Some(calc) = o.entry_calc.as_ref().filter(|_| !editing) else {
        return true;
    };
    let mut env = GlobalsEnv(c.globals);
    doc.db
        .eval_tokens_in(calc, t, 0, rec, Some(&mut env))
        .is_ok_and(|v| v.truth())
}

#[allow(clippy::too_many_arguments)]
fn draw_object(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    doc: &mut Doc,
    c: &DrawCtx,
    o: &fmp12::layouts::LayoutObject,
    lk: &Look,
    r: Rect,
    owner: Option<(u32, Option<usize>)>,
    request: &mut BTreeMap<u32, String>,
    dirty: &mut bool,
    events: &mut Vec<(u64, u16)>,
) {
    chrome::object_node(ui, doc, o, lk, r);
    // LAY-08: fields, text, rectangles, lines, ovals and pictures from
    // the display list.
    if o.kind != 1 {
        if o.text.is_some() {
            draw_text(painter, o, lk, r, str::to_string);
        } else {
            display::draw(painter, o, lk, r, None, true);
        }
    } else if !c.plain {
        display::draw(painter, o, lk, r, None, true);
    }
    if let Some(p) = o.picture.and_then(|id| doc.db.pictures.get(&id)) {
        display::image(painter, o, r, p.data());
    }
    if o.kind != 1 {
        return;
    }
    // LAY-02 v1.13 §2.11 (X20): the vertical scroll bar; v1.15 §2.11.1:
    // an edit box's (other control styles keep the bit, not the style).
    if o.display == 0 && o.field_flags & fmp12::layouts::field_flags::FO_SCROLL_BAR != 0 {
        chrome::field_bar(painter, r);
    }
    let (Some((_, field, first)), Some((t, record))) = (o.field, owner) else {
        return;
    };
    let field = field as u32;
    let def = doc.db.table(t).and_then(|x| x.field(field));
    let reps = def.map_or(1, engine::repetitions);
    // ponytail: the object's last repetition shown is not decoded: from its
    // first one, as many of the field's repetitions as fit in its bounds.
    let first = (first as u32).clamp(1, reps);
    let fit = (r.height() / (lk.font().size + 8.0)).floor().max(1.0) as u32;
    let shown = (reps - first + 1).min(fit);
    let h = r.height() / shown as f32;
    for rep in first..first + shown {
        let top = r.top() + (rep - first) as f32 * h;
        let rr = Rect::from_min_size(egui::pos2(r.left(), top), Vec2::new(r.width(), h));
        if shown > 1 && rep > first {
            let line = Stroke::new(0.5, Color32::from_gray(200));
            painter.line_segment([rr.left_top(), rr.right_top()], line);
        }
        let target = (t, record, field, rep);
        draw_field(
            ui, painter, doc, c, o, lk, rr, target, request, dirty, events,
        );
    }
    if c.frames {
        painter.rect_stroke(
            r,
            0.0,
            Stroke::new(1.0, Color32::from_gray(150)),
            StrokeKind::Inside,
        );
    }
}

/// LAY-04 v1.2 §2.6: the state Browse mode draws object `o` in (shown
/// at `r` for record `rec`), with its style, when its own overrides have
/// a rule for it (a button: when `theme`'s or its named style's rules
/// change its look in it too): focus (one of its editors, as
/// [`draw_field`] names them, has the focus), pressed (the mouse button
/// down over it), hover (the pointer over it).
fn object_state(
    ui: &egui::Ui,
    doc: &Doc,
    theme: Option<&fmp12::theme::Theme>,
    o: &fmp12::layouts::LayoutObject,
    (t, layout_to, rec): (u32, u32, Option<usize>),
    r: Rect,
) -> Option<(u32, fmp12::theme::ObjectStyle)> {
    use fmp12::layouts::kind;
    let style = fmp12::theme::ObjectStyle::parse(&o.style_raw);
    let button = matches!(o.kind, kind::BUTTON | kind::POPOVER_BUTTON);
    let has = |s| look::has_state(&style, s) || button && look::state_differs(theme, &style, s);
    if ![look::FOCUS, look::PRESSED, look::HOVER]
        .into_iter()
        .any(has)
    {
        return None;
    }
    let focus = || {
        let (_, field, _) = o.field?;
        let (ft, Some(record)) = owner_of(doc, o, t, layout_to, rec)? else {
            return None;
        };
        let reps = (doc.db.table(ft))
            .and_then(|x| x.field(field as u32))
            .map_or(1, engine::repetitions);
        let id = |rep: u32| ui.scope_id().with(("field", o.id, record, rep));
        (1..=reps)
            .any(|rep| ui.memory(|m| m.has_focus(id(rep))))
            .then_some(())
    };
    let over = ui.rect_contains_pointer(r);
    let state = if has(look::FOCUS) && o.kind == 1 && focus().is_some() {
        look::FOCUS
    } else if has(look::PRESSED) && over && ui.input(|i| i.pointer.primary_down()) {
        look::PRESSED
    } else if has(look::HOVER) && over {
        look::HOVER
    } else {
        return None;
    };
    Some((state, style))
}

/// LAY-06 v1.8 (V30): for field object `o` turned by quarters, shown at
/// `r` (its rotated rectangle) for record `rec`: the ids of its
/// repetitions' editors (as [`draw_field`] names them), the one a click
/// enters (its first shown repetition), and its unrotated size.
fn turned_field(
    ui: &egui::Ui,
    doc: &Doc,
    o: &fmp12::layouts::LayoutObject,
    (t, layout_to, rec): (u32, u32, Option<usize>),
    r: Rect,
) -> Option<(Vec<egui::Id>, egui::Id, Vec2)> {
    if o.kind != 1 {
        return None;
    }
    let tenths = fmstore::themes::style_rotation(&o.style_raw);
    let q = fmstore::layouts::clockwise_quarters(tenths).filter(|q| *q != 0)?;
    let (_, field, first) = o.field?;
    let (ft, Some(record)) = owner_of(doc, o, t, layout_to, rec)? else {
        return None;
    };
    let reps = doc
        .db
        .table(ft)
        .and_then(|x| x.field(field as u32))
        .map_or(1, engine::repetitions);
    let id = |rep: u32| ui.scope_id().with(("field", o.id, record, rep));
    let ids = (1..=reps).map(id).collect();
    let size = if q % 2 == 1 {
        Vec2::new(r.height(), r.width())
    } else {
        r.size()
    };
    Some((ids, id((first as u32).clamp(1, reps)), size))
}

/// A portal's rows: the related records, through its filter when it is
/// on, in its sort (else the relationship's). A portal on the layout's
/// own occurrence lists the found set (`found`), as FileMaker's
/// master-detail portals do. Kept until the data changes, unless its
/// filter may change by itself ([`steady`]).
fn portal_rows(
    doc: &Doc,
    o: &fmp12::layouts::LayoutObject,
    from: u32,
    record: usize,
    to: u32,
    found: &[usize],
) -> Vec<usize> {
    use fmp12::layouts::portal_flags;
    let filter = o
        .portal_filter
        .as_ref()
        .filter(|_| o.portal_flags & portal_flags::FILTER != 0)
        .map(|f| doc.db.calc_source(f, to));
    // A plain portal's rows are the cached related set.
    if filter.is_none() && o.portal_sort.is_empty() {
        return if to == from {
            found.to_vec()
        } else {
            doc.related(from, record, to)
        };
    }
    let own: &[usize] = if to == from { found } else { &[] };
    let make = || {
        let mut v = if to == from {
            found.to_vec()
        } else {
            doc.related(from, record, to)
        };
        doc.db.filter_portal(o, to, &mut v);
        v
    };
    if filter.iter().flatten().all(|src| steady(&doc.db, src)) {
        doc.portal(o, (from, record, to), own, make)
    } else {
        make()
    }
}

/// Whether calculation `src` gives the same until a record or a variable
/// changes: no Get function or other function of the moment (nor a custom
/// function, which may call one), no field evaluated when read.
fn steady(db: &Database, src: &str) -> bool {
    let s = src.to_lowercase();
    let moving = ["get", "random", "evaluate", "sql", "names", "layout"];
    if moving.iter().any(|w| s.contains(w))
        || (db.custom_functions.list.iter()).any(|f| s.contains(&f.name.to_lowercase()))
    {
        return false;
    }
    calc::parser::references(src, &|_| None)
        .iter()
        .all(|(_, f)| {
            let mut named = db
                .tables
                .iter()
                .filter_map(|t| t.field_by_name(f))
                .peekable();
            named.peek().is_some() && named.all(|f| f.kind == fmp12::schema::FieldKind::Normal)
        })
}

/// The rows portal `id` (at `r`, its rows `row_h` high up to
/// `rows_right`) is scrolled by this frame: the wheel over it (the layout
/// then stays, when the portal has `max` rows out of sight), and the
/// bar's arrows.
fn portal_scrolled(ui: &egui::Ui, id: u64, r: Rect, rows_right: f32, row_h: f32, max: f32) -> f32 {
    let mut by = 0.0;
    if max > 0.0 && ui.rect_contains_pointer(r) {
        by -= ui.input(|i| i.smooth_scroll_delta().y) / row_h.max(1.0);
        ui.input_mut(|i| i.smooth_scroll_delta.y = 0.0);
    }
    let bar = Rect::from_x_y_ranges(rows_right..=r.right(), r.y_range());
    if bar.width() >= 20.0 {
        let half = [
            (bar.with_max_y(bar.top() + 30.0), -1.0),
            (bar.with_min_y(bar.bottom() - 30.0), 1.0),
        ];
        for (n, (at, step)) in half.into_iter().enumerate() {
            let key = ui.scope_id().with(("portal_bar", id, n, r.top() as i32));
            if ui.interact(at, key, egui::Sense::click()).clicked() {
                by += step;
            }
        }
    }
    by
}

/// Whether Tab can give field `o` (its ancestors `anc`) the insertion
/// point: [`draw_field`] draws an editor for it. A portal's field is
/// judged on the first row, or is in the row that creates a record.
fn tab_stop(
    doc: &Doc,
    o: &fmp12::layouts::LayoutObject,
    anc: Vec<&fmp12::layouts::LayoutObject>,
    (t, layout_to, record): (u32, u32, Option<usize>),
    found: &[usize],
) -> bool {
    let Some((to, field, _)) = o.field else {
        return false;
    };
    let portal = anc.iter().find(|a| a.kind == 9);
    let owner = match (portal, portal.and_then(|p| p.portal), record) {
        (None, ..) => owner_of(doc, o, t, layout_to, record),
        (Some(p), Some((pto, ..)), Some(rec)) => {
            let pto = (pto & 0xFFF) as u32;
            let rows = portal_rows(doc, p, layout_to, rec, pto, found);
            if rows.is_empty() {
                // As `new_portal_row`, which draws no editor otherwise.
                let modifiable = |t: &engine::Table| {
                    doc.db.field_access(t.id, field as u32) == fmp12::security::MODIFIABLE
                };
                return (to & 0xFFF) as u32 == pto
                    && doc.db.creates_related(layout_to, pto).is_some()
                    && doc.db.table_of(pto).is_some_and(modifiable);
            }
            doc.db.table_of(pto).map(|x| (x.id, rows.first().copied()))
        }
        _ => None,
    };
    let Some((t, Some(rec))) = owner else {
        return false;
    };
    let field = field as u32;
    let entered = |f: &engine::Field| {
        f.calc.is_none()
            && f.kind != fmp12::schema::FieldKind::Summary
            && f.data_type != fmp12::schema::DataType::Container
    };
    doc.db
        .table(t)
        .and_then(|x| x.field(field))
        .is_some_and(entered)
        && doc.db.can_see(t, rec, field)
        && doc.db.can_edit_field(t, rec, field)
}

/// Field `c` in a portal's empty last row: typing in it creates the
/// related record (its match fields set) holding the text, and moves the
/// cursor into that record's field. `Some(true)` when a record was
/// created, `Some(false)` when the relationship's match field cannot take
/// the key (APP-07 P10), `None` when nothing was typed. `only`: the
/// portal's only row, which Tab enters.
#[allow(clippy::too_many_arguments)]
fn new_portal_row(
    ui: &mut egui::Ui,
    doc: &mut Doc,
    c: &fmp12::layouts::LayoutObject,
    lk: &Look,
    r: Rect,
    (portal, from, record, to): (u64, u32, usize, u32),
    only: bool,
) -> Option<bool> {
    let (_, field, rep) = c.field.filter(|f| (f.0 & 0xFFF) as u32 == to)?;
    let field = field as u32;
    if doc.db.field_access(doc.db.table_of(to)?.id, field) != fmp12::security::MODIFIABLE {
        return None;
    }
    let id = ui.scope_id().with(("portal_new", portal, c.id));
    if only && ui.data(|d| d.get_temp::<u64>(objects::focus_id())) == Some(c.id) {
        objects::focus_taken(ui.ctx());
        ui.memory_mut(|m| m.request_focus(id));
    }
    let mut s = String::new();
    display::put_editor(ui, display::edit_rect(c, lk, r, &s), lk.edit(&mut s).id(id));
    if s.is_empty() {
        return None;
    }
    if !doc.db.related_keys_settable(from, to) {
        return Some(false);
    }
    let nr = doc.db.new_related_record(from, record, to, true)?;
    let t = doc.db.table_of(to)?.id;
    doc.db.set_values(t, nr, &[(field, s.clone())]);
    records::note_line(ui.ctx(), &doc.db, (t, nr), None);
    // The new row's field (as `draw_field` names it), the cursor after the text.
    let to_id = ui.scope_id().with(("field", c.id, nr, (rep as u32).max(1)));
    let mut st = egui::TextEdit::load_state(ui.ctx(), to_id).unwrap_or_default();
    let end = egui::text::CCursor::new(s.chars().count());
    st.cursor
        .set_char_range(Some(egui::text::CCursorRange::one(end)));
    st.store(ui.ctx(), to_id);
    ui.memory_mut(|m| m.request_focus(to_id));
    Some(true)
}

/// One repetition of a field object.
/// The field object being edited, as scripts see it (CAL-34): its text
/// edit, the field with its occurrence and repetition, the object's name.
#[derive(Clone)]
struct FocusedField(egui::Id, fmp12::scripts::FieldRef, String);

fn focused_key() -> egui::Id {
    egui::Id::NULL.with("bc_focused_field")
}

/// Remembers field object `o` (repetition `rep`) as the one being edited.
fn note_focus(ctx: &egui::Context, id: egui::Id, o: &fmp12::layouts::LayoutObject, rep: u32) {
    let Some((to, field, _)) = o.field else {
        return;
    };
    let f = fmp12::scripts::FieldRef {
        to: (to & 0xFFF) as u32,
        field: field as u32,
        repetition: u16::try_from(rep).unwrap_or(1),
    };
    ctx.data_mut(|d| d.insert_temp(focused_key(), FocusedField(id, f, o.name.clone())));
}

/// CAL-34: the field the user is in (it still has the keyboard), with its
/// object's name and its selection (0-based start, size).
fn app_focus(ctx: &egui::Context) -> Option<(fmp12::scripts::FieldRef, String, (usize, usize))> {
    let f: FocusedField = ctx.data(|d| d.get_temp(focused_key()))?;
    ctx.memory(|m| m.has_focus(f.0))
        .then(|| (f.1, f.2, editing::selection(ctx, f.0)))
}

/// What summary field `field` shows: the found set's value (FND-06 §2.3;
/// a running one up to the record), or for a field of another occurrence,
/// that of the records related to the layout's.
fn summary_value(
    doc: &Doc,
    c: &DrawCtx,
    o: &fmp12::layouts::LayoutObject,
    (t, rec, field): (u32, usize, u32),
) -> calc::Value {
    let to = o.field.map_or(0, |f| (f.0 & 0xFFF) as u32);
    if t == c.table && (to == c.layout_to || !doc.db.is_related(c.layout_to, to)) {
        let sort: Vec<u32> = c.sort.iter().map(|k| k.0).collect();
        let shown = doc.shown(t, c.found, c.sort);
        return shown.sums.at(&doc.db, (t, field), rec, c.found, &sort);
    }
    let set = c
        .record
        .map_or_else(Vec::new, |r| doc.related(c.layout_to, r, to));
    engine::summarize(&doc.db, t, field, &set, &set)
}

#[allow(clippy::too_many_arguments)]
fn draw_field(
    ui: &mut egui::Ui,
    painter: &egui::Painter,
    doc: &mut Doc,
    c: &DrawCtx,
    o: &fmp12::layouts::LayoutObject,
    lk: &Look,
    r: Rect,
    (t, record, field, rep): (u32, Option<usize>, u32, u32),
    request: &mut BTreeMap<u32, String>,
    dirty: &mut bool,
    events: &mut Vec<(u64, u16)>,
) {
    let key = engine::rep_key(field, rep);
    let def = doc.db.table(t).and_then(|x| x.field(field));
    let summary = def.is_some_and(|f| f.kind == fmp12::schema::FieldKind::Summary);
    // Neither is typed in.
    let is_calc = summary || def.is_some_and(|f| f.calc.is_some());
    let is_container = def.is_some_and(|f| f.data_type == fmp12::schema::DataType::Container);
    // LAY-08 §2.6: the text box; field text is drawn from the display list.
    let inner = display::text_box(lk, o.kind, r);
    let text = |painter: &egui::Painter, s: &str, lk: &Look| {
        display::draw(painter, o, lk, r, Some(s), false);
    };
    // LAY-02 v1.13 §2.11: field entry in this mode, select all on entry.
    use fmp12::layouts::field_flags as ff;
    use fmstore::layouts::FieldEntry;
    let entry = match (
        FieldEntry::of(o.field_flags, c.mode == Mode::Find),
        c.mode,
        record,
    ) {
        // A field set up as a button runs its action instead (`content`).
        (_, Mode::Browse, _) if o.button.is_some() => FieldEntry::ViewOnly,
        (FieldEntry::Calculated, Mode::Browse, Some(rec)) => {
            let id = ui.scope_id().with(("field", o.id, rec, rep));
            let editing = ui.memory(|m| m.has_focus(id));
            if entry_allowed(doc, c, o, t, Some(rec), editing) {
                FieldEntry::Editable
            } else {
                FieldEntry::ViewOnly
            }
        }
        (e, ..) => e,
    };
    let select_all = o.field_flags & ff::FO_SELECT_ALL != 0;
    match (c.mode, record) {
        (Mode::Find, _) if rep == 1 => {
            let plain = field;
            // Related fields: criteria keyed by their occurrence.
            let field = o
                .field
                .map(|(to, _, _)| (to & 0xFFF) as u32)
                .filter(|_| t != c.table)
                .map_or(field, |to| engine::related_key(to, field));
            let s = request.entry(field).or_default();
            let id = ui.scope_id().with(("find", o.id, field));
            // LAY-02 v1.15 §2.11.1 (X46): a placeholder shown in Find mode
            // is drawn grey in an empty request field: after the magnifier
            // while the field is not entered, alone once it is.
            let entered = ui.memory(|m| m.has_focus(id));
            // LAY-02 v1.21 §2.11 (E02–E04): *Défini par calcul* in Find
            // mode is a condition on entering the field, evaluated as the
            // user tries to; false, the field is not entered and a click
            // reaches the object under it. Nothing goes into the request.
            let by_calc = entry == FieldEntry::Calculated;
            let placeholder = o
                .placeholder
                .as_ref()
                .filter(|_| o.placeholder_in_find() && s.is_empty())
                .map(|l| doc.db.eval_tokens(l, t, 0, None).to_text());
            if let Some(ph) = &placeholder {
                let mut l2 = lk.clone();
                l2.color = lk.placeholder.unwrap_or(Color32::from_gray(170));
                let mut at = r;
                if !entered && !by_calc {
                    at.min.x += 28.0;
                }
                display::draw(painter, o, &l2, at, Some(ph), false);
            }
            // *Visualisable uniquement*: no entry.
            if entry == FieldEntry::ViewOnly
                || by_calc && !entry_allowed(doc, c, o, t, record, entered)
            {
                text(painter, s, lk);
                return;
            }
            // VIS-09: the field with the insertion point has a blue
            // border; an empty one shows a grey magnifier at (17, 8).
            if ui.memory(|m| m.has_focus(id)) {
                let radius = lk.radius;
                painter.rect_stroke(
                    r,
                    radius,
                    Stroke::new(1.0, chrome::rgb(0x0091CE)),
                    StrokeKind::Inside,
                );
            } else if s.is_empty() && !by_calc {
                // E04: no magnifier on a *Défini par calcul* field.
                let g = Rect::from_min_size(r.min + Vec2::new(17.0, 8.0), Vec2::splat(11.0));
                chrome::glass(painter, g, chrome::rgb(0x979797));
            }
            // Checkbox and radio button sets stay sets in a find request.
            if let (3 | 4, Some(vl)) = (o.display, o.value_list) {
                let values = doc.list_items(vl);
                let values = &values.0;
                if let Some(v) = ui
                    .push_id(id, |ui| {
                        controls::value_set(ui, lk, inner, o.display, values, s, None)
                    })
                    .inner
                {
                    *s = v;
                }
            } else {
                let before = menus::context::before_editor(ui, id);
                let at = display::edit_rect(o, lk, r, s);
                // *Sélectionnable uniquement*: selected, not typed in.
                let shown = s.clone();
                let mut ro = shown.as_str();
                let buf: &mut dyn egui::TextBuffer = if entry == FieldEntry::Selectable {
                    &mut ro
                } else {
                    s
                };
                let ed = lk
                    .edit(buf)
                    .id(id)
                    .lock_focus(o.field_flags & ff::FO_NEXT_TAB == 0);
                let e = display::put_editor(ui, at, ed);
                if e.gained_focus() && select_all {
                    select_all_text(ui.ctx(), id, shown.chars().count());
                }
                menus::context::after_editor(ui, &e, before);
                let focus = toolbar::Focus {
                    id,
                    record: None,
                    find: Some(field),
                };
                let info = menus::context::field_info(&doc.db, t, plain);
                menus::context::offer_field(&e, focus, plain, info.as_ref(), lk.font().size);
                if take_find_focus(ui.ctx(), o.id) {
                    e.request_focus();
                }
                if e.has_focus() {
                    toolbar::set_focus(
                        ui.ctx(),
                        toolbar::Focus {
                            id,
                            record: None,
                            find: Some(field),
                        },
                    );
                    note_focus(ui.ctx(), id, o, rep);
                }
            }
        }
        (Mode::Find | Mode::Layout | Mode::Preview, _) | (Mode::Browse, None) => {}
        // FileMaker draws <No Access> for a field the account cannot see.
        (Mode::Browse, Some(rec)) if !doc.db.can_see(t, rec, field) => {
            text(painter, tr(engine::NO_ACCESS_TEXT), lk);
        }
        (Mode::Browse, Some(rec)) if is_container => {
            let v = doc.db.value_rep(t, rec, field, rep);
            // Scoped by object: a field shown twice is two widgets.
            if let Some(a) = ui
                .push_id(o.id, |ui| {
                    container::draw(ui, painter, lk, r, &v, (t, rec, field, rep))
                })
                .inner
                && let was = doc.db.table(t).and_then(|x| x.records.get(rec).cloned())
                && container::perform(&mut doc.db, a, (t, rec, field, rep))
            {
                if (t, Some(rec)) != (c.table, c.record) {
                    records::note_line(ui.ctx(), &doc.db, (t, rec), was);
                }
                *dirty = true;
            }
        }
        // Calculations, and fields the privileges make read-only.
        (Mode::Browse, Some(rec))
            if is_calc
                || entry == FieldEntry::ViewOnly
                || !doc.db.can_edit_field(t, rec, field) =>
        {
            let value = if summary {
                summary_value(doc, c, o, (t, rec, field))
            } else {
                doc.db.value_rep(t, rec, field, rep)
            };
            if controls::concealed(o) {
                let n = value.to_text().chars().count();
                text(painter, &"\u{2022}".repeat(n), lk);
                return;
            }
            match objects::formatted(doc, o, &value, doc.db.stored_rep(t, rec, field, rep)) {
                Some((s, color)) => {
                    let mut l2 = lk.clone();
                    l2.color = color.unwrap_or(lk.color);
                    text(painter, &s, &l2);
                }
                None => text(painter, &value.to_text(), lk),
            }
        }
        (Mode::Browse, Some(rec)) => {
            // Placeholder text (a calculation, usually a literal).
            let placeholder = o
                .placeholder
                .as_ref()
                .map(|l| doc.db.eval_tokens(l, t, 0, Some(rec)).to_text());
            let tip = o
                .tooltip
                .as_ref()
                .map(|l| doc.db.eval_tokens(l, t, 0, Some(rec)).to_text());
            // Data formats show while the field is not being edited.
            let edit_id = ui.scope_id().with(("field", o.id, rec, rep));
            let shown = if ui.memory(|m| m.has_focus(edit_id)) || controls::concealed(o) {
                None
            } else {
                let stored = doc.db.stored_rep(t, rec, field, rep);
                objects::formatted(doc, o, &doc.db.value_rep(t, rec, field, rep), stored)
            };
            let (wanted, row) = ui.ctx().data(|d| {
                (
                    d.get_temp::<u64>(objects::focus_id()),
                    d.get_temp::<usize>(objects::focus_row_id()),
                )
            });
            if c.current && wanted == Some(o.id) && row.is_none_or(|r| r == rec) {
                objects::focus_taken(ui.ctx());
                ui.memory_mut(|m| m.request_focus(edit_id));
            }
            // APP-12 §2.3: a Find/Replace match, selected in the field.
            type Sel = (u64, usize, usize, usize);
            if let Some((_, _, a, b)) = ui
                .ctx()
                .data(|d| d.get_temp::<Sel>(objects::select_id()))
                .filter(|s| s.0 == o.id && s.1 == rec && rep == 1)
            {
                ui.ctx().data_mut(|d| d.remove::<Sel>(objects::select_id()));
                use egui::text::{CCursor, CCursorRange};
                let mut st = egui::TextEdit::load_state(ui.ctx(), edit_id).unwrap_or_default();
                let range = CCursorRange::two(CCursor::new(a), CCursor::new(b));
                st.cursor.set_char_range(Some(range));
                st.store(ui.ctx(), edit_id);
                ui.memory_mut(|m| m.request_focus(edit_id));
            }
            // Pop-up menus and drop-down lists offer their value list.
            // So do checkbox sets and radio button sets.
            let choices = match (o.display, o.value_list) {
                (1..=4, Some(vl)) => Some(doc.list_items(vl)),
                _ => None,
            };
            // Lists showing only their second field's values show those.
            let labels = choices.clone().filter(|_| o.display <= 2);
            let label = |v: &String| {
                let l = labels.as_ref().and_then(|l| l.1.get(v));
                l.cloned().unwrap_or_else(|| v.clone())
            };
            // A drop-down calendar writes the day in the file's date format.
            let calendar = (o.display == 6).then(|| doc.db.locale.clone());
            let cal_id = edit_id.with("calendar");
            // Edit boxes set to auto-complete offer the values entered in
            // other records while the field is being edited (or the list
            // is under the pointer, so that a click can reach it).
            let list_id = edit_id.with("complete");
            let completions = if o.display == 0
                && o.field_flags & fmp12::layouts::field_flags::AUTO_COMPLETE != 0
                && (ui.memory(|m| m.has_focus(edit_id))
                    || ui.data(|d| d.get_temp::<bool>(list_id)).unwrap_or(false))
            {
                let typed = doc.db.value_rep(t, rec, field, rep).to_text();
                doc.completions(t, field, &typed)
            } else {
                Vec::new()
            };
            // "Other…" (`field_flags::OTHER`) and, on pop-up menus and
            // drop-down lists of a custom value list, "Edit…"
            // (`field_flags::EDIT_VALUES`): their dialogs' answers.
            use fmp12::layouts::field_flags as ff;
            use fmp12::valuelists::Source;
            let ask_id = edit_id.with("ask");
            let allow_other = o.field_flags & ff::OTHER != 0 && choices.is_some();
            let typed = allow_other
                .then(|| controls::dialog(ui.ctx(), ask_id, controls::Ask::Other))
                .flatten();
            let editable = match (o.display, o.value_list) {
                (1 | 2, Some(vl)) if o.field_flags & ff::EDIT_VALUES != 0 => doc
                    .db
                    .value_lists
                    .iter()
                    .find(|v| v.id == vl && matches!(v.source, Source::Custom(_)))
                    .filter(|_| doc.db.value_list_access(vl) == fmp12::security::MODIFIABLE)
                    .map(|v| (v.id, v.name.clone())),
                _ => None,
            };
            if let Some((vl, name)) = &editable
                && let Some(text) = controls::dialog(ui.ctx(), ask_id, controls::Ask::EditValues)
                && doc
                    .db
                    .set_value_list(&mut doc.file, *vl, name, &Source::Custom(text))
                    .is_ok()
            {
                *dirty = true;
                doc.related_cache.refresh(&doc.db);
            }
            let choices = choices.map(|c| match (&editable, o.value_list) {
                (Some(_), Some(vl)) => doc.list_items(vl),
                _ => c,
            });
            let mut changed = false;
            let mut left = false;
            // LAY-03 v1.12 V66: under the system's settings a date, time
            // or timestamp is edited in the system's form; the text typed
            // is read in it when the field is left. ponytail: the drop-down
            // calendar writes the file's form, so it keeps the stored text.
            use fmp12::schema::DataType as Dt;
            let sys_loc = doc
                .db
                .table(t)
                .and_then(|x| x.field(field))
                .map(|f| f.data_type)
                .filter(|d| matches!(d, Dt::Date | Dt::Time | Dt::Timestamp))
                .filter(|_| calc::functions::use_system_formats().0 && calendar.is_none())
                .map(|d| (d, doc.db.locale.clone()));
            let mut read = !calc::functions::use_system_formats().0;
            // While its refusal alert is open the field is not left.
            let refusing = refusing(ui, edit_id);
            let mut edit_before = None;
            let mut start = None;
            let info = menus::context::field_info(&doc.db, t, field);
            // APP-11: the value's style runs, drawn, and kept while typing.
            let styled = doc.db.styled_rep(t, rec, field, rep);
            // Nothing counts as changed unless the text is, below.
            let mut wrote = false;
            if let Some(s) = doc.db.table_mut(t, rec).and_then(|x| x.raw_edit(rec, key)) {
                let before = s.clone();
                start = Some(before.clone());
                match choices {
                    Some(values) => {
                        let values = &values.0;
                        let mut picked = typed
                            .as_deref()
                            .map(|v| controls::with_other(o.display, s, values, v));
                        if o.display >= 3 {
                            let other = allow_other.then_some(ask_id);
                            if let Some(v) = ui
                                .push_id(edit_id, |ui| {
                                    controls::value_set(ui, lk, inner, o.display, values, s, other)
                                })
                                .inner
                            {
                                picked = Some(v);
                            }
                        } else if o.display == 2 && entry == FieldEntry::Selectable {
                            // LAY-02 v1.17 §2.11.2: a selectable-only pop-up
                            // menu is entered by a click (focus ring), no
                            // menu opens.
                            text(painter, &label(s), lk);
                            let r = ui.interact(inner, edit_id, egui::Sense::click());
                            if r.clicked() {
                                r.request_focus();
                                events.push((o.id, event::OBJECT_ENTER));
                            }
                            if r.has_focus() {
                                painter.rect_stroke(
                                    r.rect,
                                    lk.radius,
                                    Stroke::new(1.0, chrome::rgb(0x0091CE)),
                                    StrokeKind::Inside,
                                );
                            }
                        } else {
                            // A drop-down list without "Include arrow icon"
                            // looks like an edit box (the field's own look).
                            let plain = o.display == 1
                                && o.field_flags & fmp12::layouts::field_flags::ARROW == 0;
                            // v1.17 §2.11.2: a selectable-only drop-down list
                            // is entered by the click that opens it.
                            let r = ui.put(inner, |ui: &mut egui::Ui| {
                                if plain {
                                    let w = &mut ui.visuals_mut().widgets;
                                    for v in [
                                        &mut w.inactive,
                                        &mut w.hovered,
                                        &mut w.active,
                                        &mut w.open,
                                    ] {
                                        v.weak_bg_fill = Color32::TRANSPARENT;
                                        v.bg_stroke = Stroke::NONE;
                                        v.fg_stroke.color = lk.color;
                                    }
                                }
                                let combo = egui::ComboBox::from_id_salt(("vl", o.id, rec, rep));
                                let combo = if plain {
                                    combo.icon(|_, _, _, _| {})
                                } else {
                                    combo
                                };
                                combo
                                    .selected_text(egui::RichText::new(label(s)).font(lk.font()))
                                    .width(inner.width())
                                    .show_ui(ui, |ui| {
                                        for v in values {
                                            if ui.selectable_label(s == v, label(v)).clicked() {
                                                picked = Some(v.clone());
                                            }
                                        }
                                        if allow_other || editable.is_some() {
                                            ui.separator();
                                        }
                                        let other = controls::item(controls::Ask::Other);
                                        if allow_other
                                            && ui.selectable_label(false, other).clicked()
                                        {
                                            let cur = if values.contains(s) {
                                                String::new()
                                            } else {
                                                s.clone()
                                            };
                                            controls::open(
                                                ui.ctx(),
                                                ask_id,
                                                controls::Ask::Other,
                                                cur,
                                            );
                                        }
                                        let edit = controls::item(controls::Ask::EditValues);
                                        if editable.is_some()
                                            && ui.selectable_label(false, edit).clicked()
                                        {
                                            controls::open(
                                                ui.ctx(),
                                                ask_id,
                                                controls::Ask::EditValues,
                                                values.join("\n"),
                                            );
                                        }
                                    })
                                    .response
                            });
                            if entry == FieldEntry::Selectable && r.clicked() {
                                events.push((o.id, event::OBJECT_ENTER));
                            }
                        }
                        // v1.17 §2.11.2: selectable only, no list control
                        // changes the field (view only has no control).
                        if let Some(v) = picked.filter(|_| entry != FieldEntry::Selectable) {
                            *s = v;
                            changed = true;
                            left = true;
                            events.push((o.id, event::OBJECT_MODIFY));
                        }
                    }
                    None => {
                        let focused = ui.memory(|m| m.has_focus(edit_id));
                        let held = system_edit(ui, edit_id, s, sys_loc.as_ref());
                        if let Some(ph) = placeholder.as_ref().filter(|_| s.is_empty()) {
                            let mut l2 = lk.clone();
                            // LAY-04 v1.2 §2.6: the placeholder state's colour.
                            l2.color = lk.placeholder.unwrap_or(Color32::from_gray(170));
                            text(painter, ph, &l2);
                        }
                        let sel = editing::selection(ui.ctx(), edit_id);
                        let r = match &shown {
                            Some((shown, color)) => {
                                let mut l2 = lk.clone();
                                l2.color = color.unwrap_or(lk.color);
                                // APP-11 §2.4: a styled number or date shows
                                // formatted, in the style of its first run.
                                match styled.as_ref().filter(|_| color.is_none()) {
                                    Some(st) => l2.paint_value(painter, r, &st.whole(shown)),
                                    None => text(painter, shown, &l2),
                                }
                                let click = ui.interact(
                                    inner,
                                    edit_id.with("formatted"),
                                    egui::Sense::click(),
                                );
                                if click.clicked() {
                                    ui.memory_mut(|m| m.request_focus(edit_id));
                                }
                                click
                            }
                            // The display list draws the text; the editor
                            // shows its own only while it has the focus.
                            None => {
                                let concealed = controls::concealed(o);
                                if !focused {
                                    let bullets = "\u{2022}".repeat(s.chars().count());
                                    match styled.as_ref().filter(|st| !concealed && st.text == *s) {
                                        Some(st) => lk.paint_value(painter, r, st),
                                        None => {
                                            text(painter, if concealed { &bullets } else { s }, lk)
                                        }
                                    }
                                }
                                // APP-11: while typing, the runs as they are.
                                let mut runs_lay = styled
                                    .clone()
                                    .filter(|_| !concealed)
                                    .map(|st| lk.value_layouter(st));
                                let at = display::edit_rect(o, lk, r, s);
                                // LOC-03: questionable words underlined while typing.
                                let h = [egui::Align::Min, egui::Align::Center, egui::Align::Max];
                                let mut spell = spelling_ui::layouter(
                                    lk.font(),
                                    lk.color,
                                    h[lk.align as usize],
                                );
                                // LAY-02 v1.15 §2.11.1 (X44, X45).
                                if entry != FieldEntry::Selectable
                                    && typed_breaks(ui, edit_id, o.field_flags, s)
                                {
                                    changed = true;
                                    events.push((o.id, event::OBJECT_MODIFY));
                                }
                                // LAY-02 v1.13 §2.11: *Sélectionnable
                                // uniquement* edits a copy (read only).
                                let shown = s.clone();
                                let mut ro = shown.as_str();
                                let buf: &mut dyn egui::TextBuffer =
                                    if entry == FieldEntry::Selectable {
                                        &mut ro
                                    } else {
                                        s
                                    };
                                let mut ed = lk
                                    .edit(buf)
                                    .id(edit_id)
                                    .password(concealed)
                                    .lock_focus(o.field_flags & ff::FO_NEXT_TAB == 0);
                                if !focused {
                                    ed = ed.text_color(Color32::TRANSPARENT);
                                } else if let Some(lay) = runs_lay.as_mut() {
                                    ed = ed.layouter(lay);
                                } else if !concealed
                                    && spelling_ui::underline_on()
                                    && o.field_flags & ff::FO_NO_SPELL == 0
                                {
                                    ed = ed.layouter(&mut spell);
                                }
                                let before = menus::context::before_editor(ui, edit_id);
                                let resp = display::put_editor(ui, at, ed);
                                menus::context::after_editor(ui, &resp, before);
                                // New Record: the first field takes the focus.
                                if entry != FieldEntry::Selectable
                                    && c.current
                                    && take_find_focus(ui.ctx(), o.id)
                                {
                                    resp.request_focus();
                                }
                                // LAY-06 v1.9 V32: a rotated field entered by
                                // a click: as if the click were in this box,
                                // before the nearest character on its line,
                                // at the end below it.
                                let click = edit_id.with("click_at");
                                if let Some(p) = ui.data_mut(|d| d.remove_temp::<Pos2>(click)) {
                                    let n = s.chars().count();
                                    let i = if p.y <= at.bottom() {
                                        let g = ui.painter().layout_no_wrap(
                                            s.clone(),
                                            lk.font(),
                                            lk.color,
                                        );
                                        let w = g.size().x;
                                        let x0 =
                                            [at.left(), at.center().x - w / 2.0, at.right() - w]
                                                [lk.align as usize];
                                        let y = g.size().y / 2.0;
                                        g.cursor_from_pos(Vec2::new(p.x - x0, y)).index.0.min(n)
                                    } else {
                                        n
                                    };
                                    set_cursor(ui.ctx(), edit_id, i);
                                }
                                resp
                            }
                        };
                        let focus = toolbar::Focus {
                            id: edit_id,
                            record: Some((t, rec, key)),
                            find: None,
                        };
                        let size = lk.font().size;
                        menus::context::offer_field(&r, focus, field, info.as_ref(), size);
                        // Drop-down calendar: the icon (Inspector "Include
                        // icon…", bit 0x400) and the month below the field
                        // while it is active.
                        let mut cal_over = false;
                        if let Some(loc) = &calendar {
                            let icon = o.field_flags & fmp12::layouts::field_flags::ARROW != 0;
                            if icon
                                && ui
                                    .interact(
                                        controls::calendar_icon(painter, inner, lk.color),
                                        cal_id.with("icon"),
                                        egui::Sense::click(),
                                    )
                                    .clicked()
                            {
                                ui.memory_mut(|m| m.request_focus(edit_id));
                            }
                            if r.has_focus()
                                || ui.data(|d| d.get_temp::<bool>(cal_id)).unwrap_or(false)
                            {
                                let day = engine::typed_in(s, fmp12::schema::DataType::Date, loc)
                                    .to_date();
                                let (pick, over) = controls::calendar(ui, cal_id, inner, day);
                                cal_over = over;
                                if let Some(d) = pick {
                                    let v = engine::stored_text(&calc::Value::Date(d), loc);
                                    *s = v;
                                    changed = true;
                                    left = true;
                                    cal_over = false;
                                    events.push((o.id, event::OBJECT_MODIFY));
                                    ui.memory_mut(|m| m.surrender_focus(edit_id));
                                }
                            }
                            ui.data_mut(|d| d.insert_temp(cal_id, cal_over));
                        }
                        if let Some(tip) = &tip {
                            r.clone().on_hover_text(tip.as_str());
                        }
                        let was = edit_id.with("before");
                        // Back after a cancelled OnObjectValidate: no OnObjectEnter.
                        let back = edit_id.with("refocus");
                        if r.gained_focus() {
                            ui.data_mut(|d| d.insert_temp(edit_id.with("entered"), true));
                            if select_all {
                                select_all_text(ui.ctx(), edit_id, s.chars().count());
                            }
                            if ui.data_mut(|d| d.remove_temp::<bool>(back)).is_none() {
                                events.push((o.id, event::OBJECT_ENTER));
                            }
                            ui.data_mut(|d| d.insert_temp(was, before.clone()));
                        }
                        if r.has_focus() {
                            toolbar::set_focus(
                                ui.ctx(),
                                toolbar::Focus {
                                    id: edit_id,
                                    record: Some((t, rec, key)),
                                    find: None,
                                },
                            );
                            note_focus(ui.ctx(), edit_id, o, rep);
                            // APP-11: the field's own style, the runs' context.
                            textstyle::remember(ui.ctx(), edit_id, lk);
                        }
                        // egui can report the loss twice: the field is left once.
                        let leaving = r
                            .lost_focus()
                            .then(|| ui.data_mut(|d| d.remove_temp::<String>(was)))
                            .flatten();
                        if r.changed() {
                            changed = true;
                            events.push((o.id, event::OBJECT_MODIFY));
                            let after = (s.clone(), editing::selection(ui.ctx(), edit_id));
                            editing::record(ui.ctx(), (t, rec, key), (before.clone(), sel), after);
                        }
                        let mut over = false;
                        if !completions.is_empty() {
                            // ponytail: picked with the mouse only, no arrow keys.
                            let shown = egui::Area::new(list_id)
                                .order(egui::Order::Foreground)
                                .fixed_pos(phone::to_global(ui) * inner.left_bottom())
                                .show(ui.ctx(), |ui| {
                                    egui::Frame::popup(ui.style()).show(ui, |ui| {
                                        ui.set_min_width(inner.width());
                                        completions
                                            .iter()
                                            .take(12)
                                            .find(|v| ui.selectable_label(false, *v).clicked())
                                            .cloned()
                                    })
                                });
                            over = shown.response.contains_pointer();
                            if let Some(v) = shown.inner.inner {
                                *s = v;
                                changed = true;
                                left = true;
                                over = false;
                                events.push((o.id, event::OBJECT_MODIFY));
                            }
                        }
                        ui.data_mut(|d| d.insert_temp(list_id, over));
                        if r.lost_focus() {
                            left = true;
                        }
                        // Clicking the refusal alert leaves nothing.
                        left &= !refusing;
                        let edit = (edit_id, (t, rec, key), focused, refusing);
                        if let Some(b) = system_edit_end(ui, edit, s, held, &mut left, &mut changed)
                        {
                            edit_before = Some(b);
                            read = true;
                        }
                        if leaving.is_some() {
                            // A portal's row, to go back to (`keep_field`).
                            let row = ((t, record) != (c.table, c.record)).then_some(rec);
                            // A modified field: OnObjectValidate (which can
                            // keep the focus in it), then OnObjectSave.
                            let m = egui::Id::NULL.with(("modified", t, rec, key));
                            if changed || ui.data(|d| d.get_temp::<bool>(m)).is_some() {
                                let v = egui::Id::NULL.with(("bc_validate", o.id));
                                ui.data_mut(|d| d.insert_temp(v, (edit_id, m, row)));
                                events.push((o.id, event::OBJECT_VALIDATE));
                                events.push((o.id, event::OBJECT_SAVE));
                            }
                            let x = egui::Id::NULL.with(("bc_exit", o.id));
                            ui.data_mut(|d| d.insert_temp(x, (edit_id, row)));
                            events.push((o.id, event::OBJECT_EXIT));
                        }
                        edit_before = edit_before.or(leaving);
                    }
                }
                wrote = *s != before;
            }
            if wrote && let Some(tb) = doc.db.table_mut(t, rec) {
                tb.changed();
            }
            if changed {
                self::typed(ui, t, dirty);
                let global = doc.db.table(t).is_some_and(|x| x.is_global(key));
                // A related record: open with the layout's, as it was.
                if (t, Some(rec)) != (c.table, c.record) && !global {
                    let was = doc.db.table(t).and_then(|x| x.records.get(rec).cloned());
                    let was = was.map(|mut x| {
                        x.values.insert(key, start.clone().unwrap_or_default());
                        x
                    });
                    records::note_line(ui.ctx(), &doc.db, (t, rec), was);
                }
                // APP-11: the runs follow the text typed.
                if let Some(tb) = doc.db.table_mut(t, rec) {
                    let st = tb.styled(rec, key);
                    tb.set_styled(rec, key, st);
                }
                // A global's value is the table's: the record is neither
                // opened nor stamped (REC-02 §2.2).
                if global {
                    ui.data_mut(|d| d.insert_temp(global_typed_id(), true));
                    // REC-02 v1.1 §2.2, v1.2 J07–J09: relationships keep the
                    // value from before the typing (or paste) until the
                    // field is exited.
                    if let (Some(tb), Some(v)) =
                        (doc.db.tables.iter_mut().find(|x| x.id == t), start)
                    {
                        tb.held_globals.entry(key).or_insert(v);
                    }
                } else {
                    doc.db.touch(t, rec);
                }
            }
            if left && let Some(tb) = doc.db.tables.iter_mut().find(|x| x.id == t) {
                tb.held_globals.remove(&key);
            }
            let state = (changed, left, read, refusing);
            let edit = (edit_id, edit_before, sys_loc.as_ref());
            commit_entry(ui, &mut doc.db, (t, rec, key), state, edit);
        }
    }
}

/// A record of table `t` was typed into: this file is to be written, or,
/// for another file's record, its commit writes that file.
pub(crate) fn typed(ui: &egui::Ui, t: u32, dirty: &mut bool) {
    if fmp12::graph::external_source(t).is_some() {
        ui.data_mut(|d| d.insert_temp(foreign_typed_id(), true));
    } else {
        *dirty = true;
    }
}

fn foreign_typed_id() -> egui::Id {
    egui::Id::NULL.with("bc_foreign_typed")
}

/// Set by a field drawn this frame when its typing went to a global.
fn global_typed_id() -> egui::Id {
    egui::Id::NULL.with("bc_global_typed")
}

/// The record's date, time or timestamp being edited in the system's form
/// (LAY-03 v1.12 V66), `sys_loc` its type and the file's locale: before
/// the editor, `s` (the record's text) becomes the edit box's text, kept
/// with the form it started from while edited. Returns the record's text
/// and that form, for [`system_edit_end`].
pub(crate) fn system_edit(
    ui: &egui::Ui,
    edit_id: egui::Id,
    s: &mut String,
    sys_loc: Option<&(fmp12::schema::DataType, fmp12::schema::Locale)>,
) -> Option<(String, String)> {
    let (dt, loc) = sys_loc?;
    let focused = ui.memory(|m| m.has_focus(edit_id));
    let kept = ui.data(|d| d.get_temp::<(String, String)>(edit_id.with("system_form")));
    if !focused && kept.is_none() {
        return None;
    }
    let (init, buf) = kept.unwrap_or_else(|| {
        let f = system_form(s, *dt, loc);
        (f.clone(), f)
    });
    Some((std::mem::replace(s, buf), init))
}

/// After the editor of [`system_edit`]: the record's text back in `s`.
/// Left (also when the focus went elsewhere without the editor saying so,
/// `focused` its state before the editor) unchanged, nothing is written;
/// changed, `s` holds the typed text to read and the record's text is
/// returned.
pub(crate) fn system_edit_end(
    ui: &egui::Ui,
    (edit_id, (t, rec, key), focused, refusing): (egui::Id, (u32, usize, u32), bool, bool),
    s: &mut String,
    held: Option<(String, String)>,
    left: &mut bool,
    changed: &mut bool,
) -> Option<String> {
    let (raw, init) = held?;
    let sys_id = edit_id.with("system_form");
    let typed = std::mem::replace(s, raw);
    if !*left && (focused || refusing) {
        ui.data_mut(|d| d.insert_temp(sys_id, (init, typed)));
        return None;
    }
    *left = true;
    ui.data_mut(|d| d.remove_temp::<(String, String)>(sys_id));
    if typed == init {
        // Unchanged: the stored text stays.
        *changed = false;
        let m = egui::Id::NULL.with(("modified", t, rec, key));
        ui.data_mut(|d| d.remove_temp::<bool>(m));
        return None;
    }
    Some(std::mem::replace(s, typed))
}

/// [`commit_field`] for an editor `edit_id` (form or Table view):
/// `state` is (changed, left, read, refusing), `edit_before` the
/// record's text before the edit when known. A refused entry (LAY-03
/// v1.12 §2.11.2, V64, V69, V72) keeps the typed text in the active
/// field, the insertion point after it, nothing stored; the alert asks.
pub(crate) fn commit_entry(
    ui: &egui::Ui,
    db: &mut Database,
    (t, rec, key): (u32, usize, u32),
    (changed, left, read, refusing): (bool, bool, bool, bool),
    (edit_id, edit_before, sys_loc): (
        egui::Id,
        Option<String>,
        Option<&(fmp12::schema::DataType, fmp12::schema::Locale)>,
    ),
) {
    let first = edit_id.with("refused_was");
    let Some(msg) = commit_field(ui, db, (t, rec, key), changed, left, read) else {
        if left && !refusing {
            ui.data_mut(|d| d.remove_temp::<String>(first));
        }
        return;
    };
    let was = ui
        .data(|d| d.get_temp::<String>(first))
        .or(edit_before)
        .or_else(|| ui.data(|d| d.get_temp::<String>(edit_id.with("before"))))
        .unwrap_or_default();
    let raw = db.table_mut(t, rec).and_then(|x| x.raw_mut(rec, key));
    let typed = raw.as_ref().map_or(0, |s| s.chars().count());
    if let (Some(s), Some((dt, loc))) = (raw, sys_loc) {
        // Under the system's settings the record keeps its text; the edit
        // box keeps the typed one.
        let typed = std::mem::replace(s, was.clone());
        let init = system_form(&was, *dt, loc);
        let sys_id = edit_id.with("system_form");
        ui.data_mut(|d| d.insert_temp(sys_id, (init, typed)));
    }
    ui.data_mut(|d| {
        d.insert_temp(first, was.clone());
        d.insert_temp(edit_id.with("refocus"), true);
        d.insert_temp(
            refused_id(),
            Refused {
                msg,
                edit: edit_id,
                at: (t, rec, key),
                was,
                typed,
            },
        );
    });
    ui.memory_mut(|m| m.request_focus(edit_id));
    set_cursor(ui.ctx(), edit_id, typed);
}

/// Whether the refusal alert of editor `edit_id` is open: the field is not
/// left meanwhile.
pub(crate) fn refusing(ui: &egui::Ui, edit_id: egui::Id) -> bool {
    ui.data(|d| d.get_temp::<Refused>(refused_id()))
        .is_some_and(|x| x.edit == edit_id)
}
/// Once a field changed and is left (or a value is picked), lookups
/// matching on it copy again, as in FileMaker. `read`: the text is the
/// typed one, read by [`Database::entered_text`] (LAY-03 v1.11–v1.12:
/// completed, refused, or read in the system's form under its settings).
/// A refusal stores nothing and gives FileMaker's message; the field
/// stays modified.
fn commit_field(
    ui: &egui::Ui,
    db: &mut Database,
    (t, rec, field): (u32, usize, u32),
    changed: bool,
    left: bool,
    read: bool,
) -> Option<String> {
    let key = egui::Id::NULL.with(("modified", t, rec, field));
    if changed {
        ui.data_mut(|d| d.insert_temp(key, true));
        // The field could be modified before; a global opens no record.
        if db.table(t).is_some_and(|x| !x.is_global(field)) {
            db.hold(t, rec);
        }
    }
    if !left || !ui.data_mut(|d| d.remove_temp::<bool>(key)).unwrap_or(false) {
        return None;
    }
    let v = db
        .table(t)
        .and_then(|x| x.raw(rec, field).cloned())
        .unwrap_or_default();
    let v = if read {
        match db.entered_text(t, field, &v) {
            Ok(v) => v,
            Err(refusal) => {
                let msg = refusal_text(&refusal);
                ui.data_mut(|d| d.insert_temp(key, true));
                return Some(msg);
            }
        }
    } else {
        v
    };
    db.set_values(t, rec, &[(field, v)]);
    None
}

/// The refusal alert's message in the interface's language, French as in
/// LAY-03 v1.12 §2.11.2 (🔸 FileMaker's English was not observed).
fn refusal_text(r: &engine::Refusal) -> String {
    use engine::Refusal::{Date, Timestamp};
    match (r, i18n::french()) {
        (Date(x), true) => format!(
            "La valeur de cette rubrique doit être une date valable comprise entre \
             l'an 1 et l'an 4000 au format “{x}”."
        ),
        (Timestamp(x), true) => format!(
            "La valeur de cette rubrique doit être un horodatage valable compris entre \
             1 et 4000 et inclure une heure correcte au format “{x}”."
        ),
        (Date(x), false) => format!(
            "The value in this field must be a valid date between the years 1 and 4000, \
             in the format “{x}”."
        ),
        (Timestamp(x), false) => format!(
            "The value in this field must be a valid timestamp between the years 1 and 4000 \
             and include a valid time, in the format “{x}”."
        ),
    }
}

/// A refused entry waiting for its alert (LAY-03 v1.12 §2.11.2): the
/// message, the field's editor, its value key, the value before the
/// edit, and the typed text's length in characters.
#[derive(Clone)]
struct Refused {
    msg: String,
    edit: egui::Id,
    at: (u32, usize, u32),
    was: String,
    typed: usize,
}

fn refused_id() -> egui::Id {
    egui::Id::NULL.with("bc_refused")
}

/// A refused entry waits for its alert's answer.
fn entry_refused(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Refused>(refused_id())).is_some()
}

/// The refused-entry alert's size, frame included (LAY-03 v1.13 V71,
/// v1.14 V76): 152 high; the message wrapped at word boundaries below
/// [`REFUSED_WRAP`], its box as wide as the widest line, the alert that
/// box plus 82 (68 left, 14 right); centred on the window.
fn refused_alert_size(ctx: &egui::Context, msg: &str) -> [f32; 2] {
    // FileMaker's box is the line plus 2–3 px; Segoe UI here draws these
    // lines 1–2 px wider (423 and 432 for its 421 and 431), so plus 1
    // gives its 424 and 433.
    let message_box = wpf::wrapped_width(ctx, msg, REFUSED_WRAP) + 1.0;
    [(message_box + 82.0).max(REFUSED_MIN_WIDTH), 152.0]
}

/// 🔸 The wrap limit lies between 432 and about 445 px (V76); 438, the
/// middle, wraps both measured messages where FileMaker does.
const REFUSED_WRAP: f32 = 438.0;
/// 🔸 Not measured (no short refusal message): wide enough for « Rétablir
/// la rubrique » (23 + 117) and « OK » (75, 16 from the edge) 6 px apart.
const REFUSED_MIN_WIDTH: f32 = 237.0;

/// Puts the insertion point of editor `id` at character `at`.
/// LAY-02 v1.13 §2.11 *Sélectionner tout le contenu à la saisie*: the
/// `n` characters of editor `id` selected.
fn select_all_text(ctx: &egui::Context, id: egui::Id, n: usize) {
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let (a, b) = (egui::text::CCursor::new(0), egui::text::CCursor::new(n));
    st.cursor
        .set_char_range(Some(egui::text::CCursorRange::two(a, b)));
    st.store(ctx, id);
}

/// LAY-02 v1.15 §2.11.1, Browse mode, in the focused editor `id`: without
/// *Tabulation*, Tab types a tab character (X44); without *Retour* (the
/// default), Return types a new line, a CR as values keep it (X45). Typed
/// over the selection of `s`; true when something was typed.
fn typed_breaks(ui: &egui::Ui, id: egui::Id, flags: u64, s: &mut String) -> bool {
    use fmp12::layouts::field_flags as ff;
    if !ui.memory(|m| m.has_focus(id)) {
        return false;
    }
    let mut typed = String::new();
    ui.input_mut(|i| {
        let none = egui::Modifiers::NONE;
        if flags & ff::FO_NEXT_TAB == 0 && i.consume_key(none, egui::Key::Tab) {
            typed.push('\t');
        }
        if flags & ff::FO_NEXT_RETURN == 0 && i.consume_key(none, egui::Key::Enter) {
            typed.push('\r');
        }
    });
    if typed.is_empty() {
        return false;
    }
    let (at, n) = editing::selection(ui.ctx(), id);
    let byte = |c: usize| s.char_indices().nth(c).map_or(s.len(), |(b, _)| b);
    let (a, b) = (byte(at), byte(at + n));
    s.replace_range(a..b, &typed);
    set_cursor(ui.ctx(), id, at + typed.chars().count());
    true
}

fn set_cursor(ctx: &egui::Context, id: egui::Id, at: usize) {
    let mut st = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let c = egui::text::CCursor::new(at);
    st.cursor
        .set_char_range(Some(egui::text::CCursorRange::one(c)));
    st.store(ctx, id);
}

/// The text the edit box of a date, time or timestamp shows under the
/// system's settings: the display's « as entered » text (LAY-03 v1.12
/// V66), else the stored text.
fn system_form(raw: &str, dt: fmp12::schema::DataType, loc: &fmp12::schema::Locale) -> String {
    let v = engine::typed_in(raw, dt, loc);
    let f = fmp12::formats::Format::new_default();
    print::format::apply_stored(&f, &v, Some(raw), loc).map_or_else(|| raw.to_string(), |x| x.0)
}

/// SCR-21 v1.2 §2.3.2: a password input gives accessibility no text (read
/// back as empty): no value, and egui's text runs (one row, chunks of 255
/// bullets) become empty hidden nodes, so no value is derived from them.
fn hide_password_text(ctx: &egui::Context, id: egui::Id, len: usize) {
    use egui::accesskit::{Node, Role};
    ctx.accesskit_node_builder(id, |n| {
        n.clear_value();
        n.clear_text_selection();
    });
    for chunk in 0..len.div_ceil(255).max(1) {
        ctx.accesskit_node_builder(id.with(0usize).with(chunk), |n| {
            *n = Node::new(Role::GenericContainer);
            n.set_hidden();
        });
    }
}
impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        windows::begin_frame(ui.ctx());
        windows::list_files(self);
        // Quitting: everything is written first, or asked about.
        if ui.input(|i| i.viewport().close_requested()) && !self.quit() {
            ui.ctx()
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        self.file_frame(ui);
        #[cfg(target_arch = "wasm32")]
        web_unsaved_warning(std::iter::once(&*self).chain(&self.others).any(|a| a.dirty));
        // Web viewers live in the main window, the first file's.
        webview::sync(ui.ctx(), frame);
        self.web_calls(ui.ctx().embed_viewports());
    }
}

impl App {
    /// One frame of an open file: its scripts and dialogs, then its windows
    /// (`windows.rs`), then the other open files in their own OS windows.
    fn file_frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let picked = self.incoming.borrow_mut().take();
        if let Some((name, bytes)) = picked {
            self.open_more(name, bytes);
        }
        self.external_tables(&ctx);
        // Get ( CacheFileName ) and Get ( EncryptionState ) of this file,
        // for every calculation.
        calc::functions::set_cache_number(self.cache_number.max(1));
        calc::functions::set_encryption_state(
            self.doc
                .as_ref()
                .and_then(|d| d.file.encryption())
                .map(|e| e.shared_id.clone()),
        );
        // Drag and drop (Preferences › Allow drag and drop): read
        // synchronously on desktop, asynchronously in the browser.
        let drops = ctx.input(|i| i.raw.dropped_files.clone());
        let drops = self.drop_on_container(&ctx, drops);
        for f in drops.into_iter().filter(|_| prefs::get().drag_drop) {
            let name = f
                .path()
                .file_name()
                .map_or("BaseCraft".into(), |n| n.to_string_lossy().into_owned());
            #[cfg(not(target_arch = "wasm32"))]
            if f.path().is_file() {
                self.open_path(f.path());
            } else {
                match f.bytes() {
                    Ok(b) => self.open_more(name, b),
                    Err(e) => self.error = Some(e),
                }
            }
            #[cfg(target_arch = "wasm32")]
            {
                let slot = self.incoming.clone();
                let ctx = ctx.clone();
                wasm_bindgen_futures::spawn_local(async move {
                    if let Ok(b) = f.bytes_async().await {
                        *slot.borrow_mut() = Some((name, b));
                        ctx.request_repaint();
                    }
                });
            }
        }
        self.layout_dialogs(&ctx);
        objects::url_confirmation(&ctx, &mut self.objs);
        self.records_dialogs(&ctx);
        self.m5_frame(&ctx);
        self.security_dialogs(&ctx);
        self.custom_functions_dialog(&ctx);
        self.custom_menus_dialog(&ctx);
        self.data_sources_dialog(&ctx);
        self.manage_database_dialog(&ctx);
        self.value_lists_dialog(&ctx);
        self.manage_layouts_window(&ctx);
        self.spell_frame();
        self.spelling_dialogs(&ctx);
        self.containers_dialog(&ctx);
        self.manage_themes_dialog(&ctx);
        self.print_dialog(&ctx);
        self.page_setup_dialog(&ctx);
        self.addons_dialog(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        self.recover_dialog(&ctx);
        self.prefs_dialog(&ctx);
        self.editing_frame(&ctx);
        let mut kept = None;
        let mut entered = Vec::new();
        for (o, ev) in std::mem::take(&mut self.obj_events) {
            if kept == Some(o) {
                continue;
            }
            if ev == event::OBJECT_VALIDATE {
                let t = self.object_trigger(o, ev);
                if !self.run_pre(t, Default::default()) {
                    // The field keeps the focus and stays modified; its
                    // OnObjectSave and OnObjectExit do not fire.
                    kept = Some(o);
                    let v = egui::Id::NULL.with(("bc_validate", o));
                    type Left = (egui::Id, egui::Id, Option<usize>);
                    if let Some((edit, m, row)) = ctx.data(|d| d.get_temp::<Left>(v)) {
                        ctx.data_mut(|d| d.insert_temp(m, true));
                        self.keep_field(&ctx, o, edit, row);
                    }
                }
                continue;
            }
            // OnObjectSave runs now, so that it comes before OnObjectExit.
            if ev == event::OBJECT_SAVE && self.active.is_none() {
                let t = self.object_trigger(o, ev);
                self.run_pre(t, Default::default());
                continue;
            }
            // OnObjectExit's False keeps the focus in the field.
            if ev == event::OBJECT_EXIT {
                let t = self.object_trigger(o, ev);
                if !self.run_pre(t, Default::default()) {
                    kept = Some(o);
                    let x = egui::Id::NULL.with(("bc_exit", o));
                    type Left = (egui::Id, Option<usize>);
                    if let Some((edit, row)) = ctx.data(|d| d.get_temp::<Left>(x)) {
                        self.keep_field(&ctx, o, edit, row);
                    }
                }
                continue;
            }
            if ev == event::OBJECT_ENTER {
                entered.push(o);
                continue;
            }
            self.fire_object(o, ev);
        }
        // Entering another field, unless the one left kept the focus.
        for o in entered.into_iter().filter(|_| kept.is_none()) {
            self.m8.focus = Some(o);
            self.m8.portal_row = self.m8.entered_row;
            self.fire_object(o, event::OBJECT_ENTER);
        }
        if let Some(step) = self.pending_step.take() {
            self.run_button(step, ctx.input(|i| i.time));
        }
        if let Some(id) = self.pending_script.take() {
            self.start_run(false, |e, h| e.start(h, id, None));
        }
        self.run_triggers();
        self.script_wait_ui(&ctx);
        if let Some(d) = self.doc.as_ref() {
            self.workspace.ui(&ctx, d);
        }
        // REC-07 §2.1 (X14): a script with unbalanced or nested transaction
        // blocks is not saved; the workspace stays open.
        let refused = self.workspace.save.then(|| {
            self.workspace
                .scripts
                .iter()
                .find_map(|s| script::check_transaction_blocks(&s.steps).err())
        });
        if let Some(Some(msg)) = refused {
            self.workspace.save = false;
            self.workspace.open = true;
            self.workspace.run = None;
            self.messages.push((String::new(), msg.to_string()));
        }
        if std::mem::take(&mut self.workspace.save)
            && let Some(e) = self.engine.as_mut()
        {
            e.scripts = self.workspace.scripts.clone();
            self.workspace.dirty = false;
            self.dirty = true;
        }
        if let Some(id) = self.workspace.run.take() {
            // Debug: the Script Debugger stops at the first step.
            if std::mem::take(&mut self.workspace.debug) {
                self.debugger.open = true;
            }
            self.pending_script = Some(id);
        }
        if let Some((title, msg)) = self.messages.first().cloned() {
            // FND-01 §2.8, alerts A and R: *Annuler* goes back to the found
            // set before. ponytail: OK stands for *Continuer*, whose effect
            // (and *Autre requête*'s) is not described.
            let find = self.mode() == Mode::Find
                && [toolbar::NO_RECORDS, toolbar::EMPTY_REQUEST]
                    .iter()
                    .any(|m| toolbar::tx(m) == msg);
            egui::Modal::new(egui::Id::NULL.with("script_dialog")).show(&ctx, |ui| {
                ui.set_max_width(420.0);
                if !title.is_empty() {
                    ui.heading(title);
                }
                ui.label(msg);
                // Enter and Escape close it, as an alert's OK.
                let key = |k| ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, k));
                let mut ok = key(egui::Key::Enter) | key(egui::Key::Escape);
                let mut cancel = false;
                ui.horizontal(|ui| {
                    ok |= ui.button("OK").clicked();
                    cancel = find && ui.button(tr("Cancel")).clicked();
                });
                if ok || cancel {
                    self.messages.remove(0);
                }
                if cancel {
                    self.cancel_find();
                }
            });
        }
        if let Some((msg, can_override)) = self.alert.clone() {
            // VIS-57: 293 × 145 px; Rétablir l'enregistrement on the left,
            // Oui (leave the value) and Non (back to the field).
            let revert = (tr("Revert Record"), [11.0, 115.0, 137.0, 22.0]);
            let no = [224.0, 115.0, 60.0, 22.0];
            let buttons = if can_override {
                vec![
                    revert,
                    (tr("Yes"), [157.0, 115.0, 60.0, 22.0]),
                    (tr("No"), no),
                ]
            } else {
                vec![revert, ("OK", no)]
            };
            let hit = wpf::alert(
                &ctx,
                "validation",
                [293.0, 145.0],
                (&msg, [61.0, 42.0]),
                None,
                &buttons,
            );
            if let Some(i) = hit {
                self.alert = None;
                match i {
                    0 => self.revert_record(),
                    1 if can_override => {
                        match self.editing {
                            Some((t, r)) => self.finish_commit(t, r),
                            None => self.save_foreign(),
                        };
                    }
                    _ => {}
                }
            }
        }
        self.refused_alert(&ctx);
        self.data_viewer_window(&ctx);
        self.launch_window(&ctx);
        self.windows_frame(ui);
        self.editing_end_frame(&ctx);
        self.flush();
        self.close_question(&ctx);
        self.others_frame(&ctx);
    }

    /// A trigger's False: the focus goes back to field object `o` (its
    /// editor `edit`, in the portal row of record `row`), and the shortcut
    /// it was left for is dropped.
    fn keep_field(&mut self, ctx: &egui::Context, o: u64, edit: egui::Id, row: Option<usize>) {
        self.edits.held = None;
        objects::focus_taken(ctx);
        ctx.data_mut(|d| {
            d.insert_temp(edit.with("refocus"), true);
            d.insert_temp(objects::focus_id(), o);
            if let Some(r) = row {
                d.insert_temp(objects::focus_row_id(), r);
            }
        });
    }

    /// A refused date, time or timestamp entry (LAY-03 v1.12 §2.11.2): the
    /// warning alert with « Rétablir la rubrique » on the left and « OK »
    /// (the default) on the right. OK goes back to the field, its typed
    /// text and the insertion point after it; Rétablir gives the field its
    /// value before the edit back and leaves it, nothing stored.
    fn refused_alert(&mut self, ctx: &egui::Context) {
        // egui gives a field no focus while the alert is the top layer.
        if let Some((edit, typed)) = self.edits.back
            && ctx.memory(|m| m.top_modal_layer().is_none())
        {
            self.edits.back = None;
            if !ctx.memory(|m| m.has_focus(edit)) {
                ctx.memory_mut(|m| m.request_focus(edit));
                set_cursor(ctx, edit, typed);
            }
        }
        let Some(rf) = ctx.data(|d| d.get_temp::<Refused>(refused_id())) else {
            return;
        };
        let size = refused_alert_size(ctx, &rf.msg);
        let buttons = [
            (tr("Revert Field"), [23.0, 115.0, 117.0, 22.0]),
            ("OK", [size[0] - 91.0, 115.0, 75.0, 22.0]),
        ];
        let Some(i) = wpf::centred_alert(
            ctx,
            "refused_entry",
            size,
            [18.0, 41.0],
            (&rf.msg, [68.0, 42.0]),
            &buttons,
        ) else {
            return;
        };
        ctx.data_mut(|d| d.remove::<Refused>(refused_id()));
        if i != 0 {
            ctx.data_mut(|d| d.insert_temp(rf.edit.with("refocus"), true));
            ctx.memory_mut(|m| m.request_focus(rf.edit));
            set_cursor(ctx, rf.edit, rf.typed);
            self.edits.back = Some((rf.edit, rf.typed));
            ctx.request_repaint();
            return;
        }
        let (t, rec, key) = rf.at;
        if let Some(s) = self
            .doc
            .as_mut()
            .and_then(|d| d.db.table_mut(t, rec))
            .and_then(|x| x.raw_mut(rec, key))
        {
            *s = rf.was;
        }
        ctx.data_mut(|d| {
            d.remove_temp::<bool>(egui::Id::NULL.with(("modified", t, rec, key)));
            d.remove_temp::<(String, String)>(rf.edit.with("system_form"));
            d.remove_temp::<String>(rf.edit.with("refused_was"));
        });
        ctx.memory_mut(|m| m.surrender_focus(rf.edit));
    }

    /// Keyboard shortcuts of a window (FileMaker 26 on Windows).
    fn window_keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers as M};
        // SCH-08 v1.6 §2.10: a custom menu item's own shortcut first.
        if self.custom_menu_keys(ctx) {
            return;
        }
        let key = |m: M, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if self.engine.is_some() && key(M::COMMAND | M::SHIFT, Key::S) {
            self.open_workspace();
            focus_tool_window(ctx, workspace::KEY);
        }
        // File › Manage › Database… (before Ctrl+D takes it).
        if self.doc.as_ref().is_some_and(|d| d.db.full_access())
            && key(M::COMMAND | M::SHIFT, Key::D)
        {
            self.open_manage_database();
        }
        // File › Manage › Layouts… (APP-01 v1.1).
        if self.doc.as_ref().is_some_and(|d| d.db.full_access()) && key(M::COMMAND | M::ALT, Key::T)
        {
            self.open_manage_layouts(ctx);
        }
        // File › Hosts › Show Hosts…, Favorites › Show Favorites…, Quick
        // Open… (APP-01).
        if key(M::COMMAND | M::SHIFT, Key::O) {
            self.remote_command(remote_ui::RemoteCommand::Open);
        }
        if key(M::COMMAND | M::ALT, Key::O) {
            self.launch.tab = Some(launch::Tab::Favorites);
            self.launch.open = self.doc.is_some();
        }
        if key(M::COMMAND, Key::K) {
            self.launch.tab = Some(launch::Tab::Recent);
            self.launch.open = self.doc.is_some();
        }
        if key(M::COMMAND, Key::O) {
            self.open_dialog(ctx);
        }
        if key(M::COMMAND, Key::Q) {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
        }
        if self.doc.is_none() {
            return;
        }
        if key(M::COMMAND, Key::W) {
            self.close_window();
            return;
        }
        if key(M::COMMAND, Key::L) {
            if self.mode() == Mode::Layout {
                self.leave_layout(design::Then::Exit);
            } else {
                self.enter_layout();
            }
        }
        // Shift and Alt combinations first: Ctrl+F would take Ctrl+Shift+F.
        self.edit_keys(ctx);
        self.record_keys(ctx);
        if self.mode() != Mode::Layout {
            self.mode_keys(ctx);
        } else if self.active.is_none() && ctx.input(|i| !i.modifiers.alt && !i.modifiers.shift) {
            // APP-01 §2.3: the other modes straight from Layout mode (Ctrl
            // alone: Ctrl+Alt+F is Arrange › Bring to Front).
            if key(M::COMMAND, Key::B) {
                self.leave_layout(design::Then::Exit);
            } else if key(M::COMMAND, Key::F) {
                self.leave_layout(design::Then::Find);
            } else if key(M::COMMAND, Key::U) {
                self.leave_layout(design::Then::Preview);
            }
        }
    }

    /// One window of the file: menus, status toolbar, layout bar and the
    /// layout (or Layout mode). `keys`: this window takes the keyboard.
    fn window_ui(&mut self, ui: &mut egui::Ui, keys: bool) {
        let ctx = ui.ctx().clone();
        // A running script (Suspend::Busy) locks the window as in
        // FileMaker: only Esc and Ctrl+. reach it (`script_wait_ui`).
        let busy = matches!(
            self.active.as_ref().map(|a| &a.wait),
            Some(script::Suspend::Busy)
        );
        if busy {
            ui.disable();
        }
        // A modal dialog or alert open: the keys are its own.
        let modal = ctx.memory(|m| m.top_modal_layer().is_some());
        let keys = keys && !busy && !modal;
        self.end_field_first(&ctx, keys);
        // Manage Database takes the keys (its type shortcuts) while open.
        // So does « Définir un Raccourci » (SCH-08 v1.6 §2.10).
        if keys && self.manage_db.is_none() && !custom_menus_ui::capturing(&ctx) {
            self.window_keys(&ctx);
            self.keystrokes(&ctx);
        }
        if self.doc.is_some() && self.mode() != Mode::Layout {
            self.layout_size(ui.max_rect().size());
        }
        // SCR-16 v1.2 §2.4: a Card has neither menu bar nor toolbar.
        let card = self.win.style() == fmstore::windows::STYLE_CARD;
        self.edits.menu_bar = (!card).then(|| {
            let bar = egui::Panel::top("menu").show(ui, |ui| self.menu_bar(ui));
            bar.response.rect
        });
        // APP-13 §2.1 (W05): a hidden window shows as the empty
        // application window, with its menus (Show Window).
        if self.doc.is_some() && self.is_hidden_front() {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE.fill(chrome::rgb(0xD8D8D8)))
                .show(ui, |_| {});
            return;
        }
        self.remote_frame(ui);
        if self.doc.is_some() && self.win.toolbar && !card {
            let status = egui::Panel::top("status")
                .frame(egui::Frame::NONE)
                .exact_size(chrome::TOOLBAR + chrome::BAR + 2.0)
                .show_separator_line(false);
            status.show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                if self.phone {
                    // Wider than a phone: scrolled sideways.
                    egui::ScrollArea::horizontal().show(ui, |ui| {
                        self.status_toolbar(ui);
                        self.layout_bar(ui);
                    });
                } else {
                    self.status_toolbar(ui);
                    self.layout_bar(ui);
                }
            });
        }
        // APP-11 §2.2: View › Formatting Bar, under the layout bar.
        if self.doc.is_some()
            && !card
            && self.mode() == Mode::Browse
            && self.menu_state.formatting_bar
            && self.formatting_bar_allowed()
        {
            egui::Panel::top("format_bar")
                .frame(
                    egui::Frame::NONE
                        .fill(chrome::rgb(0xE6E6E6))
                        .inner_margin(2.0),
                )
                .exact_size(26.0)
                .show(ui, |ui| self.formatting_bar(ui));
        }
        // APP-15 §2.6: View › Ruler, under the layout bar.
        if self.doc.is_some()
            && !card
            && self.app15.ruler
            && matches!(self.mode(), Mode::Browse | Mode::Find)
        {
            egui::Panel::top("app15_ruler")
                .frame(egui::Frame::NONE)
                .exact_size(16.0)
                .show(ui, app15::ruler);
        }
        if let (Some(ds), Some(d)) = (self.designer.as_mut(), self.doc.as_ref()) {
            // View › Inspectors › Inspector.
            // The Objects pane and the Inspector at FileMaker's widths.
            let pane = |id: &str, left: bool, w: f32| {
                let p = if left {
                    egui::Panel::left(id.to_owned())
                } else {
                    egui::Panel::right(id.to_owned())
                };
                p.exact_size(w)
                    .resizable(false)
                    .frame(egui::Frame::NONE)
                    .show_separator_line(false)
            };
            if ds.show_objects {
                pane("objects", true, design::panes::OBJECTS_W)
                    .show(ui, |ui| ds.objects_pane(ui, d));
            }
            if ds.show_inspector {
                pane("inspector", false, design::panes::INSPECTOR_W)
                    .show(ui, |ui| ds.inspector_pane(ui, d));
            }
            ds.extra_inspectors(ui.ctx(), d);
            let canvas = egui::Frame::NONE.fill(chrome::rgb(0xD8D8D8));
            egui::CentralPanel::default().frame(canvas).show(ui, |ui| {
                chrome::region(ui, ui.max_rect(), toolbar::tx("Content"));
                if let Some(e) = &self.error {
                    ui.colored_label(Color32::RED, e);
                }
                ui.spacing_mut().scroll = egui::style::ScrollStyle {
                    bar_width: 17.0,
                    bar_inner_margin: 0.0,
                    bar_outer_margin: 0.0,
                    ..egui::style::ScrollStyle::solid()
                };
                egui::ScrollArea::both()
                    .auto_shrink(false)
                    .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysVisible)
                    .show(ui, |ui| ds.canvas(ui, d));
            });
            if keys {
                fmclip::layout_keys(ds, d, &ctx);
                ds.keys(&ctx);
            }
            return;
        }
        if self.doc.is_none() {
            egui::CentralPanel::default()
                .frame(egui::Frame::NONE)
                .show(ui, |ui| {
                    if let Some(e) = &self.error {
                        egui::Frame::NONE
                            .inner_margin(4.0)
                            .show(ui, |ui| ui.colored_label(Color32::RED, e));
                    }
                    self.launch_center(ui);
                });
            return;
        }
        let full = ui.max_rect().size();
        let page = egui::Frame::NONE.fill(Color32::WHITE);
        egui::CentralPanel::default().frame(page).show(ui, |ui| {
            chrome::region(ui, ui.max_rect(), toolbar::tx("Content"));
            let content = ui.max_rect().size();
            self.wins.chrome = Some(full - content);
            let (screen, m) = ui.input(|i| (i.viewport().monitor_size, i.modifiers));
            self.focus_seen = app_focus(ui.ctx());
            // CAL-21, CAL-34: layout calculations see this window.
            let front = self.script_window().map(|mut w| {
                w.found = Default::default();
                w.host.content = Some((content.x as f64, content.y as f64));
                engine::Front(Some(std::sync::Arc::new(script::FrontWindow(w))))
            });
            if let (Some(f), Some(d)) = (front, self.doc.as_mut()) {
                d.db.windows.front = f;
            }
            self.seen = script::HostInfo {
                content: Some((content.x as f64, content.y as f64)),
                screen: screen.map(|s| (s.x as f64, s.y as f64)),
                scale: Some(ui.ctx().pixels_per_point() as f64),
                // Shift 1, Ctrl 4, Alt/Option 8, Command 16 (egui does
                // not report Caps Lock, 2).
                modifier_keys: Some(
                    m.shift as u32
                        | (m.ctrl as u32) << 2
                        | (m.alt as u32) << 3
                        | (m.mac_cmd as u32) << 4,
                ),
                ..Default::default()
            };
            if let Some(e) = &self.error {
                ui.colored_label(Color32::RED, e);
            }
            self.dirty_before = Some(std::mem::take(&mut self.dirty));
            // Windows' scroll bar: 17 pt, always there (VIS-01 §3).
            ui.spacing_mut().scroll = egui::style::ScrollStyle {
                bar_width: 17.0,
                bar_inner_margin: 0.0,
                bar_outer_margin: 0.0,
                ..egui::style::ScrollStyle::solid()
            };
            let wide = self
                .doc
                .as_ref()
                .and_then(|d| d.layouts.get(self.layout))
                .is_some_and(|l| l.width as f32 + 17.0 > ui.available_width());
            let area = if wide {
                egui::ScrollArea::both()
            } else {
                egui::ScrollArea::vertical()
            };
            // Table view's scroll bars come when needed (VIS-33).
            let bars = if self.view == View::Table && self.mode() == Mode::Browse {
                egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded
            } else {
                egui::scroll_area::ScrollBarVisibility::AlwaysVisible
            };
            // Scroll Window (SCR-16 v1.3 §2.5), one step a frame: from the
            // offset, window and content heights of the last frame.
            let me = self.front_name();
            let seen = windows::body_scroll_id(self.wins.file, &me);
            let mut area = area;
            if let Some(i) = self.wins.scroll.iter().position(|(n, _)| *n == me) {
                let op = self.wins.scroll.remove(i).1;
                let [o, p, c] = ctx.data(|d| d.get_temp(seen)).unwrap_or([0.0; 3]);
                if let Some(to) = fmstore::runtime::windowsteps::scroll(op, o, p, c) {
                    area = area.vertical_scroll_offset(to as f32);
                }
                ctx.request_repaint();
            }
            let out = area
                .auto_shrink(false)
                .scroll_bar_visibility(bars)
                .show(ui, |ui| {
                    if self.phone {
                        self.zoomed_content(ui);
                    } else {
                        self.content(ui);
                    }
                });
            let now = [
                out.state.clamped_offset().y,
                out.inner_rect.height(),
                out.content_size.y,
            ]
            .map(f64::from);
            ctx.data_mut(|d| d.insert_temp(seen, now));
            self.take_lines(ui.ctx());
            // Typing into a global opens no record (REC-02 §2.2).
            let global = ui
                .ctx()
                .data_mut(|d| d.remove_temp::<bool>(global_typed_id()));
            let foreign = ui
                .ctx()
                .data_mut(|d| d.remove_temp::<bool>(foreign_typed_id()));
            if (self.dirty && global.is_none() || foreign.is_some())
                && self.mode() == Mode::Browse
                && let (Some(t), Some(r)) = (self.table(), self.current_record())
            {
                self.editing = Some((t, r));
            }
            self.dirty |= self.dirty_before.take() == Some(true);
        });
    }

    /// Title of the front window: the window name (the file's name for
    /// its first window), and the mode in Layout mode.
    fn window_title(&self) -> String {
        let Some(d) = self.doc.as_ref().filter(|_| !self.is_hidden_front()) else {
            return "BaseCraft".into();
        };
        let name = if self.win.name.is_empty() {
            d.name.clone()
        } else {
            self.win.name.clone()
        };
        if self.designer.is_some() {
            format!("{name} — {}", tr("Layout Mode"))
        } else {
            name
        }
    }
}

/// The BaseCraft icon, for the main window and the tool windows.
#[cfg(not(target_arch = "wasm32"))]
fn icon() -> Option<std::sync::Arc<egui::IconData>> {
    static ICON: std::sync::OnceLock<Option<std::sync::Arc<egui::IconData>>> =
        std::sync::OnceLock::new();
    ICON.get_or_init(|| {
        eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon/basecraft-256.png"))
            .ok()
            .map(std::sync::Arc::new)
    })
    .clone()
}

/// Brings an open tool window's OS window to the front.
fn focus_tool_window(ctx: &egui::Context, key: &'static str) {
    if !ctx.embed_viewports() {
        ctx.send_viewport_cmd_to(
            egui::ViewportId::from_hash_of(key),
            egui::ViewportCommand::Focus,
        );
    }
}

/// Set on entering Find mode until a find field takes the focus.
fn find_focus_id() -> egui::Id {
    egui::Id::NULL.with("bc_find_focus")
}

/// Field object `o` is the one to enter ([`App::find_focus`]; 0: any).
fn take_find_focus(ctx: &egui::Context, o: u64) -> bool {
    ctx.data_mut(|d| {
        let mine = matches!(d.get_temp::<u64>(find_focus_id()), Some(x) if x == 0 || x == o);
        if mine {
            d.remove::<u64>(find_focus_id());
        }
        mine
    })
}

/// Preferences key of VIS-58's check box: layout changes saved unasked.
const SAVE_LAYOUTS_SILENTLY: &str = "save_layouts_silently";

/// Viewport / window key of the Data Viewer.
const DATA_VIEWER: &str = "data_viewer";

fn creator(app: App) -> eframe::AppCreator<'static> {
    Box::new(|cc| {
        // FileMaker's desktop UI is light (Preferences › Theme).
        prefs::visuals(&cc.egui_ctx);
        fonts::install_ui_font(&cc.egui_ctx);
        fonts::install(&cc.egui_ctx);
        Ok(Box::new(app))
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let mut app = App::default();
    let start = prefs::get();
    if let Some(p) = std::env::args_os().nth(1) {
        app.open_path(std::path::Path::new(&p));
    } else if start.flag("open_at_start") && !start.value("start_file").is_empty() {
        // APP-03 §2.2: « Ouvrir fichier au démarrage ».
        app.open_path(std::path::Path::new(start.value("start_file")));
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_inner_size([1060.0, 980.0])
        .with_app_id("basecraft");
    if let Some(icon) = icon() {
        viewport = viewport.with_icon(icon);
    }
    eframe::run_native(
        "BaseCraft",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        creator(app),
    )
}

/// Browser entry point: runs in the `<canvas id="basecraft">` of index.html.
#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast;
    // index.html's "Loading BaseCraft…" line: removed once the app runs,
    // replaced by the reason when it cannot start.
    let loading = || {
        web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("loading"))
    };
    let fail = move |msg: &str| {
        web_sys::console::error_1(&msg.into());
        if let Some(e) = loading() {
            e.set_text_content(Some(&format!(
                "{msg}\nTry a hard refresh (Ctrl+F5), or a recent Chrome, Edge, Firefox \
                 or Safari with hardware acceleration on."
            )));
        }
    };
    wasm_bindgen_futures::spawn_local(async move {
        let Some(canvas) = web_sys::window()
            .and_then(|w| w.document())
            .and_then(|d| d.get_element_by_id("basecraft"))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            return fail("BaseCraft: no <canvas id=\"basecraft\"> in the page");
        };
        if let Err(e) = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                creator(App::default()),
            )
            .await
        {
            fail(&format!("BaseCraft could not start in this browser: {e:?}"));
        } else if let Some(e) = loading() {
            e.remove();
        }
    });
}

#[cfg(test)]
pub(crate) mod tests {
    #![allow(clippy::unwrap_used, clippy::panic)]
    use super::*;
    use fmp12::scripts::{Calc, DialogButton, Script, Step, StepParams, id};

    pub(crate) fn template(name: &str) -> Option<App> {
        let p =
            std::path::PathBuf::from(r"C:\Program Files\FileMaker\FileMaker Pro\DynamicTemplates")
                .join(name)
                .join("en.fmp12");
        let bytes = std::fs::read(p).ok()?;
        let mut app = App::default();
        app.open(name.into(), bytes);
        Some(app)
    }

    /// Contacts opens on the layout its file options name, Contact Details
    /// (APP-02 v1.1 §2.6: bit `0040` and layout 3; the old rule opened the
    /// first layout), which has no OnLayoutEnter. Going to the Contact
    /// List runs its OnLayoutEnter, "Sort by Name".
    #[test]
    fn layout_enter_trigger_on_open() {
        let Some(mut app) = template("Contacts") else {
            return;
        };
        let d = app.doc.as_ref().unwrap();
        assert_eq!(d.layouts[app.layout].name, "Contact Details");
        assert!(app.trigger_queue.is_empty());
        let list = d
            .layouts
            .iter()
            .position(|l| l.name == "Contact List")
            .unwrap();
        app.go_to_layout(list);
        assert_eq!(app.trigger_queue.front().map(|t| t.0), Some(3));
        app.run_triggers();
        let t = app.table().unwrap();
        assert_eq!(app.sorted.get(&t), Some(&true));
        assert!(app.active.is_none());
    }

    /// A custom dialog waits for the user; the answer resumes the script.
    #[test]
    fn dialog_waits_for_the_user() {
        let Some(mut app) = template("Tasks") else {
            return;
        };
        app.trigger_queue.clear();
        let lit = |s: &str| Some(Calc(fmp12::save::text_literal_tokens(s)));
        let mut d = Step::new(id::SHOW_CUSTOM_DIALOG);
        d.params = StepParams::ShowCustomDialog {
            title: lit("Hello"),
            message: lit("Pick one"),
            buttons: vec![
                DialogButton {
                    label: lit("OK"),
                    commit: true,
                },
                DialogButton {
                    label: lit("Cancel"),
                    commit: false,
                },
            ],
            inputs: Default::default(),
        };
        let mut set = Step::new(id::SET_VARIABLE);
        set.params = StepParams::SetVariable {
            name: "$$choice".into(),
            // Get ( LastMessageChoice )
            value: Some(Calc(vec![0x9B, 0x04, 0x9C, 0x21, 0x05])),
            repetition: None,
        };
        let e = app.engine.as_mut().unwrap();
        e.scripts.push(Script {
            id: 99,
            name: "Ask".into(),
            options: 0,
            steps: vec![d, set],
        });
        app.start_run(false, |e, h| e.start(h, 99, None));
        let Some(Active {
            wait: script::Suspend::Dialog(dlg),
            ..
        }) = app.active.as_ref()
        else {
            panic!("no dialog")
        };
        assert_eq!(dlg.buttons, ["OK", "Cancel"]);
        app.answer(
            script::Answer::Dialog(script::DialogAnswer {
                button: 2,
                inputs: Vec::new(),
            }),
            0.0,
        );
        assert!(app.active.is_none());
        let g = &app.engine.as_ref().unwrap().session.globals;
        assert_eq!(
            g.get(&("$$choice".into(), 1)).map(|v| v.to_text()),
            Some("2".into())
        );
    }

    /// Scripts edited in the workspace go through save_scripts.
    #[test]
    fn workspace_scripts_are_saved() {
        let Some(mut app) = template("Tasks") else {
            return;
        };
        app.open_workspace();
        let n = app.workspace.scripts.len();
        app.workspace.scripts.push(Script {
            id: 50,
            name: "From the workspace".into(),
            options: 0,
            steps: vec![Step::new(id::BEEP)],
        });
        app.workspace.save = true;
        let e = app.engine.as_mut().unwrap();
        e.scripts = app.workspace.scripts.clone();
        let d = app.doc.as_ref().unwrap();
        let b = fmp12::scripts_save::save_scripts(&d.file, &e.scripts).unwrap();
        let back = fmp12::scripts::scripts(&fmp12::File::from_bytes(b).unwrap()).unwrap();
        assert_eq!(back.len(), n + 1);
        assert_eq!(back.last().unwrap().steps[0].id, id::BEEP);
    }
}
