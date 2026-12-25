//! The Launch Center (« Centre de lancement »): shown while no file is
//! open, and from File › Launch Center. Favorites, Recent files, and
//! Create (a blank file, a file converted from CSV, tab-separated text or
//! Excel, or one of BaseCraft's own starter templates, ADD-03; FileMaker's
//! templates are not reproduced).

use eframe::egui::{
    self, Align2, Color32, FontId, Pos2, Rect, Sense, Shape, Stroke, StrokeKind, pos2, vec2,
};
use engine::Database;
use engine::export::Format;

use crate::{App, i18n, prefs, wpf};

/// Create › Blank's description (two paragraphs).
const BLANK_ABOUT: &str = "A blank app with one table, default fields and a layout.\n\n\
                           You can build on a blank file with more tables.";

pub fn t(key: &'static str) -> &'static str {
    if !i18n::french() {
        return key;
    }
    match key {
        "Launch Center" => "Centre de lancement",
        "Favorites" => "Favoris",
        "Recent" => "Récent",
        "Create" => "Créer",
        "Name" => "Nom",
        "Location" => "Emplacement",
        "Add App" => "Ajouter l'app",
        "Remove from Favorites" => "Supprimer des favoris",
        "Blank" => "Vide",
        "Convert" => "Convertir",
        "Untitled" => "Sans titre",
        "Save As" => "Enregistrer sous",
        BLANK_ABOUT => {
            "App vide contenant une table, des rubriques par défaut et un modèle.\n\n\
             Vous pouvez développer un fichier vide à l'aide de Tables supplémentaires."
        }
        "File" => "Fichier",
        "Edit" => "Edition",
        "Tools" => "Outils",
        "Window" => "Fenêtre",
        "Help" => "Aide",
        "Open…" => "Ouvrir…",
        "Close" => "Fermer",
        "Preferences…" => "Préférences…",
        "Starter" => "Démarrage",
        "Creates an app from a CSV, tab-separated or Excel file: one field per column, one record per row." => {
            "Crée une app à partir d'un fichier CSV, texte tabulé ou Excel : une rubrique par colonne, un enregistrement par ligne."
        }
        _ => key,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    Favorites,
    Recent,
    Create,
}

#[derive(Default)]
pub struct State {
    /// `None`: Recent when there are recent files, else Create.
    pub tab: Option<Tab>,
    /// Selected row of Recent.
    pub selected: Option<usize>,
    /// Create › Convert is selected (else Blank).
    pub convert: bool,
    /// Create › one of [`TEMPLATES`] is selected.
    pub template: Option<usize>,
    /// File › Launch Center while a file is open (a window of its own).
    pub open: bool,
}

enum Act {
    Open(String),
    AddFavorite,
    RemoveFavorite(usize),
    Create,
}

const SIDE_W: f32 = 95.0;
const TAB_H: f32 = 85.0;
const ROW_H: f32 = 51.0;
const RIGHT_W: f32 = 325.0;
const SIDE_BG: Color32 = Color32::from_rgb(0xE6, 0xE6, 0xE6);
const SIDE_SEL: Color32 = Color32::from_rgb(0xD2, 0xD2, 0xD2);
const LINE: Color32 = Color32::from_rgb(204, 204, 204);
const INK: Color32 = Color32::from_rgb(20, 20, 20);
const ICON: Color32 = Color32::from_rgb(80, 80, 80);
const LINK: Color32 = Color32::from_rgb(26, 58, 160);
const ACCENT: Color32 = Color32::from_rgb(0, 120, 212);

/// File types Create › Convert (and dropping or opening them) turns into a
/// new file.
pub fn convertible(name: &str) -> bool {
    matches!(
        Format::from_name(name),
        Some(Format::Csv | Format::Tab | Format::Merge | Format::Xlsx)
    )
}

/// `raw` as a table or field name can hold it: trimmed, its first `max`
/// characters (UTF-16 units, as the name rules count).
pub(crate) fn fit_name(raw: &str, max: usize) -> String {
    let mut n = 0;
    let fits = |c: &char| {
        n += c.len_utf16();
        n <= max
    };
    raw.trim().chars().take_while(fits).collect()
}

/// Field names for `n` source columns: `header`'s, an overlong one cut at
/// 100 characters; an empty or repeated one becomes f1, f2… by its place.
pub(crate) fn column_names(header: &[String], n: usize) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for i in 0..n {
        let name = std::iter::once(fit_name(header.get(i).map_or("", |s| s), 100))
            .chain(std::iter::once(format!("f{}", i + 1)))
            .chain((2..).map(|k| format!("f{} {k}", i + 1)))
            .find_map(|c| {
                let taken = out.iter().map(String::as_str);
                fmstore::tables::check_name(&c, taken).ok()
            })
            .map_or(String::new(), |c| c.name);
        out.push(name);
    }
    out
}

/// A new file from a table of rows: a text field per column, named from
/// the first row, and a record per other row. Returns the file's name, its
/// database and file, and the new fields.
fn converted(
    name: &str,
    bytes: &[u8],
) -> Result<(String, Database, fmp12::File, Vec<u32>), String> {
    let format = Format::from_name(name)
        .filter(|_| convertible(name))
        .ok_or_else(|| format!("{name}: not a CSV, tab-separated or Excel file"))?;
    let rows = engine::import::read_rows(format, bytes)?;
    let stem = name.rsplit_once('.').map_or(name, |s| s.0).to_string();
    let bytes = fmp12::schema_edit::new_file(&stem)
        .or_else(|_| fmp12::schema_edit::new_file("Table 1"))
        .map_err(|e| e.to_string())?;
    let mut file = fmp12::File::from_bytes(bytes).map_err(|e| e.to_string())?;
    let mut db = Database::load(&file).map_err(|e| e.to_string())?;
    let table = db.tables.first().map(|x| x.id).ok_or("no table")?;
    let header = rows.first().map_or(&[][..], |r| r);
    let names = column_names(header, header.len());
    let mut ids = Vec::new();
    for n in &names {
        let spec = fmp12::schema_edit::FieldSpec::new(n, fmp12::schema::DataType::Text);
        let id = db.add_field(&mut file, table, &spec);
        ids.push(id.map_err(|e| e.to_string())?);
    }
    let opts = engine::import::Options {
        format,
        first_row_names: true,
        mapping: engine::import::Mapping::ByOrder(names),
        mode: engine::import::Mode::Add,
        auto_enter: true,
        ..Default::default()
    };
    engine::import::import(&mut db, table, &[], rows, &opts)?;
    Ok((stem, db, file, ids))
}

/// A starter template of BaseCraft's own (ADD-03), built by code from the
/// blank file: one table and its layout named after the template, the
/// fields with their labels, no records.
pub struct Template {
    /// French and English names (of the table and layout too).
    names: (&'static str, &'static str),
    about: (&'static str, &'static str),
    /// (French, English, type).
    fields: &'static [(&'static str, &'static str, DataType)],
}

use fmp12::schema::DataType;

impl Template {
    pub fn name(&self) -> &'static str {
        if i18n::french() {
            self.names.0
        } else {
            self.names.1
        }
    }

    fn about(&self) -> &'static str {
        if i18n::french() {
            self.about.0
        } else {
            self.about.1
        }
    }
}

pub const TEMPLATES: [Template; 4] = [
    Template {
        names: ("Actifs", "Assets"),
        about: (
            "Des biens avec leur catégorie, leur numéro de série, leur achat et leur emplacement.",
            "Assets with their category, serial number, purchase and location.",
        ),
        fields: &[
            ("Nom", "Name", DataType::Text),
            ("Catégorie", "Category", DataType::Text),
            ("Numéro de série", "Serial Number", DataType::Text),
            ("Date d'achat", "Purchase Date", DataType::Date),
            ("Prix", "Price", DataType::Number),
            ("Emplacement", "Location", DataType::Text),
            ("Notes", "Notes", DataType::Text),
        ],
    },
    Template {
        names: ("Contacts", "Contacts"),
        about: (
            "Des personnes avec leur société, leur e-mail, leur téléphone et leur adresse.",
            "People with their company, e-mail, phone and address.",
        ),
        fields: &[
            ("Prénom", "First Name", DataType::Text),
            ("Nom", "Last Name", DataType::Text),
            ("Société", "Company", DataType::Text),
            ("E-mail", "Email", DataType::Text),
            ("Téléphone", "Phone", DataType::Text),
            ("Adresse", "Address", DataType::Text),
            ("Notes", "Notes", DataType::Text),
        ],
    },
    Template {
        names: ("Gestion de contenu", "Content Management"),
        about: (
            "Des contenus avec leur type, leur auteur, leur date de publication et leur état.",
            "Content with its type, author, publication date and status.",
        ),
        fields: &[
            ("Titre", "Title", DataType::Text),
            ("Type", "Type", DataType::Text),
            ("Auteur", "Author", DataType::Text),
            ("Date de publication", "Publication Date", DataType::Date),
            ("Etat", "Status", DataType::Text),
            ("Contenu", "Content", DataType::Text),
        ],
    },
    Template {
        names: ("Tâches", "Tasks"),
        about: (
            "Des tâches avec leur échéance, leur priorité et leur état.",
            "Tasks with their due date, priority and status.",
        ),
        fields: &[
            ("Tâche", "Task", DataType::Text),
            ("Echéance", "Due Date", DataType::Date),
            ("Priorité", "Priority", DataType::Number),
            ("Etat", "Status", DataType::Text),
            ("Notes", "Notes", DataType::Text),
        ],
    },
];

/// The file of template `k`: (its name, bytes). ADD-03 §2.3: the
/// blank file's `Admin` account with no password and its locale, no
/// records.
pub fn template_file(k: usize) -> Result<(String, Vec<u8>), String> {
    let tpl = TEMPLATES.get(k).ok_or("no template")?;
    let name = tpl.name();
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let bytes = fmp12::schema_edit::new_file(name).map_err(|x| e(&x))?;
    let mut file = fmp12::File::from_bytes(bytes).map_err(|x| e(&x))?;
    let mut db = Database::load(&file).map_err(|x| e(&x))?;
    let table = db.tables.first().map(|x| x.id).ok_or("no table")?;
    let mut ids = Vec::new();
    for (fr, en, ty) in tpl.fields {
        let n = if i18n::french() { fr } else { en };
        let spec = fmp12::schema_edit::FieldSpec::new(n, *ty);
        ids.push(db.add_field(&mut file, table, &spec).map_err(|x| e(&x))?);
    }
    let mut d = crate::Doc {
        name: name.into(),
        layouts: db.layouts.clone(),
        db,
        file,
        path: None,
        triggers: Default::default(),
        related_cache: Default::default(),
        page_setup: Default::default(),
    };
    let mut ds = crate::design::Designer::new(&d, 0);
    let to = (ds.layout.table_occurrence & 0xFFF) as u32;
    let body = fmp12::layouts::part::BODY;
    let mut top = ds
        .layout
        .parts
        .iter()
        .find(|p| p.kind == body)
        .map_or(0.0, |p| p.top)
        + 20.0;
    for f in ids {
        let b = fmp12::layouts::Bounds {
            top,
            left: 130.0,
            bottom: top + 24.0,
            right: 400.0,
        };
        ds.insert_field(&d, b, to, f, true);
        top += 34.0;
    }
    ds.apply(&mut d);
    let bytes = crate::saved_bytes(&d, None).map_err(|x| e(&x))?;
    Ok((name.to_string(), bytes))
}

/// « Enregistrer sous » for a new file named `name` (`FileMaker
/// (*.fmp12)`, APP-14 §2.1); `None` on Cancel. The tests answer with
/// [`SAVE_AS`] instead of the OS dialog.
#[cfg(not(target_arch = "wasm32"))]
fn save_as(name: &str) -> Option<std::path::PathBuf> {
    save_file(
        rfd::FileDialog::new()
            .set_title(t("Save As"))
            .add_filter("FileMaker", &["fmp12"])
            .set_file_name(name),
    )
}

/// The OS save dialog `d`; `None` on Cancel. The tests answer with
/// [`SAVE_AS`] instead.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn save_file(d: rfd::FileDialog) -> Option<std::path::PathBuf> {
    #[cfg(test)]
    {
        let _ = d;
        SAVE_AS.with(|p| p.borrow_mut().take())
    }
    #[cfg(not(test))]
    d.save_file()
}

/// The OS open dialog `d`; `None` on Cancel. The tests answer with
/// [`crate::value_lists_ui::OPEN_FILE`] instead.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn pick_file(d: rfd::FileDialog) -> Option<std::path::PathBuf> {
    #[cfg(test)]
    {
        let _ = d;
        crate::value_lists_ui::OPEN_FILE.with(|p| p.borrow_mut().take())
    }
    #[cfg(not(test))]
    d.pick_file()
}

#[cfg(test)]
thread_local! {
    /// The tests' answer to the next « Enregistrer sous » (`None`: Cancel).
    pub(crate) static SAVE_AS: std::cell::RefCell<Option<std::path::PathBuf>> =
        const { std::cell::RefCell::new(None) };
}

/// Create › Blank's file: one table named `table` (APP-14 §2.2: the
/// file's name) with FileMaker's default fields (primary key, creation and
/// modification stamps) and its layout.
pub(crate) fn blank_file(table: &str) -> Result<Vec<u8>, String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let bytes = prefs::new_file(table)?;
    let mut file = fmp12::File::from_bytes(bytes).map_err(|x| e(&x))?;
    let mut db = Database::load(&file).map_err(|x| e(&x))?;
    let table = db.tables.first().map(|x| x.id).ok_or("no table")?;
    // APP-03 §2.3: the default fields only when the preference is on.
    let defaults = prefs::get().flag("default_fields");
    for f in crate::manage_db::standard_fields()
        .into_iter()
        .filter(|_| defaults)
    {
        db.add_field(&mut file, table, &f).map_err(|x| e(&x))?;
    }
    Ok(file.bytes().to_vec())
}

/// APP-14 §2.3: the first table is named after the file, or « Table »
/// when the file name is not a good table name (`2024 Sales #1`).
#[cfg_attr(target_arch = "wasm32", allow(dead_code))]
pub(crate) fn blank_table_name(stem: &str) -> String {
    let n = stem.trim();
    if n.is_empty() || n.chars().count() > 100 || crate::manage_db::odd_name(n) {
        "Table".into()
    } else {
        n.into()
    }
}

impl App {
    /// Create › a template: asks where to save it (default name: the
    /// template's), writes it and opens it (ADD-03 §2.3). In the browser
    /// the file opens unsaved.
    pub fn create_from_template(&mut self, k: usize) {
        let (name, bytes) = match template_file(k) {
            Ok(x) => x,
            Err(e) => return self.error = Some(e),
        };
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("BaseCraft", &["fmp12"])
            .set_file_name(format!("{name}.fmp12"))
            .save_file()
        {
            match self.write_new(&p, &bytes) {
                Ok(()) => self.open_path(&p),
                Err(e) => self.error = Some(e),
            }
        }
        #[cfg(target_arch = "wasm32")]
        self.open_more(name, bytes);
    }

    /// Opens a CSV, tab-separated or Excel file as a new file, in Table view.
    pub fn convert(&mut self, name: String, bytes: Vec<u8>) {
        match converted(&name, &bytes) {
            Ok((stem, db, file, fields)) => {
                self.opened(stem, db, file);
                if let Some(l) = self.doc.as_ref().and_then(|d| d.layouts.first()) {
                    self.views.added.insert(l.id, fields);
                }
                self.view = script::View::Table;
                self.dirty = true;
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Create › Blank (APP-14 §2.1): « Enregistrer sous » first, with
    /// `Sans titre.fmp12`; the file is written at once, then opens with
    /// Manage Database on Fields (§2.2). Cancel writes nothing and leaves
    /// the Launch Center open. In the browser the file opens unsaved.
    pub fn new_blank(&mut self) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let Some(p) = save_as(&format!("{}.fmp12", t("Untitled"))) else {
                return;
            };
            self.launch.open = false;
            if let Err(e) = self.create_blank_at(&p) {
                self.error = Some(e);
            }
        }
        #[cfg(target_arch = "wasm32")]
        match blank_file(t("Untitled")) {
            Ok(b) => {
                self.launch.open = false;
                self.open_more(t("Untitled").into(), b);
            }
            Err(e) => self.error = Some(e),
        }
    }

    /// Writes a new database at `p`, over the file there (the save dialog
    /// asked) unless a window has it open.
    #[cfg(not(target_arch = "wasm32"))]
    fn write_new(&self, p: &std::path::Path, bytes: &[u8]) -> Result<(), String> {
        let own = self.doc.as_ref().and_then(|d| d.path.as_deref());
        if crate::windows::is_open(own, &self.others, p) {
            return Err(crate::windows::open_already(p));
        }
        fmstore::session::write_atomic(p, bytes).map_err(|e| e.to_string())
    }

    /// Writes a blank file at `p` (its table named after the file), opens
    /// it and its Manage Database dialog.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn create_blank_at(&mut self, p: &std::path::Path) -> Result<(), String> {
        let stem = p
            .file_stem()
            .map_or(String::new(), |s| s.to_string_lossy().into_owned());
        let bytes = blank_file(&blank_table_name(&stem))?;
        self.write_new(p, &bytes)?;
        self.open_path(p);
        if self.is_file(p) {
            self.open_manage_database();
        } else if let Some(a) = self.others.iter_mut().find(|a| a.is_file(p)) {
            a.open_manage_database();
        }
        Ok(())
    }

    /// File › Launch Center while a file is open.
    pub fn launch_window(&mut self, ctx: &egui::Context) {
        if !self.launch.open {
            return;
        }
        let mut open = true;
        let mut close = false;
        // VIS-39: a 1029 × 599 px client area, its own menu bar on top.
        wpf::tool_window(
            ctx,
            "launch_center",
            t("Launch Center"),
            [1029.0, 599.0],
            &mut open,
            |ui| {
                close = self.launch_menu(ui);
                let r = ui.max_rect().with_min_y(ui.max_rect().top() + 17.0);
                let mut body = ui.new_child(egui::UiBuilder::new().max_rect(r));
                self.launch_center(&mut body);
            },
        );
        self.launch.open &= open && !close;
    }

    /// The Launch Center, filling `ui`.
    pub fn launch_center(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_rect_before_wrap();
        ui.allocate_rect(full, Sense::hover());
        let p = prefs::get();
        let recent = prefs::recent();
        let tab = self.launch.tab.unwrap_or(if recent.is_empty() {
            Tab::Create
        } else {
            Tab::Recent
        });
        let painter = ui.painter_at(full);
        painter.rect_filled(full, 0.0, Color32::WHITE);
        // Phone mode: one column, the tabs in a row above the body.
        let phone = self.phone;
        let side = if phone {
            Rect::from_min_size(full.min, vec2(full.width(), TAB_H))
        } else {
            Rect::from_min_size(full.min, vec2(SIDE_W, full.height()))
        };
        painter.rect_filled(side, 0.0, SIDE_BG);
        if phone {
            painter.hline(side.x_range(), side.bottom(), Stroke::new(1.0, LINE));
        } else {
            painter.vline(side.right(), side.y_range(), Stroke::new(1.0, LINE));
        }
        let tabs = [
            (Tab::Favorites, "Favorites"),
            (Tab::Recent, "Recent"),
            (Tab::Create, "Create"),
        ];
        for (i, (tb, label)) in tabs.into_iter().enumerate() {
            let r = if phone {
                let w = side.width() / 3.0;
                Rect::from_min_size(side.min + vec2(i as f32 * w, 0.0), vec2(w, TAB_H))
            } else {
                Rect::from_min_size(side.min + vec2(0.0, i as f32 * TAB_H), vec2(SIDE_W, TAB_H))
            };
            let resp = ui.interact(r, egui::Id::NULL.with(("launch_tab", i)), Sense::click());
            let sel = tab == tb;
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, sel, t(label)));
            if resp.clicked() {
                self.launch.tab = Some(tb);
            }
            let fill = if sel {
                SIDE_SEL
            } else if resp.hovered() {
                Color32::from_rgb(229, 229, 229)
            } else {
                SIDE_BG
            };
            painter.rect_filled(r.shrink2(vec2(0.0, 0.5)), 0.0, fill);
            if !phone {
                painter.hline(side.x_range(), r.bottom(), Stroke::new(1.0, LINE));
            }
            let c = pos2(r.center().x, r.top() + 31.0);
            match tb {
                Tab::Favorites => star_icon(&painter, c),
                Tab::Recent => clock_icon(&painter, c),
                Tab::Create => create_icon(&painter, c),
            }
            let w = wpf::width(ui, t(label));
            wpf::text(ui, r.min, ((SIDE_W - w) / 2.0).round(), 57.0, t(label), INK);
        }
        let body = if phone {
            Rect::from_min_max(pos2(full.left(), side.bottom() + 1.0), full.max)
        } else {
            Rect::from_min_max(pos2(side.right() + 1.0, full.top()), full.max)
        };
        let mut act = None;
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| match tab {
            Tab::Recent if !phone => self.recent_list(ui, &recent, &mut act),
            Tab::Recent => self.recent_tab(ui, &recent, &mut act),
            Tab::Favorites => favorites_tab(ui, &p.favorites, &mut act),
            Tab::Create if !phone => self.create_tiles(ui, &mut act),
            Tab::Create => self.create_tab(ui, &mut act),
        });
        match act {
            Some(Act::Open(path)) => {
                self.launch.open = false;
                #[cfg(not(target_arch = "wasm32"))]
                self.open_path(std::path::Path::new(&path));
                #[cfg(target_arch = "wasm32")]
                let _ = path;
            }
            Some(Act::AddFavorite) => {
                #[cfg(not(target_arch = "wasm32"))]
                if let Some(f) = rfd::FileDialog::new()
                    .add_filter("FileMaker", &["fmp12"])
                    .pick_file()
                {
                    let mut p = prefs::get();
                    let s = f.to_string_lossy().into_owned();
                    if !p.favorites.contains(&s) {
                        p.favorites.push(s);
                        prefs::set(p);
                    }
                }
            }
            Some(Act::RemoveFavorite(i)) => {
                let mut p = prefs::get();
                if i < p.favorites.len() {
                    p.favorites.remove(i);
                    prefs::set(p);
                }
            }
            Some(Act::Create) => {
                if let Some(k) = self.launch.template {
                    self.launch.open = false;
                    self.create_from_template(k);
                } else if self.launch.convert {
                    self.launch.open = false;
                    self.pick_convert(ui.ctx());
                } else {
                    // APP-14 §2.1: Cancel keeps the Launch Center open.
                    self.new_blank();
                }
            }
            None => {}
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn pick_convert(&mut self, _ctx: &egui::Context) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("BaseCraft", &["csv", "tab", "txt", "tsv", "mer", "xlsx"])
            .pick_file()
        {
            self.open_path(&p);
        }
    }

    /// In the browser the file lands in `incoming`; `open_more` converts it.
    #[cfg(target_arch = "wasm32")]
    fn pick_convert(&mut self, ctx: &egui::Context) {
        let slot = self.incoming.clone();
        let ctx = ctx.clone();
        wasm_bindgen_futures::spawn_local(async move {
            if let Some(h) = rfd::AsyncFileDialog::new()
                .add_filter("BaseCraft", &["csv", "tab", "txt", "tsv", "mer", "xlsx"])
                .pick_file()
                .await
            {
                let data = h.read().await;
                *slot.borrow_mut() = Some((h.file_name(), data));
                ctx.request_repaint();
            }
        });
    }

    /// Recent: one row per recent file, name and location; a double click opens.
    fn recent_tab(&mut self, ui: &mut egui::Ui, recent: &[String], act: &mut Option<Act>) {
        let r = ui.max_rect();
        let name_w = if self.phone { r.width() } else { 300.0 };
        let head = Rect::from_min_size(r.min, vec2(r.width(), 20.0));
        let painter = ui.painter();
        let cols: &[_] = if self.phone {
            &[(0.0, t("Name"))]
        } else {
            &[(0.0, t("Name")), (name_w, t("Location"))]
        };
        for &(x, s) in cols {
            painter.text(
                pos2(head.left() + x + 4.0, head.center().y),
                Align2::LEFT_CENTER,
                s,
                FontId::proportional(12.0),
                INK,
            );
        }
        painter.hline(head.x_range(), head.bottom(), Stroke::new(1.0, LINE));
        let list = Rect::from_min_max(pos2(r.left(), head.bottom() + 1.0), r.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, path) in recent.iter().enumerate() {
                    let (row, resp) =
                        ui.allocate_exact_size(vec2(list.width(), ROW_H), Sense::click());
                    let name = stem(path);
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    if resp.clicked() {
                        self.launch.selected = Some(i);
                    }
                    if resp.double_clicked() {
                        *act = Some(Act::Open(path.clone()));
                    }
                    let painter = ui.painter();
                    if self.launch.selected == Some(i) {
                        painter.rect_filled(row, 0.0, Color32::from_rgb(204, 228, 247));
                    } else if resp.hovered() {
                        painter.rect_filled(row, 0.0, Color32::from_rgb(242, 246, 252));
                    }
                    painter.hline(row.x_range(), row.bottom() - 0.5, Stroke::new(1.0, LINE));
                    file_icon(
                        painter,
                        Rect::from_center_size(
                            pos2(row.left() + 35.0, row.center().y),
                            vec2(32.0, 32.0),
                        ),
                    );
                    let text = |s: &str, x: f32, w: f32, color| {
                        let mut job = egui::text::LayoutJob::single_section(
                            s.to_string(),
                            egui::TextFormat::simple(FontId::proportional(12.5), color),
                        );
                        job.wrap = egui::text::TextWrapping::truncate_at_width(w);
                        let g = painter.layout_job(job);
                        let y = row.center().y - g.size().y / 2.0;
                        painter.galley(pos2(row.left() + x, y), g, color);
                    };
                    text(&name, 66.0, name_w - 70.0, LINK);
                    if !self.phone {
                        text(path, name_w + 6.0, row.width() - name_w - 12.0, LINK);
                    }
                }
            });
        });
    }

    /// Create: Blank, Convert, then BaseCraft's own templates (ADD-03),
    /// with the chosen one described on the right.
    fn create_tab(&mut self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        let r = ui.max_rect();
        let n = 2 + TEMPLATES.len();
        let per_row = if self.phone {
            ((r.width() - 16.0) / 168.0).floor().max(1.0) as usize
        } else {
            ((r.width() - RIGHT_W - 16.0) / 168.0).floor().max(1.0) as usize
        };
        let rows = n.div_ceil(per_row) as f32;
        let right = if self.phone {
            Rect::from_min_max(pos2(r.left(), r.top() + 14.0 + rows * 168.0), r.max)
        } else {
            Rect::from_min_max(pos2(r.right() - RIGHT_W, r.top()), r.max)
        };
        let painter = ui.painter().clone();
        let chosen = self
            .launch
            .template
            .map_or(usize::from(self.launch.convert), |k| k + 2);
        for i in 0..n {
            let convert = i == 1;
            let label = match i {
                0 => t("Blank"),
                1 => t("Convert"),
                k => TEMPLATES[k - 2].name(),
            };
            let (col, row) = ((i % per_row) as f32, (i / per_row) as f32);
            let tile = Rect::from_min_size(
                r.min + vec2(16.0 + col * 168.0, 14.0 + row * 168.0),
                vec2(158.0, 158.0),
            );
            let resp = ui.interact(
                tile,
                egui::Id::NULL.with(("create_tile", i)),
                Sense::click(),
            );
            let sel = chosen == i;
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, sel, label));
            if resp.clicked() {
                self.launch.convert = convert;
                self.launch.template = i.checked_sub(2);
            }
            if resp.double_clicked() {
                *act = Some(Act::Create);
            }
            if sel || resp.hovered() {
                let fill = if sel {
                    Color32::from_rgb(238, 238, 238)
                } else {
                    Color32::from_rgb(246, 246, 246)
                };
                painter.rect_filled(tile, 10.0, fill);
            }
            let icon =
                Rect::from_center_size(tile.center_top() + vec2(0.0, 66.0), vec2(42.0, 60.0));
            if convert {
                convert_icon(&painter, icon);
            } else {
                page(&painter, icon, Color32::WHITE, 1.0, i == 0);
            }
            let font = FontId::proportional(13.0);
            let at = tile.center_top() + vec2(0.0, 131.0);
            if sel {
                let g = painter.layout_no_wrap(label.into(), font, Color32::WHITE);
                let bg = Rect::from_center_size(at, g.size() + vec2(12.0, 6.0));
                painter.rect_filled(bg, 2.0, ACCENT);
                bold(&painter, bg.min + vec2(6.0, 3.0), g, Color32::WHITE);
            } else {
                let g = painter.layout_no_wrap(label.into(), font, INK);
                bold(&painter, at - g.size() / 2.0, g, INK);
            }
        }
        // The details panel.
        painter.rect_filled(right, 0.0, Color32::from_rgb(230, 230, 230));
        painter.vline(right.left(), right.y_range(), Stroke::new(1.0, LINE));
        let preview = Rect::from_min_size(
            right.min + vec2(10.0, 16.0),
            vec2(right.width() - 20.0, 200.0),
        );
        painter.rect_filled(preview, 0.0, Color32::from_rgb(224, 224, 224));
        painter.rect_stroke(
            preview,
            0.0,
            Stroke::new(1.0, Color32::from_rgb(190, 190, 190)),
            StrokeKind::Inside,
        );
        let big = Rect::from_center_size(preview.center(), vec2(88.0, 125.0));
        let (title, text) = if let Some(k) = self.launch.template {
            page(&painter, big, Color32::WHITE, 2.0, false);
            (TEMPLATES[k].name(), TEMPLATES[k].about())
        } else if self.launch.convert {
            convert_icon(&painter, big);
            (
                t("Convert"),
                t(
                    "Creates an app from a CSV, tab-separated or Excel file: one field per column, one record per row.",
                ),
            )
        } else {
            page(&painter, big, Color32::WHITE, 2.0, true);
            (t("Blank"), t(BLANK_ABOUT))
        };
        let info = Rect::from_min_max(
            pos2(right.left() + 12.0, preview.bottom() + 14.0),
            pos2(right.right() - 12.0, right.bottom() - 50.0),
        );
        let g = painter.layout_no_wrap(title.into(), FontId::proportional(13.0), INK);
        bold(&painter, info.min, g, INK);
        let info = info.with_min_y(info.top() + 24.0);
        ui.scope_builder(egui::UiBuilder::new().max_rect(info), |ui| {
            ui.label(egui::RichText::new(text).color(INK).size(12.5));
        });
        let button = Rect::from_min_max(
            pos2(right.left() + 12.0, right.bottom() - 40.0),
            pos2(right.right() - 12.0, right.bottom() - 14.0),
        );
        let b = egui::Button::new(egui::RichText::new(t("Create")).color(Color32::WHITE))
            .fill(ACCENT)
            .stroke(Stroke::NONE)
            .corner_radius(0.0);
        if ui.put(button, b).clicked() {
            *act = Some(Act::Create);
        }
    }
    /// The Launch Center window's own menu bar (VIS-39): File, Edit,
    /// Tools, Window, Help over the client area's top 17 px. Whether
    /// File › Close was chosen.
    fn launch_menu(&mut self, ui: &mut egui::Ui) -> bool {
        let top = ui.max_rect().min;
        let bar = Rect::from_min_size(top, vec2(ui.max_rect().width(), 17.0));
        ui.painter().rect_filled(bar, 0.0, Color32::WHITE);
        let mut x = 0.0;
        let mut close = false;
        for (i, key) in ["File", "Edit", "Tools", "Window", "Help"]
            .into_iter()
            .enumerate()
        {
            let s = t(key);
            let r = Rect::from_min_size(top + vec2(x, 0.0), vec2(wpf::width(ui, s) + 14.0, 17.0));
            x += r.width();
            let resp = ui.interact(r, egui::Id::NULL.with(("launch_menu", i)), Sense::click());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::MenuItem, true, s));
            if resp.hovered() {
                ui.painter()
                    .rect_filled(r, 0.0, Color32::from_rgb(229, 243, 255));
            }
            let font = crate::chrome::font(wpf::PX);
            let ink = Color32::from_rgb(0x21, 0x21, 0x21);
            ui.painter()
                .text(r.center(), Align2::CENTER_CENTER, s, font, ink);
            // ponytail: Edit, Window and Help have nothing to offer here.
            egui::Popup::menu(&resp).show(|ui| match key {
                "File" => {
                    if ui.button(t("Open…")).clicked() {
                        self.open_dialog(ui.ctx());
                    }
                    if ui.button(t("Close")).clicked() {
                        close = true;
                    }
                }
                "Tools" if ui.button(t("Preferences…")).clicked() => {
                    self.prefs = Some(prefs::get());
                }
                _ => {}
            });
        }
        close
    }

    /// Recent on the desktop as FileMaker draws it (VIS-39): a Name and
    /// Location header, 50 px rows and a 1 px line, the file's 32 px icon,
    /// its name in 16 px, its location in 12 px.
    fn recent_list(&mut self, ui: &mut egui::Ui, recent: &[String], act: &mut Option<Act>) {
        use wpf::{at, text};
        let r = ui.max_rect();
        let o = r.min;
        let painter = ui.painter().clone();
        crate::chrome::region(ui, at(o, [2.0, 1.0, 935.0, 20.0]), "en-tête de colonnes");
        for (x, w, s) in [(2.0, 300.0, t("Name")), (302.0, 633.0, t("Location"))] {
            wpf::header_cell(ui, at(o, [x, 1.0, w, 20.0]), &format!("colonne {s}"));
            text(ui, o, x + 2.0, 3.0, s, INK);
        }
        let list = Rect::from_min_max(r.min + vec2(0.0, 21.0), r.max);
        ui.scope_builder(egui::UiBuilder::new().max_rect(list), |ui| {
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, path) in recent.iter().enumerate() {
                    let (row, resp) = ui.allocate_exact_size(vec2(935.0, ROW_H), Sense::click());
                    let name = stem(path);
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    if resp.clicked() {
                        self.launch.selected = Some(i);
                    }
                    if resp.double_clicked() {
                        *act = Some(Act::Open(path.clone()));
                    }
                    let line = Rect::from_min_size(row.min, vec2(row.width(), 50.0));
                    if self.launch.selected == Some(i) {
                        painter.rect_filled(line, 0.0, Color32::from_rgb(204, 232, 255));
                    } else if resp.hovered() {
                        painter.rect_filled(line, 0.0, Color32::from_rgb(229, 243, 255));
                    }
                    let s = Stroke::new(1.0, Color32::from_rgb(0xE6, 0xE6, 0xE6));
                    painter.hline(row.x_range(), row.bottom() - 0.5, s);
                    file_icon(&painter, at(row.min, [19.0, 9.0, 32.0, 32.0]));
                    let cut = |s: &str, size: f32, w: f32| {
                        let mut job = egui::text::LayoutJob::single_section(
                            s.to_string(),
                            egui::TextFormat::simple(crate::chrome::font(size), INK),
                        );
                        job.wrap = egui::text::TextWrapping::truncate_at_width(w);
                        painter.layout_job(job)
                    };
                    let g = cut(&name, 16.0, 230.0);
                    painter.galley(
                        row.min + vec2(67.0, 17.0 + (24.0 - g.size().y) / 2.0),
                        g,
                        INK,
                    );
                    let g = cut(path, wpf::PX, 618.0);
                    painter.galley(row.min + vec2(307.0, 16.0), g, INK);
                }
            });
        });
    }

    /// Create on the desktop as FileMaker lays it out (VIS-40): the space
    /// of FileMaker's announcement left empty, 160 px tiles (Blank,
    /// Convert, then « Démarrage » and BaseCraft's templates), the details
    /// panel at the right with its blue Create button.
    fn create_tiles(&mut self, ui: &mut egui::Ui, act: &mut Option<Act>) {
        let r = ui.max_rect();
        let o = r.min;
        let panel = Rect::from_min_max(
            pos2(r.right() - 327.0, r.top() + 5.0),
            pos2(r.right() - 2.0, r.bottom() - 2.0),
        );
        let per_row = ((panel.left() - r.left() - 31.0) / 180.0).floor().max(1.0) as usize;
        let painter = ui.painter().clone();
        let chosen = self
            .launch
            .template
            .map_or(usize::from(self.launch.convert), |k| k + 2);
        let (bold, ..) = crate::fonts::family(Some("Segoe UI"), true, false);
        let bold = FontId::new(wpf::PX, bold);
        for i in 0..2 + TEMPLATES.len() {
            let label = match i {
                0 => t("Blank"),
                1 => t("Convert"),
                k => TEMPLATES[k - 2].name(),
            };
            let (col, y) = if i < 2 {
                (i, 150.0)
            } else {
                (
                    (i - 2) % per_row,
                    355.0 + ((i - 2) / per_row) as f32 * 180.0,
                )
            };
            let tile = wpf::at(o, [14.0 + col as f32 * 180.0, y, 160.0, 160.0]);
            let resp = ui.interact(
                tile,
                egui::Id::NULL.with(("create_tile", i)),
                Sense::click(),
            );
            let sel = chosen == i;
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, sel, label));
            if resp.clicked() {
                self.launch.convert = i == 1;
                self.launch.template = i.checked_sub(2);
            }
            if resp.double_clicked() {
                *act = Some(Act::Create);
            }
            if sel || resp.hovered() {
                let fill = if sel { 0xF0 } else { 0xF7 };
                painter.rect_filled(tile, 0.0, Color32::from_gray(fill));
            }
            picture(&painter, wpf::at(tile.min, [32.0, 21.0, 96.0, 96.0]), i);
            let g = painter.layout_no_wrap(label.into(), bold.clone(), INK);
            let w = g.size().x.round() + 6.0;
            let cap = Rect::from_min_size(
                pos2((tile.center().x - w / 2.0).round(), tile.top() + 123.0),
                vec2(w, 20.0),
            );
            let id = egui::Id::NULL.with(("create_caption", i));
            ui.interact(cap, id, Sense::hover())
                .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, label));
            let ink = if sel {
                painter.rect_filled(cap, 0.0, ACCENT);
                Color32::WHITE
            } else {
                INK
            };
            painter.text(
                cap.center(),
                Align2::CENTER_CENTER,
                label,
                bold.clone(),
                ink,
            );
        }
        // « Démarrage »: BaseCraft's templates, a line under the title.
        let title = t("Starter");
        let tr = wpf::at(o, [25.0, 324.0, 0.0, 15.0]);
        let g = painter.layout_no_wrap(title.into(), bold.clone(), INK);
        let tr = Rect::from_min_size(tr.min, vec2(g.size().x.round(), 15.0));
        ui.interact(tr, egui::Id::NULL.with("create_group"), Sense::hover())
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title));
        painter.galley(tr.min - vec2(0.0, 1.0), g, INK);
        let s = Stroke::new(1.0, Color32::from_rgb(0xB4, 0xB4, 0xB4));
        painter.hline(tr.left()..=o.x + 578.0, tr.bottom() + 6.5, s);
        // The details panel.
        painter.rect_filled(panel, 0.0, Color32::from_rgb(0xE3, 0xE3, 0xE3));
        let big = wpf::at(panel.min, [62.0, 13.0, 200.0, 200.0]);
        picture(&painter, big, chosen);
        let (title, text) = if let Some(k) = self.launch.template {
            (TEMPLATES[k].name(), TEMPLATES[k].about())
        } else if self.launch.convert {
            (
                t("Convert"),
                t(
                    "Creates an app from a CSV, tab-separated or Excel file: one field per column, one record per row.",
                ),
            )
        } else {
            (t("Blank"), t(BLANK_ABOUT))
        };
        let tr = wpf::at(panel.min, [15.0, 227.0, 286.0, 15.0]);
        ui.interact(tr, egui::Id::NULL.with("create_title"), Sense::hover())
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, title));
        painter.text(
            tr.left_top() - vec2(0.0, 1.0),
            Align2::LEFT_TOP,
            title,
            bold,
            INK,
        );
        // Paragraphs are named as FileMaker's text: « a / b ».
        let named = text.replace("\n\n", " / ");
        wpf::para_named(
            ui,
            wpf::at(panel.min, [15.0, 250.0, 286.0, 75.0]),
            &named,
            text,
        );
        let b = wpf::at(panel.min, [14.0, 529.0, 297.0, 26.0]);
        let resp = ui.interact(b, egui::Id::NULL.with("create_button"), Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, t("Create")));
        let fill = if resp.hovered() {
            Color32::from_rgb(0x10, 0x6E, 0xBE)
        } else {
            ACCENT
        };
        painter.rect_filled(b, 0.0, fill);
        let font = crate::chrome::font(wpf::PX);
        painter.text(
            b.center(),
            Align2::CENTER_CENTER,
            t("Create"),
            font,
            Color32::WHITE,
        );
        if resp.clicked() {
            *act = Some(Act::Create);
        }
    }
}

/// Create's picture of tile `i` in its square `r` (BaseCraft's own):
/// Blank a page with a +, Convert its arrows, a template a coloured
/// square with a card on it.
fn picture(p: &egui::Painter, r: Rect, i: usize) {
    let k = r.width() / 96.0;
    match i {
        0 => page(
            p,
            Rect::from_center_size(r.center(), vec2(60.0, 80.0) * k),
            Color32::WHITE,
            k,
            true,
        ),
        1 => convert_icon(p, Rect::from_center_size(r.center(), vec2(60.0, 80.0) * k)),
        _ => {
            const FILLS: [u32; 4] = [0x4FA36C, 0x3C82C8, 0x8A63C0, 0xE8668F];
            let c = FILLS[(i - 2) % FILLS.len()];
            let fill = Color32::from_rgb((c >> 16) as u8, (c >> 8) as u8, c as u8);
            p.rect_filled(r, 8.0 * k, fill);
            let card = Rect::from_center_size(r.center(), vec2(56.0, 40.0) * k);
            p.rect_filled(card, 3.0 * k, Color32::WHITE);
            let s = Stroke::new(2.0 * k, fill);
            for j in 0..3 {
                let y = card.top() + (10.0 + 10.0 * j as f32) * k;
                p.line_segment(
                    [
                        pos2(card.left() + 8.0 * k, y),
                        pos2(card.right() - 8.0 * k, y),
                    ],
                    s,
                );
            }
        }
    }
}

/// Favorites: "Add App", then a card per favorite file; a click opens it.
fn favorites_tab(ui: &mut egui::Ui, favorites: &[String], act: &mut Option<Act>) {
    let r = ui.max_rect();
    let size = vec2(160.0, 160.0);
    let per_row = (((r.width() - 16.0) / (size.x + 12.0)).floor() as usize).max(1);
    let painter = ui.painter().clone();
    for i in 0..=favorites.len() {
        let at = r.min
            + vec2(16.0, 12.0)
            + vec2(
                (i % per_row) as f32 * (size.x + 12.0),
                (i / per_row) as f32 * (size.y + 12.0),
            );
        let card = Rect::from_min_size(at, size);
        let id = egui::Id::NULL.with(("favorite", i));
        let (label, path) = match i.checked_sub(1).and_then(|j| favorites.get(j)) {
            None => (t("Add App").to_string(), None),
            Some(p) => (stem(p), Some(p)),
        };
        let enabled = path.is_some() || cfg!(not(target_arch = "wasm32"));
        let sense = if enabled {
            Sense::click()
        } else {
            Sense::hover()
        };
        let resp = ui.interact(card, id, sense);
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, &label));
        let fill = if resp.hovered() && enabled {
            Color32::from_rgb(244, 244, 244)
        } else {
            Color32::WHITE
        };
        painter.rect_filled(card, 8.0, fill);
        painter.rect_stroke(
            card,
            8.0,
            Stroke::new(1.0, Color32::from_rgb(160, 160, 160)),
            StrokeKind::Inside,
        );
        let c = card.center_top() + vec2(0.0, 62.0);
        match path {
            None => {
                let s = Stroke::new(6.0, Color32::from_rgb(200, 200, 200));
                painter.line_segment([c - vec2(15.0, 0.0), c + vec2(15.0, 0.0)], s);
                painter.line_segment([c - vec2(0.0, 15.0), c + vec2(0.0, 15.0)], s);
            }
            Some(p) => {
                file_icon(&painter, Rect::from_center_size(c, vec2(48.0, 48.0)));
                resp.clone().on_hover_text(p);
            }
        }
        let mut job = egui::text::LayoutJob::single_section(
            label.clone(),
            egui::TextFormat::simple(FontId::proportional(13.0), INK),
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(size.x - 16.0);
        let g = painter.layout_job(job);
        bold(
            &painter,
            card.center_top() + vec2(-g.size().x / 2.0, 117.0),
            g,
            INK,
        );
        if resp.clicked() {
            *act = Some(match path {
                None => Act::AddFavorite,
                Some(p) => Act::Open(p.clone()),
            });
        }
        if path.is_some() {
            resp.context_menu(|ui| {
                if ui.button(t("Remove from Favorites")).clicked() {
                    *act = Some(Act::RemoveFavorite(i - 1));
                    ui.close();
                }
            });
        }
    }
}

/// Bold text: egui's fonts have no bold face, so the text is drawn twice.
fn bold(p: &egui::Painter, at: Pos2, g: std::sync::Arc<egui::Galley>, color: Color32) {
    p.galley(at, g.clone(), color);
    p.galley(at + vec2(0.6, 0.0), g, color);
}

/// A page with a folded corner (and a "+" on it).
fn page(p: &egui::Painter, r: Rect, fill: Color32, width: f32, plus: bool) {
    let f = r.width() * 0.3;
    let pts = vec![
        r.left_top(),
        pos2(r.right() - f, r.top()),
        pos2(r.right(), r.top() + f),
        r.right_bottom(),
        r.left_bottom(),
    ];
    p.add(Shape::convex_polygon(pts.clone(), fill, Stroke::NONE));
    let s = Stroke::new(width, ICON);
    p.add(Shape::closed_line(pts, s));
    p.add(Shape::line(
        vec![
            pos2(r.right() - f, r.top()),
            pos2(r.right() - f, r.top() + f),
            pos2(r.right(), r.top() + f),
        ],
        s,
    ));
    if plus {
        let c = r.center() + vec2(0.0, f * 0.15);
        let h = r.width() * 0.18;
        p.line_segment([c - vec2(h, 0.0), c + vec2(h, 0.0)], s);
        p.line_segment([c - vec2(0.0, h), c + vec2(0.0, h)], s);
    }
}

/// A file of the lists: a page holding a stack of record lines.
fn file_icon(p: &egui::Painter, r: Rect) {
    let tile = Rect::from_center_size(r.center(), r.size() * 0.95);
    p.rect_filled(tile, 3.0, Color32::from_rgb(226, 218, 244));
    let pg = Rect::from_center_size(
        tile.center(),
        vec2(tile.width() * 0.5, tile.height() * 0.62),
    );
    page(p, pg, Color32::WHITE, 1.0, false);
    let s = Stroke::new(1.0, Color32::from_rgb(112, 64, 170));
    for k in 0..3 {
        let y = pg.top() + pg.height() * (0.45 + 0.17 * k as f32);
        p.line_segment([pos2(pg.left() + 3.0, y), pos2(pg.right() - 3.0, y)], s);
    }
}

/// Convert: a page in front of another, with a turning arrow.
fn convert_icon(p: &egui::Painter, r: Rect) {
    let w = r.width() * 0.78;
    let h = r.height() * 0.82;
    let back = Rect::from_min_size(pos2(r.right() - w, r.top()), vec2(w, h));
    let front = Rect::from_min_size(pos2(r.left(), r.bottom() - h), vec2(w, h));
    page(p, back, Color32::from_rgb(222, 222, 222), 1.0, false);
    page(p, front, Color32::WHITE, 1.0, false);
    let s = Stroke::new(1.0, ICON);
    let c = front.center() + vec2(front.width() * 0.05, front.height() * 0.05);
    let rad = front.width() * 0.28;
    let arc: Vec<Pos2> = (0..=12)
        .map(|k| {
            let a = std::f32::consts::PI * (-0.5 + k as f32 / 12.0 * 1.0);
            c + vec2(a.cos(), a.sin()) * rad
        })
        .collect();
    let end = pos2(c.x - rad * 0.9, c.y + rad);
    let mut line = arc;
    line.push(end);
    p.add(Shape::line(line, s));
    let a = rad * 0.35;
    p.line_segment([end, end + vec2(a, -a)], s);
    p.line_segment([end, end + vec2(a, a)], s);
}

/// Favorites: a star with a small "+" box.
fn star_icon(p: &egui::Painter, c: Pos2) {
    let pts: Vec<Pos2> = (0..10)
        .map(|k| {
            let r = if k % 2 == 0 { 23.0 } else { 10.0 };
            let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
            c + vec2(a.cos(), a.sin()) * r
        })
        .collect();
    p.add(Shape::convex_polygon(
        pts.iter().skip(1).step_by(2).copied().collect(),
        Color32::from_rgb(228, 228, 228),
        Stroke::NONE,
    ));
    for k in (0..10).step_by(2) {
        let tri = vec![pts[(k + 9) % 10], pts[k], pts[k + 1]];
        p.add(Shape::convex_polygon(
            tri,
            Color32::from_rgb(228, 228, 228),
            Stroke::NONE,
        ));
    }
    p.add(Shape::closed_line(pts, Stroke::new(1.0, ICON)));
    let b = Rect::from_center_size(c + vec2(12.0, 16.0), vec2(11.0, 11.0));
    p.rect_filled(b, 1.0, Color32::from_rgb(245, 245, 245));
    p.rect_stroke(b, 1.0, Stroke::new(1.0, ICON), StrokeKind::Inside);
    let s = Stroke::new(1.0, INK);
    p.line_segment(
        [b.center() - vec2(3.0, 0.0), b.center() + vec2(3.0, 0.0)],
        s,
    );
    p.line_segment(
        [b.center() - vec2(0.0, 3.0), b.center() + vec2(0.0, 3.0)],
        s,
    );
}

/// Recent: a clock.
fn clock_icon(p: &egui::Painter, c: Pos2) {
    p.circle(
        c,
        20.0,
        Color32::from_rgb(232, 232, 232),
        Stroke::new(1.5, ICON),
    );
    p.circle_stroke(c, 16.0, Stroke::new(1.0, ICON));
    let s = Stroke::new(1.5, INK);
    p.line_segment([c, c + vec2(0.0, -11.0)], s);
    p.line_segment([c, c + vec2(7.0, 6.0)], s);
}

/// Create: a pencil crossing a brush.
fn create_icon(p: &egui::Painter, c: Pos2) {
    let s = Stroke::new(1.0, ICON);
    // A bar from `a` to `b`, `w` wide.
    let bar = |a: Pos2, b: Pos2, w: f32, fill: Color32| {
        let n = (b - a).normalized().rot90() * (w / 2.0);
        p.add(Shape::convex_polygon(
            vec![a + n, b + n, b - n, a - n],
            fill,
            s,
        ));
    };
    // The pencil, top left to bottom right, its point at the bottom.
    let (a, b) = (c + vec2(-17.0, -17.0), c + vec2(10.0, 10.0));
    bar(a, b, 6.0, Color32::from_rgb(236, 236, 236));
    let d = (b - a).normalized();
    let n = d.rot90() * 3.0;
    p.add(Shape::convex_polygon(
        vec![b + n, b + d * 8.0, b - n],
        Color32::WHITE,
        s,
    ));
    // The brush, top right to bottom left: a thin handle, then the bristles.
    let (a, b) = (c + vec2(17.0, -17.0), c + vec2(-6.0, 6.0));
    bar(a, b, 4.0, Color32::from_rgb(236, 236, 236));
    let d = (b - a).normalized();
    let n = d.rot90();
    let tip = b + d * 13.0;
    p.add(Shape::convex_polygon(
        vec![
            b + n * 3.0,
            tip + n * 1.0 + d.rot90() * 0.0,
            tip - n * 4.0,
            b - n * 3.0,
        ],
        Color32::from_rgb(200, 200, 200),
        s,
    ));
}

/// File name without folder or extension, for Windows and Unix paths alike
/// (the preferences may come from either).
fn stem(path: &str) -> String {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.rsplit_once('.').map_or(name, |(s, _)| s).to_string()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    /// ADD-03 §2.3: a template's file keeps its table and layout names,
    /// has the fields on its layout, no records, and `Admin` with no
    /// password; the blank file's locale.
    #[test]
    fn templates_build() {
        for (k, tpl) in TEMPLATES.iter().enumerate() {
            let (name, bytes) = template_file(k).unwrap();
            let file = fmp12::File::from_bytes(bytes).unwrap();
            let db = Database::load(&file).unwrap();
            assert_eq!(db.tables.len(), 1);
            let t = &db.tables[0];
            assert_eq!(t.name, name);
            assert_eq!(t.fields.len(), tpl.fields.len());
            assert!(t.records.is_empty());
            let l = db.layouts.iter().find(|l| l.name == name).unwrap();
            // A label and a field per field.
            assert_eq!(l.objects.len(), 2 * t.fields.len());
            let admin = db.accounts.iter().find(|a| a.name == "Admin").unwrap();
            assert!(admin.check_password(""));
            let blank = fmp12::File::from_bytes(fmp12::schema_edit::new_file("x").unwrap());
            let want = fmp12::schema::locale(&blank.unwrap()).unwrap().language;
            assert_eq!(fmp12::schema::locale(&file).unwrap().language, want);
        }
    }
}
