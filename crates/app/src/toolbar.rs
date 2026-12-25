//! The status toolbar and layout bar as in FileMaker 26: the record book
//! (previous / next, record number, slider), found and total counts and
//! (Sorted), Show All, New / Delete Record, Find, Sort, Share, Quick Find;
//! in Find mode the requests, Perform Find, Cancel Find, Saved Finds,
//! Include / Omit and Insert › Operators; in Preview mode the pages, Save
//! as Excel / PDF and Print (APP-01 §2.2). Also the mode shortcuts (Ctrl+B,
//! F, L, U, S…).

use std::collections::BTreeMap;

use eframe::egui::{self, Color32};
use fmp12::triggers::event;

use crate::{App, Mode, View, chrome, design, i18n, tr};

pub fn tx(key: &'static str) -> &'static str {
    if !i18n::french() {
        return tr(key);
    }
    match key {
        "Found" => "Trouvés",
        "Records" => "Enregistrements",
        "Edit..." => "Modifier...",
        "Requests" => "Requêtes",
        "Find Requests" => "Requêtes de recherche",
        "Delete Request" => "Supprimer la requête",
        "Duplicate Request" => "Dupliquer la requête",
        "Add New Request" => "Ajouter une requête",
        "Cancel Find" => "Annuler la recherche",
        "Constrain Found Set" => "Restreindre l'ensemble trouvé",
        "Extend Found Set" => "Étendre l'ensemble trouvé",
        "Matching records:" => "Enregistrements concordants :",
        "Include" => "Inclure(d)",
        "Insert:" => "Insérer :",
        "Operators" => "Opérateurs",
        "Find operators" => "Opérateurs de recherche",
        "Quick Find" => "Recherche rapide",
        "The provided find criteria are not valid. Enter a valid request before continuing." => {
            "Les critères de recherche fournis ne sont pas valides. Entrer une demande valide avant de poursuivre."
        }
        "The value in this field must be a valid date between the years 1 and 4000." => {
            "La valeur de cette rubrique doit être une date valable comprise entre l'an 1 et l'an 4000."
        }
        "The value in this field must be a valid time." => {
            "La valeur de cette rubrique doit être une heure valable."
        }
        "This field contains a nonconforming find criterion." => {
            "Cette rubrique contient un critère de recherche non conforme."
        }
        "No records match this find criteria." => {
            "Aucun enregistrement ne correspond à ces critères de recherche."
        }
        "Share" => "Partager",
        "Sharing a file needs FileMaker Server." => {
            "Le partage d'un fichier demande FileMaker Server."
        }
        "Record number" => "Numéro d'enregistrement",
        "Previous record" => "Enregistrement précédent",
        "Next record" => "Enregistrement suivant",
        "Record slider" => "Curseur des enregistrements",
        "Records pie chart" => "Graphique circulaire des enregistrements",
        "Form View" => "Afficher en formulaire",
        "List View" => "Afficher en liste",
        "Table View" => "Afficher en tableau",
        "Quick Find magnifier" => "Loupe de recherche rapide",
        "Find options" => "Options de recherche",
        "Status toolbar" => "Barre d'outils d'état",
        "Record navigation" => "Navigation des enregistrements",
        "Request navigation" => "Navigation des requêtes",
        "Previous request" => "Requête précédente",
        "Next request" => "Requête suivante",
        "Request number" => "Numéro de requête",
        "Request slider" => "Curseur des requêtes",
        "Page navigation" => "Navigation des pages",
        "Previous page" => "Page précédente",
        "Next page" => "Page suivante",
        "Page number" => "Numéro de page",
        "Page slider" => "Curseur des pages",
        "Omit request" => "Ignorer(x)",
        "Layout bar" => "Barre de modèle",
        "Content" => "Contenu",
        "Saved Finds" => "Recherches enregistrées",
        "Pages" => "Pages",
        "Save as Excel" => "Enregistrer au format Excel",
        "Save as PDF" => "Enregistrer au format PDF",
        "Print" => "Imprimer",
        "Print Setup" => "Configuration impression",
        "Formatting Bar" => "Barre de texte",
        "Table:" => "Table :",
        "Theme:" => "Thème :",
        "Recent Finds" => "Recherches récentes",
        "Customize Status Toolbar…" => "Personnaliser la barre d'outils…",
        "Labels" => "Libellés",
        "Customize" => "Personnaliser",
        "Toolbars" => "Barres d'outils",
        "Commands" => "Commandes",
        "Toolbars:" => "Barres d'outils :",
        "Toolbar" => "Barre d'outils",
        "New Toolbar..." => "Nouvelle barre d'outils...",
        "Rename..." => "Renommer...",
        "Reset..." => "Réinitialiser...",
        "Close" => "Fermer",
        "Exact match" => "mot entier (ou vide)",
        "Match entire field" => "rubrique entière",
        "Find duplicate values" => "rechercher les doublons",
        "Less than" => "inférieur à",
        "Less than or equal" => "inférieur ou égal à",
        "Greater than" => "supérieur à",
        "Greater than or equal" => "supérieur ou égal à",
        "Range" => "intervalle",
        "Today's date" => "date du jour",
        "Invalid date or time" => "date/heure incorrecte",
        "One character" => "l'un des caractères",
        "One digit" => "l'un des chiffres",
        "Zero or more characters" => "zéro, un ou plusieurs caractères",
        "Literal text" => "expression (à partir du début du mot)",
        k => tr(k),
    }
}

/// Insert › Operators of Find mode: operator and description.
pub const OPERATORS: [(&str, &str); 14] = [
    ("=", "Exact match"),
    ("==", "Match entire field"),
    ("!", "Find duplicate values"),
    ("<", "Less than"),
    ("≤", "Less than or equal"),
    (">", "Greater than"),
    ("≥", "Greater than or equal"),
    ("...", "Range"),
    ("//", "Today's date"),
    ("?", "Invalid date or time"),
    ("@", "One character"),
    ("#", "One digit"),
    ("*", "Zero or more characters"),
    ("\"\"", "Literal text"),
];

#[derive(Default)]
pub struct State {
    /// Record number being typed in the record book.
    goto: Option<String>,
    /// Quick Find text.
    pub quick: String,
    /// FND-08 §2.6: the texts searched, most recent first; in memory
    /// only (not in the file nor the preferences). ponytail: no cap, the
    /// maximum length is 🔸.
    pub quick_history: Vec<String>,
    /// Customize Status Toolbar: buttons hidden, labels shown.
    hidden: Vec<&'static str>,
    no_labels: bool,
    /// The Customize Status Toolbar window is open.
    pub customize: bool,
}

/// Field that had the keyboard last (Insert menu, Insert › Operators): its
/// text edit, and where its text lives.
#[derive(Clone, Copy, Debug)]
pub struct Focus {
    pub id: egui::Id,
    /// Browse mode: (table, record, value key); Find mode: field id.
    pub record: Option<(u32, usize, u32)>,
    pub find: Option<u32>,
}

pub fn focus_key() -> egui::Id {
    egui::Id::NULL.with("bc_field_focus")
}

/// Remembers the field being edited.
pub fn set_focus(ctx: &egui::Context, f: Focus) {
    ctx.data_mut(|d| d.insert_temp(focus_key(), f));
}

pub fn last_focus(ctx: &egui::Context) -> Option<Focus> {
    ctx.data(|d| d.get_temp(focus_key()))
}

/// Inserts `ins` at the cursor of text edit `id` showing `text` (at the
/// end when it never had the cursor), and puts the cursor after it.
pub fn insert_at_cursor(ctx: &egui::Context, id: egui::Id, text: &mut String, ins: &str) {
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    let n = text.chars().count();
    let (a, b) = state.cursor.char_range().map_or((n, n), |r| {
        let (x, y) = (r.primary.index.0.min(n), r.secondary.index.0.min(n));
        (x.min(y), x.max(y))
    });
    let byte = |i: usize| text.char_indices().nth(i).map_or(text.len(), |(p, _)| p);
    let (ba, bb) = (byte(a), byte(b));
    text.replace_range(ba..bb, ins);
    let at = egui::text::CCursor::new(a + ins.chars().count());
    state
        .cursor
        .set_char_range(Some(egui::text::CCursorRange::one(at)));
    state.store(ctx, id);
    ctx.memory_mut(|m| m.request_focus(id));
}

/// Find mode's chosen Include or Omit (VIS-09 §5).
const DARK_ON: chrome::Look = chrome::Look {
    fill: chrome::rgb(0x333333),
    border: Color32::BLACK,
    ink: Color32::WHITE,
};
/// The view in use on a dark bar: its icon blue.
const DARK_ON_VIEW: chrome::Look = chrome::Look {
    ink: chrome::rgb(0x78BFFF),
    ..DARK_ON
};

/// Toolbar icons, drawn (no font has them all).
#[derive(Clone, Copy)]
enum Icon {
    ShowAll,
    New,
    Delete,
    Find,
    FindNew,
    FindDelete,
    Perform,
    Cancel,
    Sort,
    Share,
    Page,
    Print,
}

/// Saved Finds' star (VIS-09).
fn star(p: &egui::Painter, c: egui::Pos2, color: Color32) {
    let pts: Vec<egui::Pos2> = (0..10)
        .map(|k| {
            let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
            let r = if k % 2 == 0 { 8.0 } else { 3.5 };
            c + r * egui::vec2(a.cos(), a.sin())
        })
        .collect();
    for k in 0..10 {
        p.add(egui::Shape::convex_polygon(
            vec![c, pts[k], pts[(k + 1) % 10]],
            color,
            egui::Stroke::NONE,
        ));
    }
    p.circle_filled(c, 2.0, Color32::WHITE);
}

fn paint_icon(p: &egui::Painter, c: egui::Pos2, icon: Icon, color: Color32) {
    use egui::{Rect, Stroke, pos2, vec2};
    let s = Stroke::new(1.4, color);
    let square = |p: &egui::Painter| {
        p.rect_filled(Rect::from_center_size(c, vec2(12.0, 12.0)), 1.0, color);
    };
    let glass = |p: &egui::Painter| {
        p.circle_stroke(c + vec2(-1.5, -1.5), 4.5, s);
        p.line_segment([c + vec2(1.8, 1.8), c + vec2(5.5, 5.5)], s);
    };
    let bar = |p: &egui::Painter, x: f32, y: f32, plus: bool, col: Color32| {
        let at = c + vec2(x, y);
        let st = Stroke::new(1.6, col);
        p.line_segment([at - vec2(3.0, 0.0), at + vec2(3.0, 0.0)], st);
        if plus {
            p.line_segment([at - vec2(0.0, 3.0), at + vec2(0.0, 3.0)], st);
        }
    };
    match icon {
        Icon::ShowAll => {
            for d in [vec2(-3.0, -3.0), vec2(-1.5, -1.5)] {
                p.rect_stroke(
                    Rect::from_center_size(c + d, vec2(11.0, 11.0)),
                    0.0,
                    Stroke::new(1.0, color),
                    egui::StrokeKind::Inside,
                );
            }
            p.rect_filled(
                Rect::from_center_size(c + vec2(1.5, 1.5), vec2(11.0, 11.0)),
                0.0,
                color,
            );
        }
        Icon::New | Icon::Delete => {
            square(p);
            bar(p, 0.0, 0.0, matches!(icon, Icon::New), Color32::WHITE);
        }
        Icon::Find => glass(p),
        Icon::FindNew | Icon::FindDelete => {
            glass(p);
            bar(p, 5.5, -5.5, matches!(icon, Icon::FindNew), color);
        }
        Icon::Perform => {
            p.circle_stroke(c, 6.5, s);
            p.add(egui::Shape::convex_polygon(
                vec![
                    c + vec2(-2.0, -3.5),
                    c + vec2(3.5, 0.0),
                    c + vec2(-2.0, 3.5),
                ],
                color,
                Stroke::NONE,
            ));
        }
        Icon::Cancel => {
            p.line_segment([c + vec2(-5.0, -5.0), c + vec2(5.0, 5.0)], s);
            p.line_segment([c + vec2(5.0, -5.0), c + vec2(-5.0, 5.0)], s);
        }
        Icon::Sort => {
            let s = Stroke::new(1.0, color);
            p.line_segment([c + vec2(-3.5, -6.0), c + vec2(-3.5, 6.0)], s);
            p.line_segment([c + vec2(-6.5, 3.0), c + vec2(-3.5, 6.0)], s);
            p.line_segment([c + vec2(-0.5, 3.0), c + vec2(-3.5, 6.0)], s);
            let small = egui::FontId::proportional(7.0);
            p.text(
                c + vec2(3.0, -3.5),
                egui::Align2::CENTER_CENTER,
                "a",
                small.clone(),
                color,
            );
            p.text(
                c + vec2(3.0, 3.0),
                egui::Align2::CENTER_CENTER,
                "z",
                small,
                color,
            );
            let _ = pos2;
        }
        Icon::Page => {
            p.rect_stroke(
                Rect::from_center_size(c, vec2(10.0, 13.0)),
                1.0,
                s,
                egui::StrokeKind::Inside,
            );
            for dy in [-2.0, 1.0, 4.0] {
                p.line_segment([c + vec2(-2.5, dy), c + vec2(2.5, dy)], s);
            }
        }
        Icon::Print => {
            p.rect_stroke(
                Rect::from_min_max(c + vec2(-6.0, -2.0), c + vec2(6.0, 4.0)),
                1.0,
                s,
                egui::StrokeKind::Inside,
            );
            p.rect_stroke(
                Rect::from_min_max(c + vec2(-3.5, -6.0), c + vec2(3.5, -2.0)),
                0.0,
                s,
                egui::StrokeKind::Inside,
            );
        }
        Icon::Share => {
            p.rect_stroke(
                Rect::from_min_max(c + vec2(-5.0, -1.0), c + vec2(5.0, 6.0)),
                0.0,
                s,
                egui::StrokeKind::Inside,
            );
            p.line_segment([c + vec2(0.0, -7.0), c + vec2(0.0, 3.0)], s);
            p.line_segment([c + vec2(-3.0, -4.0), c + vec2(0.0, -7.0)], s);
            p.line_segment([c + vec2(3.0, -4.0), c + vec2(0.0, -7.0)], s);
        }
    }
}

/// The layout bar's View As icons, 14 × 10 around `c`.
fn view_icon(p: &egui::Painter, c: egui::Pos2, v: View, color: Color32) {
    use egui::{Rect, Stroke, vec2};
    let r = Rect::from_center_size(c, vec2(14.0, 10.0));
    let s = Stroke::new(1.0, color);
    match v {
        View::Form => {
            p.rect_stroke(r, 0.0, s, egui::StrokeKind::Inside);
            p.hline(r.x_range(), r.top() + 4.5, s);
        }
        View::List => {
            for i in 0..5 {
                p.hline(r.x_range(), r.top() + 0.5 + 2.0 * i as f32, s);
            }
        }
        View::Table => {
            p.rect_stroke(r, 0.0, s, egui::StrokeKind::Inside);
            for i in 1..3 {
                p.hline(r.x_range(), r.top() + 0.5 + 3.0 * i as f32, s);
            }
            for i in 1..4 {
                p.vline(r.left() + 0.5 + 3.5 * i as f32, r.y_range(), s);
            }
        }
    }
}

/// The formatting bar's « Aa »: a capital and a small raised a.
fn aa_glyph(p: &egui::Painter, r: egui::Rect, color: Color32) {
    let c = r.center();
    p.text(
        c + egui::vec2(-2.5, 1.0),
        egui::Align2::CENTER_CENTER,
        "A",
        chrome::font(10.0),
        color,
    );
    p.text(
        c + egui::vec2(3.5, -1.5),
        egui::Align2::CENTER_CENTER,
        "a",
        chrome::font(8.0),
        color,
    );
}

/// A toolbar button: icon above, label below (FileMaker's look).
fn tool(ui: &mut egui::Ui, icon: Icon, label: &'static str, on: bool, labels: bool) -> bool {
    let text = tx(label);
    let font = egui::FontId::proportional(11.5);
    let width = ui
        .painter()
        .layout_no_wrap(text.to_string(), font.clone(), Color32::BLACK)
        .size()
        .x;
    let size = if labels {
        egui::vec2(width.max(28.0) + 8.0, 38.0)
    } else {
        egui::vec2(28.0, 28.0)
    };
    let sense = if on {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, r) = ui.allocate_exact_size(size, sense);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, on, text));
    let color = if !on {
        Color32::from_gray(175)
    } else if r.hovered() {
        Color32::from_rgb(0, 90, 180)
    } else {
        ui.visuals().text_color()
    };
    let c = egui::pos2(rect.center().x, rect.top() + 12.0);
    paint_icon(
        ui.painter(),
        if labels { c } else { rect.center() },
        icon,
        color,
    );
    if labels {
        let galley = ui.painter().layout_no_wrap(text.to_string(), font, color);
        ui.painter().galley(
            egui::pos2(
                rect.center().x - galley.size().x / 2.0,
                rect.bottom() - galley.size().y,
            ),
            galley,
            color,
        );
    }
    r.on_hover_text(text).clicked()
}

impl App {
    fn total(&self, t: u32) -> usize {
        self.doc
            .as_ref()
            .and_then(|d| d.db.table(t))
            .map_or(0, |x| x.records.len())
    }

    /// Goes to record `pos` of the found set (0-based), as the book does.
    pub fn go_to(&mut self, pos: usize) {
        let Some(t) = self.table() else { return };
        let n = self.found(t).len();
        let cur = self.current.get(&t).copied().unwrap_or(0);
        if n == 0 || pos == cur {
            return;
        }
        // The commit can sort the records again (FND-04 §2.8).
        let pos = pos.min(n - 1);
        let to = self.found(t)[pos];
        if !self.commit() {
            return;
        }
        let pos = self.found(t).iter().position(|r| *r == to).unwrap_or(pos);
        self.current.insert(t, pos);
        self.fire(event::RECORD_LOAD);
    }

    pub(crate) fn step_record(&mut self, forward: bool) {
        let Some(t) = self.table() else { return };
        let cur = self.current.get(&t).copied().unwrap_or(0);
        match (forward, self.mode()) {
            (_, Mode::Find) => {
                let n = self.requests.len().max(self.req + 1);
                if forward && self.req + 1 < n {
                    self.switch_request(self.req + 1);
                } else if !forward && self.req > 0 {
                    self.switch_request(self.req - 1);
                }
            }
            (_, Mode::Preview) => {
                if forward && self.page + 1 < self.pages {
                    self.page += 1;
                } else if !forward {
                    self.page = self.page.saturating_sub(1);
                }
            }
            // Next and previous of the record's place once committed.
            (true, _) if self.commit() => {
                let cur = self.current.get(&t).copied().unwrap_or(0);
                self.go_to(cur + 1);
            }
            (false, _) if cur > 0 && self.commit() => {
                let cur = self.current.get(&t).copied().unwrap_or(0);
                self.go_to(cur.saturating_sub(1));
            }
            _ => {}
        }
    }

    /// Status toolbar (58 pt and a line, VIS-01 §4): the record book, the
    /// counts, then the mode's buttons; Layout mode shows the designer's
    /// tools.
    pub fn status_toolbar(&mut self, ui: &mut egui::Ui) {
        let (band, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), chrome::TOOLBAR + 1.0),
            egui::Sense::hover(),
        );
        let o = band.min;
        let w = band.width();
        // Placed widgets move the cursor: they go in a child.
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(band));
        let name = if self.designer.is_some() {
            if crate::i18n::french() {
                "Barre d'outils de modèle"
            } else {
                "Layout toolbar"
            }
        } else {
            tx("Status toolbar")
        };
        chrome::region(
            ui,
            chrome::at(o, [0.0, 0.0, w, chrome::TOOLBAR + 1.0]),
            name,
        );
        ui.painter().rect_filled(band, 0.0, egui::Color32::WHITE);
        chrome::line(
            ui,
            chrome::at(o, [0.0, chrome::TOOLBAR, w, 1.0]),
            chrome::TOOLBAR_LINE,
        );
        // Layout mode: the tools, New Layout/Report; at the right Manage
        // and the inspector (APP-01 §2.2).
        if self.designer.is_some() {
            self.layout_toolbar(ui, o, w);
            return;
        }
        let Some(t) = self.table() else { return };
        let total = self.total(t);
        let found = self.found(t).len();
        let mode = self.mode();
        let (pos, count) = match mode {
            Mode::Find => (self.req, self.requests.len().max(self.req + 1)),
            Mode::Preview => (self.page, self.pages.max(1)),
            _ => (*self.current.get(&t).unwrap_or(&0), found),
        };
        self.record_book(ui, o, pos, count, found, total);
        let labels = !self.bar.no_labels;
        let hidden = self.bar.hidden.clone();
        // FileMaker's own places when nothing is customized.
        if mode == Mode::Browse && labels && hidden.is_empty() {
            self.browse_tools(ui, o, w, found, total);
        } else if mode == Mode::Find && labels {
            self.find_tools(ui, o, w, count);
        } else {
            let mut ui = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(chrome::at(o, [322.0, 9.0, w - 326.0, 46.0]))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            self.flow_tools(&mut ui, mode, count, found, total, labels, &hidden);
        }
        // A paused script's Continue / Cancel, and the unsaved mark.
        let mut ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(chrome::at(o, [900.0, 9.0, (w - 1100.0).max(160.0), 46.0]))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        if matches!(
            self.active.as_ref().map(|a| &a.wait),
            Some(script::Suspend::Pause(_))
        ) {
            let now = ui.input(|i| i.time);
            ui.colored_label(Color32::from_rgb(0, 90, 180), tr("Script paused"));
            if ui.button(tr("Continue")).clicked() {
                self.answer(script::Answer::Continue, now);
            }
            if ui.button(tr("Cancel")).clicked() {
                self.answer(script::Answer::Cancel, now);
            }
        }
        if self.dirty {
            ui.colored_label(Color32::from_rgb(180, 90, 0), tr("Unsaved changes"));
        }
    }

    /// The book (previous, next, record number over the slider), the
    /// found-set pie and the counts, at FileMaker's places.
    fn record_book(
        &mut self,
        ui: &mut egui::Ui,
        o: egui::Pos2,
        pos: usize,
        count: usize,
        found: usize,
        total: usize,
    ) {
        let mode = self.mode();
        let at = |r| chrome::at(o, r);
        // Find mode: the requests, no pie (VIS-09); Preview: the pages,
        // no pie (VIS-34).
        let find = mode == Mode::Find;
        let preview = mode == Mode::Preview;
        let k = |rec: &'static str, req: &'static str| {
            tx(match (find, preview) {
                (true, _) => req,
                (_, true) => match rec {
                    "Record navigation" => "Page navigation",
                    "Previous record" => "Previous page",
                    "Next record" => "Next page",
                    _ => "Page slider",
                },
                _ => rec,
            })
        };
        let width = if find || preview { 264.0 } else { 312.0 };
        chrome::region(
            ui,
            at([3.0, 9.0, width, 46.0]),
            k("Record navigation", "Request navigation"),
        );
        let book = |on| if on { chrome::BOOK } else { chrome::BOOK_OFF };
        let prev = pos > 0;
        if chrome::button(
            ui,
            at([6.0, 9.0, 30.0, 29.0]),
            k("Previous record", "Previous request"),
            prev,
            book(prev),
            |p, r, c| {
                chrome::chevron(p, r, false, c);
            },
        )
        .on_hover_text(tr("Previous"))
        .clicked()
        {
            self.step_record(false);
        }
        let next = pos + 1 < count;
        if chrome::button(
            ui,
            at([39.0, 9.0, 30.0, 29.0]),
            k("Next record", "Next request"),
            next,
            book(next),
            |p, r, c| {
                chrome::chevron(p, r, true, c);
            },
        )
        .on_hover_text(tr("Next"))
        .clicked()
        {
            self.step_record(true);
        }
        // Record number (Enter goes there) above the slider.
        let shown = if count == 0 { 0 } else { pos + 1 };
        let s = self.bar.goto.get_or_insert_with(|| shown.to_string());
        let rect = at([78.0, 9.0, 71.0, 16.0]);
        let r = ui.spacing_mut().interact_size.y;
        ui.spacing_mut().interact_size.y = rect.height();
        let edit = ui.put(
            rect,
            egui::TextEdit::singleline(s)
                .id_salt("bc_record_number")
                .frame(egui::Frame::NONE)
                .margin(egui::Margin {
                    left: 6,
                    right: 2,
                    top: 0,
                    bottom: 0,
                })
                .font(chrome::font(11.0))
                .align(egui::Align2::LEFT_CENTER)
                .min_size(rect.size())
                .desired_width(rect.width() - 8.0),
        );
        ui.spacing_mut().interact_size.y = r;
        let r = edit;
        crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
        if find || preview {
            let name = tx(if find {
                "Request number"
            } else {
                "Page number"
            });
            ui.ctx().accesskit_node_builder(r.id, |n| n.set_label(name));
        }
        ui.painter().rect_stroke(
            rect,
            0.0,
            egui::Stroke::new(1.0, chrome::BOX_BORDER),
            egui::StrokeKind::Inside,
        );
        chrome::line(
            ui,
            egui::Rect::from_min_max(rect.left_bottom() - egui::vec2(0.0, 1.0), rect.max),
            chrome::rgb(0xA0A0A0),
        );
        let r = r.on_hover_text(tx("Record number"));
        if r.lost_focus() {
            let n = s.trim().parse::<usize>().ok();
            self.bar.goto = None;
            if let Some(n) = n.filter(|n| *n >= 1 && ui.input(|i| i.key_pressed(egui::Key::Enter)))
            {
                match mode {
                    Mode::Find => self.switch_request((n - 1).min(count - 1)),
                    Mode::Preview => self.page = (n - 1).min(count - 1),
                    _ => self.go_to(n - 1),
                }
            }
        } else if !r.has_focus() {
            self.bar.goto = None;
        }
        // The slider: a grey track, the blue thumb at the record.
        let rect = at([75.0, 27.0, 78.0, 16.0]);
        let sense = if count > 1 {
            egui::Sense::click_and_drag()
        } else {
            egui::Sense::hover()
        };
        let r = ui.interact(rect, ui.scope_id().with("bc_record_slider"), sense);
        r.widget_info(|| {
            egui::WidgetInfo::labeled(
                egui::Role::Slider,
                count > 1,
                k("Record slider", "Request slider"),
            )
        });
        let track =
            egui::Rect::from_min_size(rect.min + egui::vec2(1.0, 6.0), egui::vec2(73.0, 3.0));
        ui.painter().rect_filled(track, 0.0, chrome::rgb(0xE6E6E6));
        let span = track.width() - 3.0;
        let frac = if count > 1 {
            pos as f32 / (count - 1) as f32
        } else {
            0.0
        };
        let thumb = egui::Rect::from_min_size(
            egui::pos2(track.left() + 4.0 + frac * (span - 4.0), rect.top() + 4.0),
            egui::vec2(3.0, 6.0),
        );
        ui.painter().rect_filled(thumb, 0.0, chrome::BLUE);
        if count > 1
            && (r.dragged() || r.clicked())
            && let Some(p) = r.interact_pointer_pos()
        {
            let f = ((p.x - track.left()) / span).clamp(0.0, 1.0);
            let v = (f * (count - 1) as f32).round() as usize;
            if v != pos {
                match mode {
                    Mode::Find => self.switch_request(v),
                    Mode::Preview => self.page = v,
                    _ => self.go_to(v),
                }
            }
        }
        // The pie: the found set's share of the table.
        let rect = at([158.0, 5.0, 32.0, 32.0]);
        let r = ui.interact(
            rect,
            ui.scope_id().with("bc_records_pie"),
            egui::Sense::hover(),
        );
        if find || preview {
            return self.request_counts(ui, o, count);
        }
        r.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Image, true, tx("Records pie chart"))
        });
        let pie = chrome::rgb(0xA0B8FF);
        let (c, rad) = (rect.center() + egui::vec2(0.0, 1.0), 10.0);
        if found < total && total > 0 {
            let n = 48;
            let end = found as f32 / total as f32 * std::f32::consts::TAU;
            let mut pts = vec![c];
            for i in 0..=n {
                let a = -std::f32::consts::FRAC_PI_2 + end * i as f32 / n as f32;
                pts.push(c + rad * egui::vec2(a.cos(), a.sin()));
            }
            ui.painter()
                .add(egui::Shape::convex_polygon(pts, pie, egui::Stroke::NONE));
            ui.painter()
                .circle_stroke(c, rad, egui::Stroke::new(1.0, pie));
        } else {
            ui.painter()
                .circle_stroke(c, rad, egui::Stroke::new(3.0, pie));
        }
        // Counts: found, total (Sorted / Unsorted), and the caption.
        let line = |ui: &egui::Ui, y: f32, w: f32, s: &str| {
            chrome::text(
                ui,
                chrome::at(o, [194.0, y, w, 15.0]),
                s,
                11.0,
                Color32::BLACK,
            );
        };
        let caption = |ui: &egui::Ui, s: &str| {
            // Not a label: the Records menu is the one "Records" for the
            // tests and screen readers: the caption is a value (VIS-01).
            let r = chrome::at(o, [194.0, 40.0, 191.0, 18.0]);
            let resp = ui.interact(
                r,
                ui.scope_id().with(("bc_caption", s)),
                egui::Sense::hover(),
            );
            resp.widget_info(|| {
                let mut info = egui::WidgetInfo::labeled(egui::Role::GenericContainer, true, s);
                info.label = None;
                info.current_text_value = Some(s.to_owned());
                info
            });
            crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 11.0);
            let at = o + egui::vec2(194.0, 47.0);
            chrome::label(
                ui.painter(),
                at,
                egui::Align2::LEFT_CENTER,
                s,
                11.0,
                Color32::BLACK,
            );
        };
        match mode {
            Mode::Find => {
                line(ui, 9.0, 108.0, &count.to_string());
                line(ui, 24.0, 108.0, tr("Total"));
                caption(ui, tx("Find Requests"));
            }
            _ => {
                let t = self.table().unwrap_or_default();
                let s = if self.sorted.get(&t).copied().unwrap_or(false) {
                    "Sorted"
                } else {
                    "Unsorted"
                };
                if found < total {
                    line(ui, 9.0, 108.0, &format!("{found} {}", tx("Found")));
                    line(
                        ui,
                        24.0,
                        108.0,
                        &format!("{total} {} ({})", tr("Total"), tr(s)),
                    );
                } else {
                    line(ui, 9.0, 108.0, &total.to_string());
                    line(ui, 24.0, 108.0, &format!("{} ({})", tr("Total"), tr(s)));
                }
                caption(ui, tx("Records"));
            }
        }
    }

    /// Find mode's counts at 158 pt (no pie): the requests, « Total », and
    /// the caption cut where the next button starts (VIS-09).
    fn request_counts(&self, ui: &egui::Ui, o: egui::Pos2, count: usize) {
        let preview = self.mode() == Mode::Preview;
        // "?" until the pages are counted (APP-01 §2.2, VIS-34): until the
        // last page is reached.
        // ponytail: back on an earlier page it says "?" again; keep a
        // counted flag if that matters.
        let counted = self.page > 0 && self.page + 1 >= self.pages;
        let n = if preview && !counted {
            "?".to_string()
        } else {
            count.to_string()
        };
        for (y, s) in [(9.0, n), (24.0, tr("Total").to_string())] {
            chrome::text(
                ui,
                chrome::at(o, [158.0, y, 108.0, 15.0]),
                &s,
                11.0,
                Color32::BLACK,
            );
        }
        let (s, cw) = if preview {
            (tx("Pages"), 191.0)
        } else {
            (tx("Find Requests"), 222.0)
        };
        let rect = chrome::at(o, [158.0, 40.0, cw, 18.0]);
        let r = ui.interact(
            rect,
            ui.scope_id().with("bc_requests_caption"),
            egui::Sense::hover(),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, s));
        crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
        let p = ui
            .painter()
            .with_clip_rect(rect.with_max_x(o.x + 272.0).intersect(ui.clip_rect()));
        chrome::label(
            &p,
            o + egui::vec2(158.0, 47.0),
            egui::Align2::LEFT_CENTER,
            s,
            11.0,
            Color32::BLACK,
        );
    }

    /// Find mode's buttons at FileMaker's places (VIS-09 §6): New and
    /// Delete Request, Perform and Cancel Find, Saved Finds at the right.
    fn find_tools(&mut self, ui: &mut egui::Ui, o: egui::Pos2, w: f32, count: usize) {
        for x in [490.0, w - 142.0] {
            chrome::line(ui, chrome::at(o, [x, 4.0, 1.0, 51.0]), chrome::SEPARATOR);
        }
        // Key, icon and its box, caption's left edge and width, enabled.
        let tools = [
            (
                "New Request",
                Some(Icon::FindNew),
                [309.0, 15.0, 17.0, 17.0],
                274.0,
                89.0,
                true,
            ),
            (
                "Delete Request",
                Some(Icon::FindDelete),
                [421.0, 18.0, 16.0, 14.0],
                374.0,
                109.0,
                count > 1,
            ),
            (
                "Perform Find",
                Some(Icon::Perform),
                [545.0, 15.0, 17.0, 18.0],
                500.0,
                110.0,
                true,
            ),
            (
                "Cancel Find",
                Some(Icon::Cancel),
                [669.0, 19.0, 8.0, 8.0],
                620.0,
                109.0,
                true,
            ),
            (
                "Saved Finds",
                None,
                [w - 80.0, 15.0, 20.0, 18.0],
                w - 132.0,
                125.0,
                true,
            ),
        ];
        for (key, icon, ib, cx, cw, on) in tools {
            let ir = chrome::at(o, ib);
            let left = ir.left().min(o.x + cx) - 3.0;
            let right = ir.right().max(o.x + cx + cw) + 3.0;
            let rect = egui::Rect::from_x_y_ranges(left..=right, (o.y + 9.0)..=(o.y + 55.0));
            let text = tx(key);
            let r = chrome::button(ui, rect, text, on, chrome::FLAT, |p, _, _| {
                let c = if on { chrome::ICON } else { chrome::ICON_OFF };
                match icon {
                    Some(i) => paint_icon(p, ir.center(), i, c),
                    None => star(p, ir.center(), c),
                }
                let ink = if on { Color32::BLACK } else { chrome::TEXT_OFF };
                chrome::label(
                    p,
                    o + egui::vec2(cx, 38.0),
                    egui::Align2::LEFT_TOP,
                    text,
                    11.0,
                    ink,
                );
            });
            crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
            let r = r.on_hover_text(text);
            if key == "Saved Finds" {
                egui::Popup::menu(&r).show(|ui| self.saved_finds_menu(ui));
                continue;
            }
            if !r.clicked() {
                continue;
            }
            match key {
                "New Request" => self.switch_request(count),
                "Delete Request" => self.delete_request(),
                "Perform Find" => self.perform_find(),
                _ => self.cancel_find(),
            }
        }
    }

    /// Browse mode's buttons at FileMaker's places (VIS-01 §4): icon above
    /// caption, the separators, Quick Find at the right.
    fn browse_tools(
        &mut self,
        ui: &mut egui::Ui,
        o: egui::Pos2,
        w: f32,
        found: usize,
        total: usize,
    ) {
        for x in [395.0, 686.0, 825.0] {
            chrome::line(ui, chrome::at(o, [x, 9.0, 1.0, 46.0]), chrome::SEPARATOR);
        }
        // Key, icon and its box, caption's left edge and width, enabled.
        let tools = [
            (
                "Show All",
                Icon::ShowAll,
                [346.0, 14.0, 16.0, 16.0],
                321.0,
                67.0,
                found < total,
            ),
            (
                "New Record",
                Icon::New,
                [457.0, 17.0, 13.0, 13.0],
                405.0,
                120.0,
                true,
            ),
            (
                "Delete Record",
                Icon::Delete,
                [601.0, 17.0, 13.0, 13.0],
                535.0,
                144.0,
                found > 0,
            ),
            (
                "Find",
                Icon::Find,
                [716.0, 15.0, 17.0, 17.0],
                696.0,
                58.0,
                true,
            ),
            (
                "Sort",
                Icon::Sort,
                [789.0, 17.0, 13.0, 13.0],
                784.0,
                23.0,
                found > 0,
            ),
            (
                "Share",
                Icon::Share,
                [851.0, 14.0, 11.0, 16.0],
                835.0,
                43.0,
                true,
            ),
        ];
        for (key, icon, ib, cx, cw, on) in tools {
            let ir = chrome::at(o, ib);
            let left = ir.left().min(o.x + cx) - 3.0;
            let right = ir.right().max(o.x + cx + cw) + 3.0;
            let rect = egui::Rect::from_x_y_ranges(left..=right, (o.y + 9.0)..=(o.y + 55.0));
            let text = tx(key);
            let r = chrome::button(ui, rect, text, on, chrome::FLAT, |p, _, _| {
                let c = if on { chrome::ICON } else { chrome::ICON_OFF };
                paint_icon(p, ir.center(), icon, c);
                let ink = if on { Color32::BLACK } else { chrome::TEXT_OFF };
                chrome::label(
                    p,
                    o + egui::vec2(cx, 38.0),
                    egui::Align2::LEFT_TOP,
                    text,
                    11.0,
                    ink,
                );
            });
            crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
            if !r.on_hover_text(text).clicked() {
                continue;
            }
            match key {
                "Show All" => self.show_all(),
                "New Record" => self.new_record(),
                "Delete Record" => self.confirm_delete(),
                "Find" => self.enter_find(),
                "Sort" => self.open_sort(false),
                _ => self.messages.push((
                    String::new(),
                    tx("Sharing a file needs FileMaker Server.").into(),
                )),
            }
        }
        // Saved and recent finds: FileMaker's ▾ beside Find.
        let rect = chrome::at(o, [757.0, 20.0, 14.0, 20.0]);
        let r = chrome::button(
            ui,
            rect,
            tx("Find options"),
            true,
            chrome::FLAT,
            |p, r, _| {
                chrome::arrow(p, r.center(), 7.0, chrome::rgb(0x282828));
            },
        );
        egui::Popup::menu(&r).show(|ui| self.saved_finds_menu(ui));
        // FND-07 §2.5: the box shows only on a layout with « Activer la
        // recherche rapide » on.
        if self.quick_find_enabled() {
            chrome::region(
                ui,
                chrome::at(o, [w - 194.0, 8.0, 191.0, 46.0]),
                tx("Quick Find"),
            );
            let glass = chrome::at(o, [w - 194.0, 18.0, 23.0, 20.0]);
            let look = chrome::Look {
                fill: Color32::WHITE,
                border: chrome::rgb(0x777777),
                ink: chrome::rgb(0x626262),
            };
            let g = chrome::button(
                ui,
                glass,
                tx("Quick Find magnifier"),
                true,
                look,
                |p, r, c| {
                    chrome::glass(
                        p,
                        egui::Rect::from_min_size(
                            r.min + egui::vec2(4.0, 3.0),
                            egui::vec2(13.0, 13.0),
                        ),
                        c,
                    );
                    chrome::arrow(p, r.min + egui::vec2(18.0, 13.0), 4.0, c);
                },
            );
            let rect = chrome::at(o, [w - 171.0, 18.0, 168.0, 20.0]);
            let r = ui.put(
                rect,
                egui::TextEdit::singleline(&mut self.bar.quick)
                    .id_salt("bc_quick_find")
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::symmetric(4, 2))
                    .font(chrome::font(11.0))
                    .min_size(rect.size())
                    .desired_width(rect.width() - 8.0),
            );
            crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
            let r = r.on_hover_text(tx("Quick Find"));
            ui.painter().rect_stroke(
                rect,
                0.0,
                egui::Stroke::new(1.0, chrome::BOX_BORDER),
                egui::StrokeKind::Inside,
            );
            // FND-08 §2.6: the magnifier opens the Quick Find history.
            egui::Popup::menu(&g).show(|ui| self.quick_history_menu(ui));
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                let q = self.bar.quick.clone();
                self.quick_find(&q);
            }
        }
    }

    /// The mode's buttons in a row: Find and Preview modes, and Browse
    /// mode once customized.
    #[allow(clippy::too_many_arguments)]
    fn flow_tools(
        &mut self,
        ui: &mut egui::Ui,
        mode: Mode,
        count: usize,
        found: usize,
        total: usize,
        labels: bool,
        hidden: &[&'static str],
    ) {
        ui.spacing_mut().item_spacing.x = 6.0;
        let shown = |k: &str| !hidden.contains(&k);
        match mode {
            Mode::Browse => {
                if shown("Show All") && tool(ui, Icon::ShowAll, "Show All", found < total, labels) {
                    self.show_all();
                }
                if shown("New Record") && tool(ui, Icon::New, "New Record", true, labels) {
                    self.new_record();
                }
                if shown("Delete Record")
                    && tool(ui, Icon::Delete, "Delete Record", found > 0, labels)
                {
                    self.confirm_delete();
                }
                ui.separator();
                if shown("Find") {
                    if tool(ui, Icon::Find, "Find", true, labels) {
                        self.enter_find();
                    }
                    ui.menu_button("▾", |ui| self.saved_finds_menu(ui));
                }
                if shown("Sort") && tool(ui, Icon::Sort, "Sort", found > 0, labels) {
                    self.open_sort(false);
                }
                ui.separator();
                if shown("Share") && tool(ui, Icon::Share, "Share", true, labels) {
                    self.messages.push((
                        String::new(),
                        tx("Sharing a file needs FileMaker Server.").into(),
                    ));
                }
                if self.quick_find_enabled() {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let r = ui.add(
                            egui::TextEdit::singleline(&mut self.bar.quick)
                                .hint_text(tx("Quick Find"))
                                .desired_width(180.0)
                                .id_salt("bc_quick_find"),
                        );
                        if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                            let q = self.bar.quick.clone();
                            self.quick_find(&q);
                        }
                        ui.menu_button("▾", |ui| self.quick_history_menu(ui));
                    });
                }
            }
            Mode::Find => {
                if tool(ui, Icon::FindNew, "New Request", true, labels) {
                    self.switch_request(count);
                }
                if tool(ui, Icon::FindDelete, "Delete Request", count > 1, labels) {
                    self.delete_request();
                }
                ui.separator();
                if tool(ui, Icon::Perform, "Perform Find", true, labels) {
                    self.perform_find();
                }
                if tool(ui, Icon::Cancel, "Cancel Find", true, labels) {
                    self.cancel_find();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    ui.menu_button(tx("Saved Finds"), |ui| self.saved_finds_menu(ui));
                });
            }
            // Save as Excel / PDF, Print, Print Setup (APP-01 §2.2).
            Mode::Preview => {
                let ctx = ui.ctx().clone();
                if tool(ui, Icon::Page, "Save as Excel", true, labels) {
                    self.save_records_as(&ctx, true);
                }
                if tool(ui, Icon::Page, "Save as PDF", true, labels) {
                    self.save_records_as(&ctx, false);
                }
                let print = self.doc.as_ref().is_some_and(|d| d.db.can_print());
                if tool(ui, Icon::Print, "Print", print, labels) {
                    self.print(&ctx, true);
                }
                if tool(ui, Icon::Print, "Print Setup", true, labels) {
                    self.open_page_setup();
                }
            }
            Mode::Layout => {}
        }
    }

    /// View › Customize Status Toolbar…: the buttons shown, their labels.
    pub fn customize_toolbar(&mut self, ctx: &egui::Context) {
        if !self.bar.customize {
            return;
        }
        use crate::chrome::rgb;
        use crate::wpf::{self, INK, W32_PX, at};
        let tab_id = egui::Id::NULL.with("bc_customize_tab");
        let mut tab = ctx.data(|d| d.get_temp::<usize>(tab_id)).unwrap_or(0);
        let mut close = false;
        // VIS-62: a Win32 property sheet, 405 × 317 px client area.
        let shut = wpf::dialog(
            ctx,
            "bc_customize_toolbar",
            tx("Customize"),
            [405.0, 317.0],
            |ui| {
                let o = wpf::origin(ui);
                let p = ui.painter().clone();
                let line = rgb(0xD9D9D9);
                let page = at(o, [7.0, 62.0, 393.0, 251.0]);
                p.rect_filled(page, 0.0, rgb(0xF9F9F9));
                p.rect_stroke(page, 0.0, (1.0, line), egui::StrokeKind::Inside);
                // The tabs: the selected one 2 px taller, open on the page.
                let mut x = 8.0;
                for (i, (name, w)) in [(tx("Toolbars"), 80.0), (tx("Commands"), 76.0)]
                    .into_iter()
                    .enumerate()
                {
                    let on = i == tab;
                    let r = if on {
                        at(o, [x, 40.0, w, 23.0])
                    } else {
                        at(o, [x, 42.0, w, 20.0])
                    };
                    p.rect_filled(r, 0.0, if on { rgb(0xF9F9F9) } else { wpf::BG });
                    p.rect_stroke(r, 0.0, (1.0, line), egui::StrokeKind::Inside);
                    if on {
                        p.hline(
                            r.x_range().shrink(1.0),
                            r.bottom() - 0.5,
                            (1.0, rgb(0xF9F9F9)),
                        );
                    }
                    let f = egui::FontId::proportional(W32_PX);
                    p.text(r.center(), egui::Align2::CENTER_CENTER, name, f, INK);
                    let r = r.with_max_y(r.max.y.min(o.y + 62.0));
                    wpf::w32_region(ui, r, name);
                    if ui
                        .interact(r, tab_id.with(i), egui::Sense::click())
                        .clicked()
                    {
                        tab = i;
                    }
                    x += w;
                }
                if tab == 0 {
                    let ink = INK;
                    wpf::shell_text(ui, at(o, [17.0, 71.0, 222.0, 13.0]), tx("Toolbars:"), ink);
                    wpf::list_box(ui, at(o, [17.0, 87.0, 225.0, 213.0]), rgb(0x828790));
                    // The one toolbar, ticked in blue, with the focus.
                    let row = at(o, [20.0, 89.0, 220.0, 17.0]);
                    let name = tx("Toolbar");
                    wpf::w32_region(ui, row, name);
                    let b = egui::Rect::from_min_size(
                        row.min + egui::vec2(2.0, 2.0),
                        egui::vec2(13.0, 13.0),
                    );
                    p.rect_filled(b, 2.0, rgb(0x0078D7));
                    p.line(
                        vec![
                            b.min + egui::vec2(3.0, 6.5),
                            b.min + egui::vec2(5.5, 9.0),
                            b.min + egui::vec2(10.0, 3.5),
                        ],
                        egui::Stroke::new(1.5, egui::Color32::WHITE),
                    );
                    let f = egui::FontId::proportional(W32_PX);
                    let t = p.text(
                        row.min + egui::vec2(19.0, 1.0),
                        egui::Align2::LEFT_TOP,
                        name,
                        f,
                        ink,
                    );
                    p.rect_stroke(
                        t.expand(1.0),
                        0.0,
                        (1.0, rgb(0x7A7A7A)),
                        egui::StrokeKind::Outside,
                    );
                    // ponytail: one toolbar, so these stay greyed.
                    for (y, k) in [
                        (87.0, "New Toolbar..."),
                        (117.0, "Rename..."),
                        (146.0, "Delete"),
                        (175.0, "Reset..."),
                    ] {
                        wpf::shell_button(ui, at(o, [248.0, y, 143.0, 23.0]), tx(k), false);
                    }
                } else {
                    // The buttons BaseCraft lets you hide, and their labels.
                    let mut y = 71.0;
                    let mut labels = !self.bar.no_labels;
                    let r = at(o, [17.0, y, 220.0, 17.0]);
                    if wpf::w32_check(ui, r, tx("Labels"), &mut labels, true).clicked() {
                        self.bar.no_labels = !labels;
                    }
                    for k in [
                        "Show All",
                        "New Record",
                        "Delete Record",
                        "Find",
                        "Sort",
                        "Share",
                    ] {
                        y += 22.0;
                        let mut on = !self.bar.hidden.contains(&k);
                        let r = at(o, [17.0, y, 220.0, 17.0]);
                        if wpf::w32_check(ui, r, tx(k), &mut on, true).clicked() {
                            self.bar.hidden.retain(|x| *x != k);
                            if !on {
                                self.bar.hidden.push(k);
                            }
                        }
                    }
                }
                close |=
                    wpf::shell_button(ui, at(o, [262.0, 319.0, 66.0, 23.0]), tx("Close"), true)
                        .clicked();
                // FileMaker leaves « Help » untranslated (VIS-62).
                wpf::shell_button(ui, at(o, [334.0, 319.0, 66.0, 23.0]), "Help", true);
            },
        );
        ctx.data_mut(|d| d.insert_temp(tab_id, tab));
        self.bar.customize &= !(shut || close);
    }

    /// Layout bar (24 pt and a line, VIS-01 §4): layout pop-up, View As,
    /// Preview, Edit Layout; in Find mode Include / Omit and Insert ›
    /// Operators. Layout mode's is dark (VIS-02).
    pub fn layout_bar(&mut self, ui: &mut egui::Ui) {
        let Some(doc) = &self.doc else {
            return;
        };
        let names: Vec<String> = doc.layouts.iter().map(|l| l.name.clone()).collect();
        let layout_mode = self.mode() == Mode::Layout;
        let find = self.mode() == Mode::Find;
        // Layout and Find modes' bars are dark (VIS-02, VIS-09).
        let dark = layout_mode || find;
        let (band, _) = ui.allocate_exact_size(
            egui::vec2(ui.available_width(), chrome::BAR + 1.0),
            egui::Sense::hover(),
        );
        let (o, w) = (band.min, band.width());
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(band));
        let at = |r| chrome::at(o, r);
        let (fill, ink) = if dark {
            (chrome::DARK_BAR, Color32::WHITE)
        } else {
            (chrome::BAR_FILL, Color32::BLACK)
        };
        chrome::region(ui, at([0.0, 0.0, w, chrome::BAR + 1.0]), tx("Layout bar"));
        ui.painter().rect_filled(band, 0.0, fill);
        chrome::line(ui, at([0.0, chrome::BAR, w, 1.0]), chrome::BAR_LINE);
        let button = if dark {
            chrome::DARK_BUTTON
        } else {
            chrome::BUTTON
        };
        chrome::text(ui, at([5.0, 6.0, 45.0, 16.0]), tr("Layout:"), 11.0, ink);
        // Layout Setup › "Include in layout menus" off: not listed.
        let items: Vec<(usize, &str, bool)> = names
            .iter()
            .enumerate()
            .filter(|(i, _)| {
                *i == self.layout || doc.layouts[*i].flags & fmp12::layouts::setup::HIDDEN == 0
            })
            .map(|(i, n)| (i, n.as_str(), i == self.layout))
            .collect();
        let current = names.get(self.layout).map_or("", |n| n.as_str());
        let picked = chrome::popup(
            ui,
            at([52.0, 4.0, 142.0, 18.0]),
            ("layout", tr("Layout:")),
            current,
            button,
            &items,
        );
        if layout_mode {
            self.layout_bar_buttons(ui, o, w);
            self.layout_mode_bar(ui, o, w, picked);
            return;
        }
        let mut chosen = picked;
        self.enforce_view();
        let views = self.views_allowed();
        chrome::text(ui, at([209.0, 6.0, 93.0, 16.0]), tr("View As:"), 11.0, ink);
        for (i, ((v, label), ok)) in [
            (View::Form, "Form View"),
            (View::List, "List View"),
            (View::Table, "Table View"),
        ]
        .into_iter()
        .zip(views)
        .enumerate()
        {
            let on = self.view == v;
            let look = if on {
                chrome::BUTTON_ON
            } else {
                chrome::BUTTON
            };
            let look = match (dark, on) {
                (true, true) => DARK_ON_VIEW,
                (true, false) => chrome::DARK_BUTTON,
                (false, _) => chrome::Look {
                    ink: if on {
                        Color32::WHITE
                    } else {
                        chrome::rgb(0x444444)
                    },
                    ..look
                },
            };
            let rect = at([304.0 + 26.0 * i as f32, 4.0, 26.0, 18.0]);
            let r = chrome::button(ui, rect, tx(label), ok, look, |p, r, c| {
                let c = if ok { c } else { chrome::ICON_OFF };
                view_icon(p, r.center(), v, c);
            });
            crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
            if r.on_hover_text(tx(label)).clicked() && self.view != v {
                self.view = v;
                self.fire(event::VIEW_CHANGE);
            }
        }
        let mut ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(at([397.0, 4.0, w - 397.0 - 150.0, 18.0]))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        if find {
            // VIS-09 §6: Include and Omit joined, Insert › Operators.
            chrome::text(
                &ui,
                at([418.0, 6.0, 156.0, 16.0]),
                tx("Matching records:"),
                11.0,
                ink,
            );
            for (omit, x, w, label) in [
                (false, 576.0, 75.0, tx("Include")),
                (true, 651.0, 76.0, tx("Omit request")),
            ] {
                let look = if self.omit == omit {
                    DARK_ON
                } else {
                    chrome::DARK_BUTTON
                };
                if chrome::text_button(&ui, at([x, 4.0, w, 18.0]), label, true, look).clicked() {
                    self.omit = omit;
                }
            }
            chrome::text(&ui, at([737.0, 6.0, 41.0, 16.0]), tx("Insert:"), 11.0, ink);
            let names: Vec<String> = OPERATORS
                .iter()
                .map(|(op, what)| format!("{op}   {}", tx(what)))
                .collect();
            let items: Vec<(usize, &str, bool)> = names
                .iter()
                .enumerate()
                .map(|(i, n)| (i, n.as_str(), false))
                .collect();
            let rect = at([780.0, 4.0, 87.0, 18.0]);
            let look = chrome::DARK_BUTTON;
            if let Some(i) = chrome::popup(
                &mut ui,
                rect,
                ("find_operators", tx("Find operators")),
                tx("Operators"),
                look,
                &items,
            ) {
                let ctx = ui.ctx().clone();
                self.insert_operator(&ctx, OPERATORS[i].0);
            }
        } else if self.mode() == Mode::Preview {
            // Preview: Exit Preview. Browse: Preview, and at the right the
            // formatting bar toggle and Edit Layout (APP-01 §2.2).
            if chrome::text_button(
                &ui,
                at([397.0, 4.0, 137.0, 18.0]),
                tr("Exit Preview"),
                true,
                chrome::BUTTON,
            )
            .clicked()
            {
                self.browse_mode();
            }
        } else {
            if chrome::text_button(
                &ui,
                at([397.0, 4.0, 98.0, 18.0]),
                tr("Preview"),
                true,
                chrome::BUTTON,
            )
            .clicked()
            {
                self.toggle_preview();
            }
            // ponytail: no formatting bar yet; the toggle stays greyed.
            let aa = chrome::Look {
                ink: chrome::rgb(0x272727),
                ..chrome::BUTTON
            };
            let r = chrome::button(
                &ui,
                at([w - 140.0, 4.0, 22.0, 18.0]),
                "Aa",
                false,
                aa,
                |p, r, _| {
                    aa_glyph(p, r, chrome::ICON_OFF);
                },
            );
            crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
            r.on_disabled_hover_text(tx("Formatting Bar"));
            if chrome::text_button(
                &ui,
                at([w - 108.0, 4.0, 103.0, 18.0]),
                // Table view says « Modifier... » (VIS-33).
                if self.view == View::Table {
                    tx("Edit...")
                } else {
                    tr("Edit Layout")
                },
                true,
                chrome::BUTTON,
            )
            .clicked()
            {
                chosen = None;
                self.enter_layout();
            }
        }
        if let Some(i) = chosen {
            self.go_to_layout(i);
        }
    }

    /// Layout mode's layout bar after the pop-up: Table, Theme, Exit Layout.
    fn layout_mode_bar(&mut self, ui: &mut egui::Ui, o: egui::Pos2, w: f32, picked: Option<usize>) {
        let Some(doc) = &self.doc else {
            return;
        };
        let at = |r| chrome::at(o, r);
        let mut then = picked
            .filter(|i| *i != self.layout)
            .map(design::Then::Switch);
        if let Some(l) = doc.layouts.get(self.layout) {
            let to = (l.table_occurrence & 0xFFF) as u32;
            let table = doc.db.occurrences.iter().find(|o| o.id == to);
            let theme = doc.db.themes.iter().find(|x| x.number == l.theme);
            chrome::text(
                ui,
                at([231.0, 6.0, 33.0, 16.0]),
                tx("Table:"),
                11.0,
                Color32::WHITE,
            );
            chrome::text(
                ui,
                at([266.0, 6.0, (w - 266.0 - 362.0).max(40.0), 16.0]),
                table.map_or("", |o| o.name.as_str()),
                11.0,
                Color32::WHITE,
            );
            chrome::text(
                ui,
                at([w - 362.0, 6.0, 142.0, 16.0]),
                &format!("{} {}", tx("Theme:"), theme.map_or("", |x| x.name.as_str())),
                11.0,
                Color32::WHITE,
            );
        }
        if chrome::text_button(
            ui,
            at([w - 108.0, 4.0, 103.0, 18.0]),
            tr("Exit Layout"),
            true,
            chrome::DARK_BUTTON,
        )
        .clicked()
        {
            then = Some(design::Then::Exit);
        }
        if let Some(t) = then {
            self.leave_layout(t);
        }
    }

    pub fn toggle_preview(&mut self) {
        if self.mode() == Mode::Preview {
            if !self.mode_exit() {
                return;
            }
            self.mode = Some(Mode::Browse);
            self.fire(event::MODE_ENTER);
        } else if self.mode() != Mode::Layout && self.commit() && self.mode_exit() {
            self.mode = Some(Mode::Preview);
            self.page = 0;
            self.fire(event::MODE_ENTER);
        }
    }

    /// View › Browse Mode.
    pub fn browse_mode(&mut self) {
        match self.mode() {
            Mode::Layout => self.leave_layout(design::Then::Exit),
            Mode::Browse => {}
            _ if !self.mode_exit() => {}
            _ => {
                self.mode = Some(Mode::Browse);
                self.fire(event::MODE_ENTER);
            }
        }
    }

    pub(crate) fn cancel_find(&mut self) {
        if !self.mode_exit() {
            return;
        }
        self.mode = Some(Mode::Browse);
        self.fire(event::MODE_ENTER);
    }

    /// Requests › Delete Request.
    pub fn delete_request(&mut self) {
        self.switch_request(self.req);
        if self.requests.len() <= 1 {
            self.requests = vec![(BTreeMap::new(), false)];
            (self.request, self.omit) = (BTreeMap::new(), false);
            self.mark_request();
            return;
        }
        self.requests.remove(self.req);
        self.req = self.req.min(self.requests.len() - 1);
        (self.request, self.omit) = self.requests[self.req].clone();
        self.mark_request();
    }

    /// Requests › Duplicate Request.
    pub(crate) fn duplicate_request(&mut self) {
        self.switch_request(self.req);
        let r = (self.request.clone(), self.omit);
        self.requests.insert(self.req + 1, r);
        self.switch_request(self.req + 1);
    }

    /// Perform Find, Constrain Found Set (`Some(false)`) or Extend Found
    /// Set (`Some(true)`). No match (401) or a refused criterion (400):
    /// FileMaker's alert, Find mode and the previous found set stay
    /// (FND-02 §2.1).
    /// Returns the found count when the find was performed.
    pub fn find_combined(&mut self, extend: Option<bool>) -> Option<usize> {
        let t = self.table()?;
        let before = self.found(t).clone();
        let reqs = self.requests_now();
        let d = self.doc.as_ref()?;
        let l = d.layouts.get(self.layout)?;
        let scope = match extend {
            None => engine::FindScope::New,
            Some(false) => engine::FindScope::Constrain(&before),
            Some(true) => engine::FindScope::Extend(&before),
        };
        let found = match engine::find_in(&d.db, (l.table_occurrence & 0xFFF) as u32, &reqs, scope)
        {
            Ok(f) => f,
            Err(engine::fmfind::FindError::NoRecords) => {
                let msg = tx(NO_RECORDS);
                self.messages.push((String::new(), msg.into()));
                return None;
            }
            Err(e) => {
                let msg = find_alert(&d.db, t, &e);
                self.messages.push((String::new(), msg));
                return None;
            }
        };
        if !self.mode_exit() {
            return None;
        }
        let n = found.len();
        self.found.insert(t, found);
        self.sorted.insert(t, false);
        self.current.insert(t, 0);
        self.mode = Some(Mode::Browse);
        self.fire(event::MODE_ENTER);
        self.fire(event::RECORD_LOAD);
        Some(n)
    }

    /// The requests of Find mode, the one being edited included.
    pub(crate) fn requests_now(&mut self) -> Vec<engine::Request> {
        self.switch_request(self.req);
        self.requests
            .iter()
            .map(|(c, omit)| engine::Request {
                criteria: c
                    .iter()
                    .filter(|(_, v)| !v.trim().is_empty())
                    .map(|(k, v)| (*k, v.clone()))
                    .collect(),
                omit: *omit,
            })
            .collect()
    }

    /// Quick Find (FND-07, `engine::quick_find` on fmfind): every word of
    /// `text` matches one of the layout's quick-find fields, over the
    /// whole table. Empty text (400) and no match (401) keep the found
    /// set; 401 shows the no-records alert.
    pub fn quick_find(&mut self, text: &str) {
        if !self.commit() {
            return;
        }
        // FND-08 §2.6: the history, not the recent finds of §2.2. An
        // identical text moves to the top (🔸, as the recent finds do).
        let q = text.trim();
        if !q.is_empty() {
            self.bar.quick_history.retain(|x| x != q);
            self.bar.quick_history.insert(0, q.to_string());
        }
        let Some(t) = self.table() else { return };
        let Some(d) = self.doc.as_ref() else { return };
        let Some(l) = d.layouts.get(self.layout) else {
            return;
        };
        let hits = match engine::quick_find(&d.db, l, text) {
            Ok(h) => h,
            Err(engine::fmfind::FindError::NoRecords) => {
                self.messages.push((String::new(), tx(NO_RECORDS).into()));
                return;
            }
            Err(_) => return,
        };
        self.found.insert(t, hits);
        self.sorted.insert(t, false);
        self.current.insert(t, 0);
        self.fire(event::RECORD_LOAD);
    }

    /// Insert › Operators: into the find field last edited.
    pub(crate) fn insert_operator(&mut self, ctx: &egui::Context, op: &str) {
        let Some(f) = last_focus(ctx) else { return };
        let Some(field) = f.find else { return };
        let s = self.request.entry(field).or_default();
        insert_at_cursor(ctx, f.id, s, op);
    }

    /// Shortcuts of the View menu and of Find mode.
    pub fn mode_keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers as M};
        if self.active.is_some() {
            return;
        }
        let key = |m: M, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        if key(M::COMMAND, Key::B) {
            self.browse_mode();
        } else if key(M::COMMAND, Key::F) {
            if self.mode() != Mode::Find {
                self.enter_find();
            }
        } else if key(M::COMMAND, Key::U) {
            if self.mode() != Mode::Preview {
                self.toggle_preview();
            }
        } else if key(M::COMMAND | M::ALT, Key::S) {
            self.win.toolbar = !self.win.toolbar;
        } else if self.mode() != Mode::Find && key(M::COMMAND, Key::S) {
            self.open_sort(false);
        } else if key(M::NONE, Key::F1) {
            // APP-15 §2.2: Help › BaseCraft Help.
            crate::script_ui::open_url(crate::app15::REPO);
        } else if key(M::NONE, Key::F3) {
            self.win.zoom = crate::browse::zoom_step(self.win.zoom, true);
        } else if key(M::SHIFT, Key::F3) {
            self.win.zoom = crate::browse::zoom_step(self.win.zoom, false);
        } else if key(M::COMMAND, Key::ArrowUp) {
            self.step_record(false);
        } else if key(M::COMMAND, Key::ArrowDown) {
            self.step_record(true);
        }
        if self.mode() == Mode::Find {
            if key(M::COMMAND, Key::N) {
                let n = self.requests.len().max(self.req + 1);
                self.switch_request(n);
            } else if key(M::COMMAND, Key::D) {
                self.duplicate_request();
            } else if key(M::COMMAND, Key::E) {
                self.delete_request();
            } else if key(M::NONE, Key::Enter) {
                self.perform_find();
            }
        }
        // List and Table views: the arrows move between records when no
        // field has the keyboard.
        let free = ctx.memory(|m| m.focused().is_none());
        if free && self.mode() == Mode::Browse && self.view != View::Form {
            if key(M::NONE, Key::ArrowUp) {
                self.step_record(false);
            } else if key(M::NONE, Key::ArrowDown) {
                self.step_record(true);
            }
        }
    }
}

/// FND-01 §2.8's alerts A and R.
pub(crate) const NO_RECORDS: &str = "No records match this find criteria.";
pub(crate) const EMPTY_REQUEST: &str =
    "The provided find criteria are not valid. Enter a valid request before continuing.";

/// A refused find's alert in the interface's language, the field named
/// (fmfind's own text is French, with the field's id).
fn find_alert(db: &engine::Database, table: u32, e: &engine::fmfind::FindError) -> String {
    use engine::fmfind::FindError as E;
    let name = |id: &str| {
        let (t, f) = match id.split_once("::") {
            Some((to, f)) => (to.parse().ok().and_then(|to| db.table_of(to)), f),
            None => (db.table(table), id),
        };
        f.parse()
            .ok()
            .and_then(|f| t?.field(f))
            .map_or_else(|| id.to_string(), |f| f.name.clone())
    };
    let (field, msg) = match e {
        E::EmptyRequest => (None, tx(EMPTY_REQUEST)),
        E::InvalidDate { field } => (
            Some(field),
            tx("The value in this field must be a valid date between the years 1 and 4000."),
        ),
        E::InvalidTime { field } => (
            Some(field),
            tx("The value in this field must be a valid time."),
        ),
        E::NonConforming { field } => (
            Some(field),
            tx("This field contains a nonconforming find criterion."),
        ),
        E::NoRecords => (None, tx(NO_RECORDS)),
        E::UnknownField(n) => return n.clone(),
    };
    match field {
        Some(f) => format!("\u{201C}{}\u{201D}: {msg}", name(f)),
        None => msg.to_string(),
    }
}
