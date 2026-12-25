//! Windows, as FileMaker has them: several windows on the same file (Window
//! › New Window), each with its own layout, mode, found set and sort, and
//! several files open at once.
//!
//! The front window lives in the `App` fields; the file's other windows are
//! the script engine's background windows (`script::Engine::windows`), so
//! New / Select / Close Window in scripts and the Window menu act on the
//! same list. A background window is drawn by swapping it into the `App`
//! fields for the time of its frame. Each window is an OS window (an egui
//! viewport) on desktop, and an `egui::Window` where viewports are embedded
//! (the browser, the UI tests). Activating a window brings it to the front.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use eframe::egui;

use crate::{App, Mode, design};

/// A file's windows, front first, with their [`script::Window::z`].
type Stacked = Vec<(String, u64)>;

thread_local! {
    /// SCH-05 v1.2: every open file's `(file, windows)`, in opening order,
    /// listed by the main window each frame ([`list_files`]).
    static FILES: std::cell::RefCell<Vec<(String, Stacked)>> = Default::default();
    /// The paths of every open file ([`App::open_paths`]).
    static PATHS: std::cell::RefCell<Vec<PathBuf>> = Default::default();
}

/// Whether `p` names one of the `open` files ([`App::open_paths`]).
#[cfg(not(target_arch = "wasm32"))]
pub fn is_open(open: &[PathBuf], p: &std::path::Path) -> bool {
    open.iter().any(|q| fmstore::session::same_file(q, p))
}

/// 🔸 Our wording: the specs do not give FileMaker's.
#[cfg(not(target_arch = "wasm32"))]
pub fn open_already(p: &std::path::Path) -> String {
    let name = p.file_name().unwrap_or_default().to_string_lossy();
    if crate::i18n::french() {
        format!("« {name} » est ouvert et ne peut pas être remplacé. Choisissez un autre nom.")
    } else {
        format!("“{name}” is open and cannot be replaced. Choose another name.")
    }
}

/// Lists the main window's file and the other open files for
/// [`App::other_windows`], and gives each file's calculations every
/// file's windows (SCH-05 v1.4: `WindowNames` in a calculation field).
pub fn list_files(main: &mut App) {
    let all = std::iter::once(&*main)
        .chain(&main.others)
        .filter_map(App::file_windows)
        .collect();
    FILES.with_borrow_mut(|f| *f = all);
    let paths = main
        .own_paths()
        .chain(main.others.iter().flat_map(App::own_paths));
    PATHS.set(paths.collect());
    let lists: Vec<_> = std::iter::once(&*main)
        .chain(&main.others)
        .map(App::all_windows)
        .collect();
    let docs =
        std::iter::once(main.doc.as_mut()).chain(main.others.iter_mut().map(|a| a.doc.as_mut()));
    for (d, all) in docs.zip(lists) {
        if let Some(d) = d {
            d.db.windows.file = d.name.clone();
            d.db.windows.all = all;
        }
    }
}

impl App {
    /// The path of this window's file, open or waiting for its login.
    fn own_paths(&self) -> impl Iterator<Item = PathBuf> + '_ {
        let login = self.security.login.as_ref().filter(|l| l.source.is_none());
        [
            self.doc.as_ref().and_then(|d| d.path.clone()),
            login.and_then(|l| l.path.clone()),
            self.security.ear.as_ref().and_then(|e| e.path.clone()),
        ]
        .into_iter()
        .flatten()
    }

    /// The paths of the files open in BaseCraft: those listed when the
    /// frame began and those opened here since.
    pub(crate) fn open_paths(&self) -> Vec<PathBuf> {
        let others = self.others.iter().flat_map(App::own_paths);
        let mut all: Vec<PathBuf> = self.own_paths().chain(others).collect();
        all.extend(PATHS.with_borrow(Clone::clone));
        all
    }

    fn file_windows(&self) -> Option<(String, Stacked)> {
        let front = std::iter::once((self.front_name(), self.win.z));
        let back = self.engine.iter().flat_map(|e| e.windows.iter().rev());
        let all = front.chain(back.map(|w| (w.name.clone(), w.z))).collect();
        Some((self.doc.as_ref()?.name.clone(), all))
    }

    /// SCH-05 v1.2 (`WindowNames`): the other open files' windows as
    /// `(file, window, z)`: those listed this frame, with this file's own
    /// other files as they are now (one a script just opened).
    pub fn other_windows(&self) -> Vec<(String, String, u64)> {
        let own = self.doc.as_ref().map(|d| d.name.as_str());
        let mut files = FILES.with_borrow(Clone::clone);
        for (name, wins) in self.others.iter().filter_map(App::file_windows) {
            match files.iter_mut().find(|(n, _)| *n == name) {
                Some(f) => f.1 = wins,
                None => files.push((name, wins)),
            }
        }
        files
            .into_iter()
            .filter(|(n, _)| Some(n.as_str()) != own)
            .flat_map(|(n, ws)| ws.into_iter().map(move |(w, z)| (n.clone(), w, z)))
            .collect()
    }

    /// SCH-05 v1.4 (X13): every open file's windows as `(file, window)`,
    /// in stacking order, front first.
    pub fn all_windows(&self) -> Vec<(String, String)> {
        let Some((own, mine)) = self.file_windows() else {
            return Vec::new();
        };
        let mine = mine.into_iter().map(|(w, z)| (own.clone(), w, z));
        let mut all: Vec<_> = mine.chain(self.other_windows()).collect();
        all.sort_by_key(|w| std::cmp::Reverse(w.2));
        all.into_iter().map(|(f, w, _)| (f, w)).collect()
    }

    /// After a script: the other files' windows Select Window brought
    /// forward, and the files Close File closed (SCH-05 v1.3 X12, v1.4).
    // ponytail: only this file's own other files (those its Open File
    // opened); a raise of another file's window is lost.
    pub fn other_files_changed(&mut self, raised: &[(String, String, u64)], closed: &[PathBuf]) {
        for a in &mut self.others {
            let Some(name) = a.doc.as_ref().map(|d| d.name.clone()) else {
                continue;
            };
            for (_, w, z) in raised.iter().filter(|r| r.0 == name) {
                if *w == a.front_name() {
                    a.win.z = *z;
                } else if let Some(i) = a.bg_index(w)
                    && let Some(e) = a.engine.as_mut()
                {
                    e.windows[i].z = *z;
                }
            }
            if closed.iter().any(|p| a.is_file(p)) {
                a.close_file();
                FILES.with_borrow_mut(|f| f.retain(|(n, _)| *n != name));
            }
        }
        self.others.retain(App::busy);
    }
}

/// What a window keeps besides its `script::Window`: the found sets of the
/// other tables, the find requests being edited, Layout mode.
#[derive(Default)]
pub struct Extras {
    found: BTreeMap<u32, Vec<usize>>,
    current: BTreeMap<u32, usize>,
    sorted: BTreeMap<u32, bool>,
    designer: Option<design::Designer>,
    request: BTreeMap<u32, String>,
    omit: bool,
    requests: Vec<(BTreeMap<u32, String>, bool)>,
    req: usize,
    req_was: Option<(usize, crate::FindRequest)>,
    tabs: BTreeMap<u64, u64>,
    page: usize,
    last_sort: BTreeMap<u32, Vec<(u32, engine::Order)>>,
    kept_sorts: BTreeMap<u32, crate::browse::Kept>,
}

/// The windows of one open file.
#[derive(Default)]
pub struct State {
    /// Identifies the file's OS windows (viewport ids).
    pub file: u64,
    /// Background windows' extras, by window name.
    extras: BTreeMap<String, Extras>,
    /// The window the file's first OS window shows.
    root: String,
    /// Window activated by the user this frame (brought to the front after).
    activate: Option<String>,
    /// Window to close after this frame.
    close: Option<String>,
    /// Front window of the last frame (its OS window gets the focus when
    /// a script or the Window menu changes it).
    last_front: String,
    /// OS windows that had the focus last frame.
    focused: BTreeMap<String, bool>,
    /// Size (width, height) of the first OS window's content last set.
    root_size: Option<(f64, f64)>,
    /// What a window draws around the layout (menu bar, toolbar, margins),
    /// as last measured.
    pub chrome: Option<egui::Vec2>,
    /// Embedded windows: the geometry last applied, by window name.
    placed: BTreeMap<String, Placed>,
    /// Adjust Window asked by a script for an embedded window.
    pub adjust: Option<(String, script::Adjust)>,
    /// Arrange All Windows: where embedded windows go, by window name.
    arranged: BTreeMap<String, egui::Rect>,
    /// Scroll Window steps not yet done, by window name, in order.
    pub scroll: Vec<(String, u16)>,
    /// APP-13 §2.1 Window › Hide Window: the windows hidden, by
    /// [`script::Window::id`]. They stay open, are not drawn, and are
    /// listed under Show Window.
    pub hidden: std::collections::BTreeSet<u32>,
}

/// An embedded window's geometry (top, left, width, height) as last
/// applied, and its rectangle before Maximize.
struct Placed {
    geo: Option<[f64; 4]>,
    restore: Option<egui::Rect>,
}

impl State {
    /// Whether the OS window of window `name` just got the focus.
    fn gained(&mut self, name: &str, now: bool) -> bool {
        let was = self.focused.insert(name.to_string(), now).unwrap_or(false);
        now && !was
    }

    pub fn new() -> State {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        State {
            file: NEXT.fetch_add(1, Ordering::Relaxed),
            ..Default::default()
        }
    }
}

/// One entry of the Window menu: file, window name, OS window.
#[derive(Clone)]
struct Listed {
    file: u64,
    name: String,
    viewport: egui::ViewportId,
}

/// Where a window's body keeps its scroll offset, height and content
/// height of the last frame (Scroll Window).
pub(crate) fn body_scroll_id(file: u64, name: &str) -> egui::Id {
    egui::Id::NULL.with(("bc_body_scroll", file, name))
}

fn listed_id(next: bool) -> egui::Id {
    egui::Id::NULL.with(("bc_windows", next))
}

/// Starts a frame of the whole app: the windows listed during the last
/// frame become the Window menu's list.
pub fn begin_frame(ctx: &egui::Context) {
    ctx.data_mut(|d| {
        let next: Vec<Listed> = d.get_temp(listed_id(true)).unwrap_or_default();
        d.insert_temp(listed_id(false), next);
        d.insert_temp(listed_id(true), Vec::<Listed>::new());
    });
}

fn list_window(ctx: &egui::Context, l: Listed) {
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<Listed>>(listed_id(true))
            .push(l)
    });
}

impl App {
    /// The front window's name.
    pub fn front_name(&self) -> String {
        match (&self.doc, self.win.name.is_empty()) {
            (Some(d), true) => d.name.clone(),
            _ => self.win.name.clone(),
        }
    }

    /// The file's windows, front first, then the most recently active.
    pub fn window_names(&self) -> Vec<String> {
        let mut v = vec![self.front_name()];
        if let Some(e) = &self.engine {
            v.extend(e.windows.iter().rev().map(|w| w.name.clone()));
        }
        v
    }

    fn bg_index(&self, name: &str) -> Option<usize> {
        self.engine
            .as_ref()?
            .windows
            .iter()
            .rposition(|w| w.name == name)
    }

    /// Takes a window's state as scripts see it, back into the app fields.
    pub fn apply_window(&mut self, window: script::Window) {
        self.view = window.view;
        self.win = window.clone();
        if let Some(i) = self
            .doc
            .as_ref()
            .and_then(|d| d.layouts.iter().position(|l| l.id == window.layout))
        {
            self.layout = i;
        }
        self.mode = Some(match window.mode {
            script::Mode::Find => Mode::Find,
            script::Mode::Preview => Mode::Preview,
            script::Mode::Browse => Mode::Browse,
        });
        self.take_found(window);
    }

    /// Records `del` (sorted indexes) of table `t` are gone: the back
    /// windows' found sets and those the front one keeps follow.
    pub(crate) fn back_windows_forget(&mut self, t: u32, del: &[usize]) {
        if let (Some(e), Some(d)) = (self.engine.as_mut(), self.doc.as_ref()) {
            e.records_removed(&d.db, t, del);
            self.win.records_removed(&d.db, t, del);
        }
        for x in self.wins.extras.values_mut() {
            if let Some(f) = x.found.get_mut(&t) {
                let at = x.current.entry(t).or_default();
                script::renumber_set(f, at, &|r| script::after_removal(del, r));
            }
        }
    }

    /// [`Self::back_windows_forget`] when records of `t` moved.
    pub(crate) fn back_windows_moved(&mut self, t: u32, m: &script::Moved) {
        if let (Some(e), Some(d)) = (self.engine.as_mut(), self.doc.as_ref()) {
            e.records_moved(&d.db, t, m);
            self.win.records_moved(&d.db, t, m);
        }
        for x in self.wins.extras.values_mut() {
            if let Some(f) = x.found.get_mut(&t) {
                let sorted = x.sorted.get(&t) == Some(&true);
                m.found_set(f, x.current.entry(t).or_default(), sorted);
            }
        }
    }

    /// The front window's sorts stay with it when a script's New Window
    /// (a copy of it) takes its place.
    pub(crate) fn leave_sorts(&mut self) {
        let mut open = self.engine.iter().flat_map(|e| &e.windows);
        if !open.any(|w| w.id == self.win.id) {
            return;
        }
        let x = self.wins.extras.entry(self.front_name()).or_default();
        x.last_sort.clone_from(&self.last_sort);
        x.kept_sorts.clone_from(&self.kept_sorts);
    }

    fn swap_extras(&mut self, x: &mut Extras) {
        use std::mem::swap;
        swap(&mut self.found, &mut x.found);
        swap(&mut self.current, &mut x.current);
        swap(&mut self.sorted, &mut x.sorted);
        swap(&mut self.designer, &mut x.designer);
        swap(&mut self.request, &mut x.request);
        swap(&mut self.omit, &mut x.omit);
        swap(&mut self.requests, &mut x.requests);
        swap(&mut self.req, &mut x.req);
        swap(&mut self.req_was, &mut x.req_was);
        swap(&mut self.tabs, &mut x.tabs);
        swap(&mut self.page, &mut x.page);
        swap(&mut self.last_sort, &mut x.last_sort);
        swap(&mut self.kept_sorts, &mut x.kept_sorts);
    }

    /// Exchanges the front window with background window `i`. Twice with
    /// the same `i` gives the windows back as they were.
    fn swap_with(&mut self, i: usize) -> bool {
        let Some(front) = self.whole_window() else {
            return false;
        };
        let front_name = front.name.clone();
        let Some(bg) = self
            .engine
            .as_mut()
            .and_then(|e| e.windows.get_mut(i))
            .map(|w| std::mem::replace(w, front))
        else {
            return false;
        };
        let mut x = self.wins.extras.remove(&bg.name).unwrap_or_default();
        self.swap_extras(&mut x);
        self.wins.extras.insert(front_name, x);
        self.apply_window(bg);
        if self.designer.is_some() {
            self.mode = Some(Mode::Layout);
        }
        true
    }

    /// Brings window `name` to the front (Window menu, a click in it).
    pub fn select_window(&mut self, name: &str) {
        let Some(i) = self.bg_index(name) else { return };
        if self.mode() != Mode::Layout && !self.commit() {
            return;
        }
        if self.swap_with(i)
            && let Some(e) = self.engine.as_mut()
        {
            // The window left behind is now the most recently active.
            let w = e.windows.remove(i);
            e.windows.push(w);
            self.win.z = script::stack_stamp();
        }
    }

    /// Window › New Window: a copy of the front window (layout, found set,
    /// sort, mode) named "<file> - 2", as FileMaker's. APP-13 §2.1 (W02):
    /// from Layout mode too, the new window in Layout mode on the same
    /// layout; the window left behind keeps its own Layout mode.
    pub fn new_window(&mut self) {
        if self.engine.is_none() || self.is_hidden_front() {
            return;
        }
        if self.designer.is_none() {
            let step = fmp12::scripts::Step::new(fmp12::scripts::id::NEW_WINDOW);
            self.start_run(false, |e, h| e.start_step(h, &step));
            return;
        }
        // A script run leaves Layout mode, so the window is made here as
        // the New Window step makes it. ponytail: the new window's layout
        // is the one saved in the file, without the source window's
        // unsaved changes (🔸 in APP-13 §5); saving one window's layout
        // then the other's keeps the last.
        let (Some(front), Some(d)) = (self.whole_window(), self.doc.as_ref()) else {
            return;
        };
        let fresh = design::Designer::new(d, self.layout);
        let Some(e) = self.engine.as_mut() else {
            return;
        };
        let mut w = front.clone();
        w.id = 1 + e.windows.iter().map(|x| x.id).fold(w.id, u32::max);
        w.name = fmstore::runtime::windowsteps::new_window_name(&front.name, e.windows.len() + 1);
        w.field = None;
        w.object.clear();
        w.portal_row = 0;
        w.hidden = false;
        w.z = script::stack_stamp();
        w.style = 0;
        w.parent = Some(front.id);
        e.windows.push(front.clone());
        let mut x = Extras::default();
        self.swap_extras(&mut x);
        self.found.clone_from(&x.found);
        self.current.clone_from(&x.current);
        self.sorted.clone_from(&x.sorted);
        self.request.clone_from(&x.request);
        self.omit = x.omit;
        self.requests.clone_from(&x.requests);
        self.req = x.req;
        self.req_was.clone_from(&x.req_was);
        self.tabs.clone_from(&x.tabs);
        self.page = x.page;
        self.last_sort.clone_from(&x.last_sort);
        self.kept_sorts.clone_from(&x.kept_sorts);
        self.designer = Some(fresh);
        self.wins.extras.insert(front.name, x);
        // APP-13 v1.2 §2.5: it opens maximised, as the first window.
        self.wins.adjust = Some((w.name.clone(), script::Adjust::Maximize));
        self.win = w;
        self.mode = Some(Mode::Layout);
    }

    /// Whether window `name` was hidden with Window › Hide Window.
    pub fn is_hidden(&self, name: &str) -> bool {
        self.win_of(name)
            .is_some_and(|w| self.wins.hidden.contains(&w.id))
    }

    /// Whether the front window (the one whose menus are drawn) is hidden.
    pub fn is_hidden_front(&self) -> bool {
        self.wins.hidden.contains(&self.win.id)
    }

    /// The file's hidden windows, as Window › Show Window lists them.
    pub fn hidden_windows(&self) -> Vec<String> {
        self.window_names()
            .into_iter()
            .filter(|n| self.is_hidden(n))
            .collect()
    }

    /// APP-13 §2.1 Window › Hide Window: the front window stays open but
    /// is no longer drawn (`Get ( WindowVisible )` 0); the most recent
    /// visible window comes to the front. With no other visible window
    /// the application window stays, empty, with the hidden window's
    /// menus (W05).
    pub fn hide_window(&mut self) {
        if self.doc.is_none() || self.is_hidden_front() {
            return;
        }
        self.wins.hidden.insert(self.win.id);
        self.win.hidden = true;
        let next = self.engine.as_ref().and_then(|e| {
            e.windows
                .iter()
                .rev()
                .find(|w| !self.wins.hidden.contains(&w.id))
                .map(|w| w.name.clone())
        });
        if let Some(n) = next {
            self.select_window(&n);
        }
    }

    /// Window › Show Window › entry: hidden window `name` drawn again, at
    /// the front, its mode and layout unchanged (W04).
    pub fn show_window(&mut self, name: &str) {
        let Some(id) = self.win_of(name).map(|w| w.id) else {
            return;
        };
        self.wins.hidden.remove(&id);
        if name == self.front_name() {
            self.win.hidden = false;
            return;
        }
        if let Some(i) = self.bg_index(name)
            && let Some(e) = self.engine.as_mut()
        {
            e.windows[i].hidden = false;
        }
        self.select_window(name);
    }

    /// File › Close (Ctrl+W): closes the front window; the file's last
    /// window closes the file.
    pub fn close_window(&mut self) {
        let front = self.front_name();
        self.close_named(&front);
    }

    fn close_named(&mut self, name: &str) {
        if self.designer.is_some() && name == self.front_name() {
            self.leave_layout(design::Then::Exit);
            return;
        }
        if !self.window_close(name) {
            return;
        }
        if name != self.front_name() {
            if let Some(i) = self.bg_index(name)
                && let Some(e) = self.engine.as_mut()
            {
                e.windows.remove(i);
                self.wins.extras.remove(name);
            }
            return;
        }
        if !self.commit() {
            return;
        }
        let next = self.engine.as_mut().and_then(|e| e.windows.pop());
        match next {
            Some(w) => {
                let mut x = self.wins.extras.remove(&w.name).unwrap_or_default();
                self.swap_extras(&mut x);
                self.apply_window(w);
                if self.designer.is_some() {
                    self.mode = Some(Mode::Layout);
                }
            }
            None => self.close_file(),
        }
    }

    /// Closes the file. Its changes are written first (FileMaker saves as
    /// it goes); a file that cannot be written asks before dropping them
    /// ([`App::close_question`]).
    pub fn close_file(&mut self) {
        let foreign = |a: &App| a.doc.as_ref().is_some_and(|d| d.db.foreign_pending());
        if foreign(self) && !self.commit() {
            return;
        }
        // Unsaved scripts: the workspace's question first.
        if self.workspace.dirty {
            self.workspace.open = true;
            self.workspace.ask_close = true;
            return;
        }
        self.flush();
        if self.dirty && self.doc.is_some() && !self.hosted() {
            self.ask_close = true;
            return;
        }
        self.close_now();
    }

    /// Closes the file as it is. The next open file, if any, takes its place.
    pub fn close_now(&mut self) {
        let mut others = std::mem::take(&mut self.others);
        let incoming = self.incoming.clone();
        *self = if others.is_empty() {
            App::default()
        } else {
            others.remove(0)
        };
        self.incoming = incoming;
        self.others.append(&mut others);
    }

    /// Draws every window of the file: the one the first OS window shows
    /// in `ui`, the others in their own OS windows.
    pub fn windows_frame(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let names = self.window_names();
        let front = names[0].clone();
        if !names.contains(&self.wins.root) {
            self.wins.root = front.clone();
        }
        let embedded = ctx.embed_viewports();
        let root = self.wins.root.clone();
        let root_vp = ctx.viewport_id();
        // The window a script or the menu just brought forward gets the focus.
        if front != self.wins.last_front {
            if !self.wins.last_front.is_empty() {
                let vp = self.viewport_of(&front, root_vp);
                ctx.send_viewport_cmd_to(vp, egui::ViewportCommand::Focus);
            }
            self.wins.last_front = front.clone();
        }
        // Hidden windows: closed ones are forgotten; a hidden one is not
        // listed, and the first OS window shows it as the empty
        // application window.
        let ids: Vec<u32> = names
            .iter()
            .filter_map(|n| self.win_of(n))
            .map(|w| w.id)
            .collect();
        self.wins.hidden.retain(|id| ids.contains(id));
        if !self.is_hidden(&root) {
            list_window(
                &ctx,
                Listed {
                    file: self.wins.file,
                    name: root.clone(),
                    viewport: root_vp,
                },
            );
        }
        let focused = ui.input(|i| i.viewport().focused == Some(true));
        let focused = self.wins.gained(&root, focused);
        let blocked = self.modal_child(&root).is_some();
        if self.doc.is_some() && !blocked && (focused || embedded && pressed_on_background(&ctx)) {
            self.wins.activate = Some(root.clone());
        }
        let keys = !embedded || root == front;
        self.draw_window(ui, &root, keys);
        // Adjust Window, Move/Resize Window: the first OS window follows its
        // window's size once a script changes it.
        if let Some(size) = self.content_of(&root) {
            let first = self.wins.root_size.is_none();
            let default = script::Window::default();
            let changed = self.wins.root_size.replace(size) != Some(size);
            // In the browser the page stays as it is.
            if !embedded && changed && (!first || size != (default.width, default.height)) {
                let inner = self.inner_size(size);
                ctx.send_viewport_cmd_to(root_vp, egui::ViewportCommand::InnerSize(inner));
            }
        }
        if root_vp == egui::ViewportId::ROOT || !embedded {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.title_of(&root)));
        }
        let shown: Vec<String> = names
            .iter()
            .filter(|n| **n != root && !self.is_hidden(n))
            .cloned()
            .collect();
        for name in &shown {
            let vp = self.viewport_of(name, root_vp);
            list_window(
                &ctx,
                Listed {
                    file: self.wins.file,
                    name: name.clone(),
                    viewport: vp,
                },
            );
            let size = self
                .content_of(name)
                .map_or(egui::vec2(1000.0, 760.0), |s| self.inner_size(s));
            let style = self.win_of(name).map_or(0, |w| w.style);
            let mut b = styled(
                egui::ViewportBuilder::default()
                    .with_title(self.title_of(name))
                    .with_inner_size(size)
                    .with_app_id("basecraft"),
                style,
            );
            // SCR-16 v1.2 §2.4: a Card is centred on its parent's content
            // area, no larger than it.
            let card_in = self.card_parent(&ctx, name, root_vp, embedded);
            // APP-13 v1.2 §2.5: a new OS window asked maximised.
            if !embedded
                && self
                    .wins
                    .adjust
                    .take_if(|(n, a)| n == name && matches!(a, script::Adjust::Maximize))
                    .is_some()
            {
                b = b.with_maximized(true);
            }
            if !embedded && let Some(pr) = card_in {
                let size = size.min(pr.size());
                b = b
                    .with_inner_size(size)
                    .with_position(pr.center() - size / 2.0);
            }
            if embedded && let Some(r) = self.place(&ctx, name, vp, card_in) {
                // An egui::Window takes its size only at creation: held at
                // the new size for this frame, resizable by hand after.
                b = b
                    .with_min_inner_size(r.size())
                    .with_max_inner_size(r.size());
            }
            let blocked = self.modal_child(name).is_some();
            let keys = !embedded || *name == front;
            ctx.show_viewport_immediate(vp, b, |ui, _| {
                let (close, focused) = ui.input(|i| {
                    (
                        i.viewport().close_requested(),
                        i.viewport().focused == Some(true),
                    )
                });
                if close && !blocked {
                    self.wins.close = Some(name.clone());
                }
                let focused = self.wins.gained(name, focused);
                let pressed =
                    embedded && ui.ui_contains_pointer() && ui.input(|i| i.pointer.any_pressed());
                if (focused || pressed) && !blocked {
                    self.wins.activate = Some(name.clone());
                }
                self.draw_window(ui, name, keys);
            });
        }
        if self
            .wins
            .adjust
            .as_ref()
            .is_some_and(|(n, _)| *n == root || !names.contains(n))
        {
            self.wins.adjust = None;
        }
        self.wins.placed.retain(|n, _| names.contains(n));
        if let Some(n) = self.wins.close.take() {
            self.close_named(&n);
        }
        if let Some(n) = self.wins.activate.take() {
            if n != self.front_name() {
                self.select_window(&n);
                // The user chose it: no focus command back to it.
                self.wins.last_front = self.front_name();
            } else {
                // SCH-05 v1.4: in front of every file's windows.
                self.win.z = script::stack_stamp();
            }
        }
    }

    /// A window's state as scripts see it.
    fn win_of(&self, name: &str) -> Option<&script::Window> {
        if name == self.front_name() {
            Some(&self.win)
        } else {
            self.engine.as_ref()?.windows.get(self.bg_index(name)?)
        }
    }

    /// Content size (width, height) a window's script state asks for.
    fn content_of(&self, name: &str) -> Option<(f64, f64)> {
        let w = self.win_of(name)?;
        (w.width > 0.0 && w.height > 0.0).then_some((w.width, w.height))
    }

    /// Embedded window `name` (the `egui::Window` of viewport `vp`): moved
    /// and resized when its script geometry changed or Adjust Window asked
    /// for it since the last frame. Gives the rectangle it now takes.
    fn place(
        &mut self,
        ctx: &egui::Context,
        name: &str,
        vp: egui::ViewportId,
        card_in: Option<egui::Rect>,
    ) -> Option<egui::Rect> {
        // The id egui::Window::from_viewport gives the window's area.
        let id = egui::Id::unique(vp);
        let geo = self
            .win_of(name)
            .map(|w| [w.top, w.left, w.width, w.height]);
        let page = ctx.content_rect();
        let asked = geo.map(|[t, l, w, h]| {
            let at = page.min + egui::vec2(l as f32, t as f32);
            egui::Rect::from_min_size(at, self.inner_size((w, h)))
        });
        // A new window: egui places it, at the size it asks for.
        let p = self.wins.placed.entry(name.to_string()).or_insert(Placed {
            geo: geo.map(|[_, _, w, h]| [0.0, 0.0, w, h]),
            restore: None,
        });
        let mut state = egui::AreaState::load(ctx, id)?;
        let mut to = None;
        match self.wins.adjust.take_if(|(n, _)| n == name).map(|a| a.1) {
            Some(script::Adjust::Maximize) => {
                p.restore.get_or_insert(state.rect());
                to = Some(page);
            }
            Some(script::Adjust::Restore) => to = p.restore.take(),
            Some(script::Adjust::ResizeToFit) => {
                p.restore = None;
                p.geo = None;
            }
            _ => {}
        }
        if let Some(r) = self.wins.arranged.remove(name) {
            p.restore = None;
            to = Some(r);
        }
        if to.is_none() && p.geo != geo {
            p.geo = geo;
            to = asked;
        }
        // A Card: centred on its parent, every frame (it has no title bar
        // to be moved by).
        if let Some(pr) = card_in {
            let size = asked
                .map_or(state.rect().size(), |a| a.size())
                .min(pr.size());
            let r = egui::Rect::from_center_size(pr.center(), size);
            to = (state.rect() != r).then_some(r);
        }
        let to = to?;
        // The new size too, or the old one pushes it back inside the page.
        state.size = Some(to.size());
        state.set_left_top_pos(to.min);
        let layer = egui::LayerId::new(egui::Order::Middle, id);
        ctx.memory_mut(|m| m.areas_mut().set_state(layer, state));
        Some(to)
    }

    /// The OS window size showing `content`: the content plus the chrome.
    fn inner_size(&self, (w, h): (f64, f64)) -> egui::Vec2 {
        // Before any measure: the menu bar and the panel margins.
        let chrome = self.wins.chrome.unwrap_or(egui::vec2(16.0, 41.0));
        egui::vec2(w as f32, h as f32) + chrome
    }

    /// The window shown in OS window `vp`, the file's first OS window
    /// being `root` (when windows are embedded in it, the front window).
    pub fn window_at(
        &self,
        vp: egui::ViewportId,
        root: egui::ViewportId,
        embedded: bool,
    ) -> Option<String> {
        if vp == root {
            let w = if embedded {
                self.front_name()
            } else {
                self.wins.root.clone()
            };
            return Some(w).filter(|w| !w.is_empty());
        }
        self.window_names()
            .into_iter()
            .find(|n| self.viewport_of(n, root) == vp)
    }

    fn viewport_of(&self, name: &str, root: egui::ViewportId) -> egui::ViewportId {
        if name == self.wins.root {
            root
        } else {
            egui::ViewportId::from_hash_of(("bc_window", self.wins.file, name))
        }
    }

    fn title_of(&mut self, name: &str) -> String {
        if name == self.front_name() {
            return self.window_title();
        }
        match self.bg_index(name) {
            Some(i) => {
                self.swap_with(i);
                let t = self.window_title();
                self.swap_with(i);
                t
            }
            None => name.to_string(),
        }
    }

    /// Draws window `name`, swapping it to the front for the time of its frame.
    /// Widget ids are scoped by window name: the same field shown in two
    /// windows is two widgets, and keeps its focus when its window comes
    /// to the front.
    fn draw_window(&mut self, ui: &mut egui::Ui, name: &str, keys: bool) {
        // SCR-16 v1.2 §2.4: a Dialog or Card keeps its parent disabled; a
        // Card with « Estomper la fenêtre parente » dims its content area.
        let child = self.modal_child(name).map(|w| w.style);
        if child.is_some() {
            // ponytail: egui greys a disabled window; FileMaker's parent
            // keeps its look (only the Card's dim layer shows).
            ui.disable();
        }
        let keys = keys && child.is_none();
        self.draw_window_inner(ui, name, keys);
        if let Some(v) = child {
            use fmstore::windows::{STYLE_CARD, bits, style_of};
            if style_of(v) == STYLE_CARD && v & bits::DIM != 0 {
                let embedded_window = ui.ctx().embed_viewports() && name != self.wins.root;
                let area = if embedded_window {
                    ui.min_rect()
                } else {
                    ui.ctx().content_rect()
                };
                ui.ctx()
                    .layer_painter(ui.layer_id())
                    .rect_filled(area, 0.0, DIM);
            }
        }
    }

    fn draw_window_inner(&mut self, ui: &mut egui::Ui, name: &str, keys: bool) {
        if name == self.front_name() {
            ui.push_id(("bc_window", name), |ui| {
                self.window_ui(ui, keys);
                self.context_menu(ui.ctx());
            });
            return;
        }
        let Some(i) = self.bg_index(name) else { return };
        if self.swap_with(i) {
            ui.push_id(("bc_window", name), |ui| {
                self.window_ui(ui, keys);
                self.context_menu(ui.ctx());
            });
            self.swap_with(i);
        }
    }

    /// SCR-16 v1.2 §2.4: the Dialog or Card window opened from window
    /// `name`, which keeps it disabled while open.
    pub(crate) fn modal_child(&self, name: &str) -> Option<&script::Window> {
        let id = self.win_of(name)?.id;
        let back = self.engine.iter().flat_map(|e| e.windows.iter());
        std::iter::once(&self.win)
            .chain(back)
            .find(|w| w.modal() && w.parent == Some(id))
    }

    /// The content area (in its OS window's or the page's coordinates)
    /// of the window Card `name` was opened from; `None` for another
    /// style.
    fn card_parent(
        &self,
        ctx: &egui::Context,
        name: &str,
        root: egui::ViewportId,
        embedded: bool,
    ) -> Option<egui::Rect> {
        let w = self.win_of(name)?;
        if w.style() != fmstore::windows::STYLE_CARD {
            return None;
        }
        let parent = self
            .window_names()
            .into_iter()
            .find(|n| self.win_of(n).map(|x| Some(x.id)) == Some(w.parent))?;
        let vp = self.viewport_of(&parent, root);
        if !embedded {
            return ctx.input(|i| i.raw.viewports.get(&vp).and_then(|v| v.inner_rect));
        }
        if parent == self.wins.root {
            return Some(ctx.content_rect());
        }
        egui::AreaState::load(ctx, egui::Id::unique(vp)).map(|s| s.rect())
    }

    /// The other open files, each in its own OS window.
    pub fn others_frame(&mut self, ctx: &egui::Context) {
        for a in &mut self.others {
            let vp = egui::ViewportId::from_hash_of(("bc_file", a.wins.file));
            let b = egui::ViewportBuilder::default()
                .with_title(a.window_title())
                .with_inner_size([1000.0, 760.0])
                .with_app_id("basecraft");
            ctx.show_viewport_immediate(vp, b, |ui, _| {
                if ui.input(|i| i.viewport().close_requested()) {
                    a.close_all();
                }
                a.file_frame(ui);
            });
        }
        // Files closed in their window, and their own other files.
        let mut more = Vec::new();
        self.others.retain_mut(|a| {
            more.append(&mut a.others);
            a.busy()
        });
        self.others.append(&mut more);
    }

    /// "Save changes?" for [`App::close_file`]: Save (the first Save's
    /// file dialog for a new file), Don't Save, Cancel. After an answer the
    /// app goes on closing if it was quitting ([`App::quit`]).
    pub fn close_question(&mut self, ctx: &egui::Context) {
        if !self.ask_close {
            return;
        }
        let name = self.doc.as_ref().map_or(String::new(), |d| d.name.clone());
        let mut answer = None;
        egui::Modal::new(egui::Id::NULL.with(("bc_close_ask", self.wins.file))).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(crate::i18n::close_file_question(&name));
            ui.horizontal(|ui| {
                if ui.button(crate::tr("Save")).clicked() {
                    answer = Some(true);
                }
                if ui.button(crate::tr("Don't Save")).clicked() {
                    answer = Some(false);
                }
                if ui.button(crate::tr("Cancel")).clicked() {
                    self.ask_close = false;
                    self.quit_after = false;
                }
            });
        });
        let Some(save) = answer else { return };
        self.ask_close = false;
        if save {
            self.save(ctx);
            if self.dirty {
                // The file dialog was cancelled or the write failed.
                self.quit_after = false;
                return;
            }
        }
        let quit = self.quit_after;
        self.close_now();
        if quit {
            ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Close);
        }
    }

    /// The app is closing (Ctrl+Q, the main window's close box): every open
    /// file commits its record and writes its changes. True when nothing
    /// is left to ask. Else the questions show (a modified layout, a
    /// record with automatic saving off, a file that cannot be written);
    /// after the last [`App::close_question`] answer the app closes.
    pub fn quit(&mut self) -> bool {
        let mut ok = self.quit_file();
        for a in &mut self.others {
            ok = a.quit_file() && ok;
        }
        ok
    }

    fn quit_file(&mut self) -> bool {
        if self.doc.is_none() {
            return true;
        }
        if self.designer.as_ref().is_some_and(|ds| ds.changed()) {
            self.leave_layout(design::Then::Exit);
            return false;
        }
        if self.workspace.dirty {
            self.workspace.open = true;
            self.workspace.ask_close = true;
            return false;
        }
        if !self.commit() {
            return false;
        }
        self.flush();
        if self.dirty && !self.hosted() {
            self.ask_close = true;
            self.quit_after = true;
            return false;
        }
        true
    }

    /// Closes all the windows of the file.
    fn close_all(&mut self) {
        if let Some(e) = self.engine.as_mut() {
            e.windows.clear();
        }
        if self.commit() {
            self.close_file();
        }
    }

    /// The Window menu's list of open windows, front first: label and
    /// whether it is the front window of this file.
    pub fn window_entries(&self, ctx: &egui::Context) -> Vec<(String, bool)> {
        let front = self.front_name();
        self.sorted_windows(ctx)
            .iter()
            .enumerate()
            .map(|(k, l)| {
                let me = l.file == self.wins.file;
                (format!("{} {}", k + 1, l.name), me && l.name == front)
            })
            .collect()
    }

    /// The listed windows, the front one first (as FileMaker lists them).
    fn sorted_windows(&self, ctx: &egui::Context) -> Vec<Listed> {
        let front = self.front_name();
        let mut list: Vec<Listed> = ctx.data(|d| d.get_temp(listed_id(false)).unwrap_or_default());
        list.sort_by_key(|l| !(l.file == self.wins.file && l.name == front));
        list
    }

    /// Window › entry `k` of [`Self::window_entries`]: brings it forward.
    pub fn pick_window(&mut self, ctx: &egui::Context, k: usize) {
        let Some(l) = self.sorted_windows(ctx).get(k).cloned() else {
            return;
        };
        if l.file == self.wins.file {
            self.select_window(&l.name);
        } else {
            ctx.send_viewport_cmd_to(l.viewport, egui::ViewportCommand::Focus);
        }
    }

    /// Window › Tile Horizontally, Tile Vertically, Cascade, and Arrange
    /// All Windows (SCR-16 v1.3 §2.5, `fmstore::scripts::ARRANGE_*`): the
    /// app's windows, the front one taken as the newest.
    // ponytail: the work area is the monitor (egui gives no taskbar), and
    // the windows are taken front first, other files' in the menu's order;
    // embedded, only this file's windows drawn in the page. Bring All to
    // Front does nothing (🔸).
    pub fn arrange_windows(&mut self, ctx: &egui::Context, how: u16) {
        use fmstore::runtime::windowsteps::arrange;
        let rect = |o: egui::Pos2, [x, y, w, h]: [f64; 4]| {
            egui::Rect::from_min_size(
                o + egui::vec2(x as f32, y as f32),
                egui::vec2(w as f32, h as f32),
            )
        };
        if ctx.embed_viewports() {
            let page = ctx.content_rect();
            let root = self.wins.root.clone();
            let names: Vec<String> = self
                .window_names()
                .into_iter()
                .filter(|n| *n != root)
                .collect();
            let work = [page.width() as f64, page.height() as f64];
            for (n, a) in names.iter().zip(arrange(how, names.len(), work)) {
                self.wins.arranged.insert(n.clone(), rect(page.min, a));
            }
            return;
        }
        let list = self.sorted_windows(ctx);
        let screen = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(egui::vec2(1600.0, 900.0));
        let work = [screen.x as f64, screen.y as f64];
        for (l, a) in list.iter().zip(arrange(how, list.len(), work)) {
            let r = rect(egui::Pos2::ZERO, a);
            // The arranged size is the whole window's: less its frame.
            let frame = ctx.input(|i| {
                let v = i.raw.viewports.get(&l.viewport)?;
                Some(v.outer_rect?.size() - v.inner_rect?.size())
            });
            let inner = r.size() - frame.unwrap_or_default();
            ctx.send_viewport_cmd_to(l.viewport, egui::ViewportCommand::OuterPosition(r.min));
            ctx.send_viewport_cmd_to(l.viewport, egui::ViewportCommand::InnerSize(inner));
        }
    }
}

/// Embedded windows: a press on the main window's own background (not on
/// a window, menu or pop-up over it).
fn pressed_on_background(ctx: &egui::Context) -> bool {
    ctx.input(|i| i.pointer.any_pressed().then(|| i.pointer.interact_pos()))
        .flatten()
        .and_then(|p| ctx.layer_id_at(p))
        .is_some_and(|l| l.order == egui::Order::Background)
}

/// The translucent layer over a Card's parent.
const DIM: egui::Color32 = egui::Color32::from_black_alpha(96);

/// SCR-16 v1.2 §2.4: OS window `b` as style value `v` asks (0: a window
/// no New Window opened, left as it is). The close, minimize, maximize
/// boxes and the frame follow their option bits; a Floating window is
/// always on top; a Card has no title bar or frame.
pub(crate) fn styled(b: egui::ViewportBuilder, v: u32) -> egui::ViewportBuilder {
    use fmstore::windows::{STYLE_CARD, STYLE_FLOATING, bits, style_of};
    if v == 0 {
        return b;
    }
    let b = b
        .with_close_button(v & bits::CLOSE != 0)
        .with_minimize_button(v & bits::MINIMIZE != 0)
        .with_maximize_button(v & bits::MAXIMIZE != 0)
        .with_resizable(v & bits::RESIZE != 0);
    match style_of(v) {
        // ponytail: on top of every application's windows, not only
        // BaseCraft's: winit has no level for that.
        STYLE_FLOATING => b.with_window_level(egui::WindowLevel::AlwaysOnTop),
        // ponytail: winit gives no owner window, so a Card does not move
        // with its parent (it is placed on it each frame instead) and is
        // kept off the taskbar.
        STYLE_CARD => b.with_decorations(false).with_taskbar(false),
        _ => b,
    }
}
