//! Layout mode's panes as FileMaker 26 draws them on Windows (VIS-02):
//! the Objects pane at the left (Fields, Objects, Add-ons) and the
//! Inspector's tab icons and Position tab at the right, controls at the
//! measured places (points from the pane's top-left corner).

use super::kind;
use eframe::egui::{self, Align2, Color32, Pos2, Rect, Stroke};
use fmp12::layouts::anchor;

use super::{Align, Designer, Tab};
use crate::Doc;
use crate::chrome::{self, at, rgb};
use crate::i18n::{french, tr};

/// The Objects pane's width, its border included.
pub const OBJECTS_W: f32 = 285.0;
/// The Inspector's width, its border included.
pub const INSPECTOR_W: f32 = 273.0;

pub(crate) fn t(key: &'static str) -> &'static str {
    if !french() {
        return tr(key);
    }
    match key {
        "Accessibility Inspector" => "Inspecteur d'accessibilité",
        "A11y label" => "Etiquette",
        "A11y title" => "Titre",
        "A11y help" => "Aide",
        "Click to select..." => "Cliquer pour sélectionner...",
        "Fields" => "Rubriques",
        "Objects" => "Objets",
        "Add-ons" => "Extensions",
        "Search" => "Rechercher",
        "Clear search" => "Effacer la recherche",
        "Change view style" => "Changer style d'affichage",
        "Install add-on" => "Installer extension",
        "Help" => "Aide",
        "Click + to install an add-on in your custom app and drag it onto your layout." => {
            "Cliquez sur + pour installer une extension dans votre app personnalisée et la faire glisser dans votre modèle."
        }
        "Name" => "Nom",
        "Object name" => "Nom de l'objet",
        "Align Left Edges" => "Aligner à gauche",
        "Align Centers" => "Centrer horizontalement",
        "Align Right Edges" => "Aligner à droite",
        "Align Top Edges" => "Aligner en haut",
        "Align Middles" => "Centrer verticalement",
        "Align Bottom Edges" => "Aligner en bas",
        "Distribute Horizontally" => "Espacer horizontalement",
        "Distribute Vertically" => "Espacer verticalement",
        "Ungroup" => "Dissocier",
        "Group objects" => "Grouper",
        "Unlock" => "Déverrouiller",
        "Bring to Front" => "Premier plan",
        "Bring Forward" => "Avancer",
        "Send Backward" => "Reculer",
        "Send to Back" => "Arrière-plan",
        "Objects pane" => "Volet Objets",
        "Tooltip" => "Infobulle",
        "Size" => "Taille",
        "Autosizing" => "Dimensionnement automatique",
        "Arrange & Align" => "Organiser et aligner",
        "Sliding & visibility" => "Glissement et visibilité",
        // VIS-100.
        "Remove blank space by" => "Supprimer espace blanc par",
        "Object visibility" => "Visibilité de l'objet",
        "Slide up based on:" => "Glisser vers le haut en fonction de :",
        "All objects above" => "Tous les objets au-dessus",
        "Only objects directly above" => "Objets juste au-dessus uniquement",
        "Also resize enclosing part" => "Redimensionner également l'élément encadrant",
        "Show grid" => "Afficher la grille",
        "Major grid spacing:" => "Espacement grille principale :",
        "Minor steps:" => "Incréments grille secondaire :",
        "Align" => "Aligner",
        "Space" => "Espacer",
        "Resize" => "Redimensionner",
        "Group" => "Associer",
        "Arrange" => "Organiser",
        "Lock" => "Verrouiller",
        "Edit tooltip" => "Modifier l'infobulle",
        "Anchor top" => "Ancre haut",
        "Anchor left" => "Ancre gauche",
        "Anchor right" => "Ancre droite",
        "Anchor bottom" => "Ancre bas",
        "Theme:" => "Thème :",
        "Styles:" => "Styles :",
        "Theme menu" => "Menu du thème",
        // Appearance (VIS-28).
        "Style:" => "Style :",
        "Style menu" => "Menu du style",
        "Copy style" => "Copier le style",
        "Paste style" => "Coller le style",
        "Copy state" => "Copier l'état",
        "Paste state" => "Coller l'état",
        "Normal" => "Normal",
        "Graphic" => "Graphismes",
        "Fill" => "Fond",
        "Solid Color" => "Couleur unie",
        "Fill color swatch" => "Échantillon de couleur de fond",
        "Line" => "Ligne",
        "Solid" => "Continue",
        "Line style" => "Style de ligne",
        "Line width" => "Épaisseur de ligne",
        "Object part" => "Partie de l'objet",
        "Object state" => "État de l'objet",
        "Increase" => "Augmenter",
        "Decrease" => "Diminuer",
        "Layout area" => "Zone du modèle",
        "Field format" => "Format de la rubrique",
        "Table shown" => "Tableau affiché",
        "Icon position" => "Position de l'icône",
        "Date element" => "Élément de date",
        "Date separator" => "Séparateur de date",
        "Line color swatch" => "Échantillon de couleur de ligne",
        "All borders" => "Toutes les bordures",
        "Left border" => "Bordure gauche",
        "Top border" => "Bordure haute",
        "Right border" => "Bordure droite",
        "Bottom border" => "Bordure basse",
        "Inside borders" => "Bordures intérieures",
        "Corner radius:" => "Rayon d'angle :",
        "Corner radius" => "Rayon d'angle",
        "Top left corner" => "Coin haut gauche",
        "Top right corner" => "Coin haut droit",
        "Bottom left corner" => "Coin bas gauche",
        "Bottom right corner" => "Coin bas droit",
        "Advanced Graphic" => "Graphismes avancés",
        "Effects" => "Effets",
        "Outer shadow" => "Ombre externe",
        "Inner shadow" => "Ombre interne",
        "Pencil" => "Crayon",
        "Padding" => "Espacement",
        "Top" => "Haut",
        "Left" => "Gauche",
        "Right" => "Droite",
        "Bottom" => "Bas",
        // Data (VIS-29).
        "Field" => "Rubrique",
        "Behavior" => "Comportement",
        "Hide object when" => "Masquer objet quand",
        "Apply in Find mode" => "Appliquer en mode Recherche",
        "Field entry" => "Comportement d'entrée de rubrique",
        "In Browse mode" => "En mode Utilisation",
        "In Find mode" => "En mode Recherche",
        "Editable" => "Modifiable",
        "Calculation" => "Calcul",
        "Select entire contents on entry" => "Sélectionner tout le contenu à la saisie",
        "Go to next object using" => "Passer à l'objet suivant avec",
        "Tab" => "Tabulation",
        "Return" => "Retour",
        "Enter" => "Entrée",
        "Do not apply visual spell-checking" => {
            "Ne pas appliquer la vérification orthographique visuelle"
        }
        "Selectable only" => "Sélectionnable uniquement",
        "View only" => "Visualisable uniquement",
        "Defined by calculation" => "Défini par calcul",
        "Show vertical scroll bar" => "Afficher la barre de défilement vertical",
        "Show placeholder in Find mode" => "Afficher l'espace réservé en mode recherche",
        "Set input method" => "Définir une méthode de saisie",
        "Automatic" => "Automatique",
        "Touch keyboard type" => "Type de clavier tactile",
        "Default for data type" => "Type de données par défaut",
        "Data Formatting" => "Formatage des données",
        "Number format" => "Format Nombre",
        "Date format" => "Format Date",
        "Time format" => "Format Heure",
        "Image format" => "Format Image",
        "Format" => "Format",
        "As entered" => "Tel que saisi",
        "No options available" => "Aucune option disponible",
        k => tr(k),
    }
}

/// LAY-02 v1.13 §2.11: the English of `fmstore::layouts::INPUT_METHODS`
/// and `KEYBOARDS`, in list order (the French comes from the spec).
const IME_EN: [&str; 8] = [
    "Automatic",
    "Synchronize with field's language",
    "Latin",
    "Hiragana",
    "Full-width Katakana",
    "Full-width Alphanumeric",
    "Half-width Katakana",
    "Half-width Alphanumeric",
];
const KEYBOARD_EN: [&str; 8] = [
    "Default for data type",
    "ASCII",
    "URL",
    "Email",
    "Number Pad",
    "Decimal Pad",
    "Numbers and Punctuation",
    "Phone",
];

/// A *Comportement d'entrée de rubrique* choice in the UI's language.
fn entry_label(e: fmstore::layouts::FieldEntry) -> &'static str {
    use fmstore::layouts::FieldEntry as E;
    if french() {
        return e.label();
    }
    tr(match e {
        E::Editable => "Editable",
        E::Selectable => "Selectable only",
        E::ViewOnly => "View only",
        E::Calculated => "Defined by calculation",
    })
}

impl Designer {
    /// `f` on every selected field object of `ids`, one undo step.
    pub(super) fn each_field(
        &mut self,
        ids: &[u64],
        what: &'static str,
        f: impl Fn(&mut fmp12::layouts::LayoutObject),
    ) {
        self.touch(what);
        for x in (self.layout.objects.iter_mut())
            .filter(|x| ids.contains(&x.id) && x.kind == kind::FIELD)
        {
            f(x);
        }
    }
}

/// Text in the panes' 9 pt (Inspector) or 12 pt (Objects pane).
fn text(ui: &egui::Ui, r: Rect, s: &str, px: f32, align: Align2) -> egui::Response {
    let id = ui
        .scope_id()
        .with(("bc_pane_text", s, r.min.x as i32, r.min.y as i32));
    let resp = ui.interact(r, id, egui::Sense::hover());
    resp.widget_info(|| words(s));
    let pos = align.pos_in_rect(&r);
    ui.painter()
        .text(pos, align, s, chrome::font(px), Color32::BLACK);
    crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", px);
    resp
}

/// A caption's accessibility: its words as a value, so the controls'
/// names (and the menus') stay unique.
fn words(s: &str) -> egui::WidgetInfo {
    let mut info = egui::WidgetInfo::labeled(egui::Role::GenericContainer, true, s);
    info.label = None;
    info.current_text_value = Some(s.to_owned());
    info
}

/// A white box with a light border holding a one-line editor.
fn edit_box(
    ui: &mut egui::Ui,
    r: Rect,
    buf: &mut String,
    salt: impl std::hash::Hash + std::fmt::Debug,
) -> egui::Response {
    ui.painter().rect_filled(r, 0.0, Color32::WHITE);
    ui.painter().rect_stroke(
        r,
        0.0,
        Stroke::new(1.0, chrome::BOX_BORDER),
        egui::StrokeKind::Inside,
    );
    let keep = ui.spacing().interact_size.y;
    ui.spacing_mut().interact_size.y = r.height();
    let resp = ui.put(
        r,
        egui::TextEdit::singleline(buf)
            .id_salt(salt)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::symmetric(3, 0))
            .align(egui::Align2::LEFT_CENTER)
            .font(chrome::font(9.0))
            .text_color(Color32::BLACK)
            .min_size(r.size())
            .desired_width(r.width() - 6.0),
    );
    ui.spacing_mut().interact_size.y = keep;
    crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 9.0);
    resp
}

/// A section header: grey band, ▾ and the title (17 pt).
fn header(ui: &egui::Ui, r: Rect, title: &str) {
    let p = ui.painter();
    p.rect_filled(r, 0.0, rgb(0x979797));
    p.hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, rgb(0xCFCFCF)));
    chrome::arrow(
        p,
        r.left_center() + egui::vec2(6.0, 0.0),
        7.0,
        Color32::BLACK,
    );
    let id = ui.scope_id().with(("bc_header", title));
    let resp = ui.interact(r, id, egui::Sense::hover());
    resp.widget_info(|| words(title));
    crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 9.0);
    p.text(
        r.left_center() + egui::vec2(15.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        chrome::font(9.0),
        Color32::BLACK,
    );
}

/// The Inspector's small icon buttons (23 × 24): `icon` drawn in grey,
/// lighter when disabled.
fn icon_button(
    ui: &egui::Ui,
    r: Rect,
    label: &str,
    enabled: bool,
    icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> bool {
    icon_button_hint(ui, r, label, None, enabled, icon)
}

/// [`icon_button`] with `hint` shown on hover.
fn icon_button_hint(
    ui: &egui::Ui,
    r: Rect,
    label: &str,
    hint: Option<&str>,
    enabled: bool,
    icon: impl FnOnce(&egui::Painter, Rect, Color32),
) -> bool {
    let look = chrome::Look {
        fill: chrome::PANE,
        border: chrome::PANE,
        ink: if enabled {
            rgb(0x828282)
        } else {
            rgb(0xB6B6B6)
        },
    };
    let resp = chrome::button(ui, r, label, enabled, look, |p, r, c| icon(p, r, c));
    match hint {
        Some(h) => resp.on_hover_text(h).clicked(),
        None => resp.clicked(),
    }
}

/// The name of the `i`-th (from 0) unnamed button of Inspector group
/// `group`: in French « Redimensionner 1 », as VIS-02 names them (its
/// caption and rank); in English the button's own `name`.
fn ranked(group: &'static str, i: usize, name: &str) -> String {
    if crate::i18n::french() {
        format!("{} {}", t(group), i + 1)
    } else {
        name.to_owned()
    }
}

/// Bars for the align and arrange icons: `(x, y, w, h)` in a 23 × 24 box.
fn bars(p: &egui::Painter, r: Rect, rects: &[[f32; 4]], c: Color32) {
    for &[x, y, w, h] in rects {
        p.rect_filled(
            Rect::from_min_size(r.min + egui::vec2(x, y), egui::vec2(w, h)),
            0.0,
            c,
        );
    }
}

impl Designer {
    /// The Objects pane (VIS-02 §6): Fields, Objects and Add-ons tabs, the
    /// search box, the list, + and ? at the bottom.
    pub fn objects_pane(&mut self, ui: &mut egui::Ui, doc: &Doc) {
        let full = ui.max_rect();
        let o = full.min;
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(full));
        chrome::region(ui, full, t("Objects"));
        let p = ui.painter();
        p.rect_filled(full, 0.0, Color32::WHITE);
        p.vline(
            full.right() - 0.5,
            full.y_range(),
            Stroke::new(1.0, rgb(0xACACAC)),
        );
        for (i, (name, x, w)) in [
            ("Fields", 11.0, 73.0),
            ("Objects", 84.0, 54.0),
            ("Add-ons", 138.0, 75.0),
        ]
        .into_iter()
        .enumerate()
        {
            let r = at(o, [x, 2.0, w, 32.0]);
            let on = self.objects_tab == i as u8;
            let resp = chrome::button(ui, r, t(name), true, chrome::FLAT, |p, r, _| {
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    t(name),
                    chrome::font(12.0),
                    Color32::BLACK,
                );
                if on {
                    p.rect_filled(
                        Rect::from_min_size(
                            r.left_bottom() - egui::vec2(0.0, 2.0),
                            egui::vec2(r.width(), 2.0),
                        ),
                        0.0,
                        rgb(0x0078D7),
                    );
                }
            });
            crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 12.0);
            if resp.clicked() {
                self.objects_tab = i as u8;
            }
        }
        // Search box, its clear button; the view style button.
        let search = at(o, [21.0, 41.0, 215.0, 24.0]);
        chrome::region(ui, search, t("Search"));
        ui.painter().rect_stroke(
            search,
            0.0,
            Stroke::new(1.0, chrome::PANE),
            egui::StrokeKind::Inside,
        );
        chrome::glass(ui.painter(), at(o, [26.0, 46.0, 13.0, 13.0]), rgb(0x5B5B5B));
        let key = ui.scope_id().with("bc_objects_search");
        let mut q: String = ui.data(|d| d.get_temp(key)).unwrap_or_default();
        let hint = at(o, [43.0, 46.0, 173.0, 15.0]);
        let keep = ui.spacing().interact_size.y;
        ui.spacing_mut().interact_size.y = hint.height();
        let r = ui.put(
            hint,
            egui::TextEdit::singleline(&mut q)
                .id_salt("bc_objects_search")
                .frame(egui::Frame::NONE)
                .margin(egui::Margin::ZERO)
                .font(chrome::font(12.0))
                .min_size(hint.size())
                .desired_width(hint.width()),
        );
        ui.spacing_mut().interact_size.y = keep;
        if q.is_empty() {
            ui.painter().text(
                hint.left_center(),
                Align2::LEFT_CENTER,
                t("Search"),
                chrome::font(12.0),
                rgb(0x6D6D6D),
            );
        }
        let r = r.on_hover_text(t("Search"));
        crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 12.0);
        ui.data_mut(|d| d.insert_temp(key, q.clone()));
        if chrome::button(
            ui,
            at(o, [218.0, 47.0, 12.0, 12.0]),
            t("Clear search"),
            !q.is_empty(),
            chrome::FLAT,
            |_, _, _| {},
        )
        .clicked()
        {
            ui.data_mut(|d| d.insert_temp(key, String::new()));
        }
        chrome::button(
            ui,
            at(o, [246.0, 43.0, 20.0, 20.0]),
            t("Change view style"),
            true,
            chrome::FLAT,
            |p, r, _| {
                for i in 0..4 {
                    p.hline(
                        (r.left() + 1.0)..=(r.right() - 1.0),
                        r.top() + 4.5 + 4.0 * i as f32,
                        Stroke::new(1.5, rgb(0x4B4B4B)),
                    );
                }
            },
        );
        // The list, between two lines.
        let line = Stroke::new(1.0, rgb(0xDDDDDD));
        ui.painter()
            .hline(full.left() + 1.0..=full.right() - 1.0, o.y + 70.5, line);
        let bottom = full.bottom() - 38.0;
        ui.painter()
            .hline(full.left() + 1.0..=full.right() - 1.0, bottom + 0.5, line);
        let list = Rect::from_min_max(
            o + egui::vec2(1.0, 71.0),
            egui::pos2(full.right() - 1.0, bottom),
        );
        let needle = q.to_lowercase();
        let mut lui =
            ui.new_child(egui::UiBuilder::new().max_rect(list.shrink2(egui::vec2(8.0, 4.0))));
        match self.objects_tab {
            0 => {
                // The occurrence (the Specify Field list's), then its fields:
                // click, Ctrl-click, Shift-click select; a drag puts the
                // selected fields on the layout (`Designer::drop_fields`).
                let layout_to = (self.layout.table_occurrence & 0xFFF) as u32;
                let to = self.fields_to.unwrap_or(layout_to);
                let name = |id: u32| {
                    let n = doc
                        .db
                        .occurrences
                        .iter()
                        .find(|t| t.id == id)
                        .map_or(String::new(), |t| t.name.clone());
                    if id == layout_to {
                        format!("{} (“{n}”)", tr("Current Table"))
                    } else {
                        n
                    }
                };
                let mut pick = to;
                let r = egui::ComboBox::from_id_salt("bc_fields_to")
                    .width(lui.available_width() - 8.0)
                    .selected_text(name(to))
                    .show_ui(&mut lui, |ui| {
                        for t in &doc.db.occurrences {
                            ui.selectable_value(&mut pick, t.id, name(t.id));
                        }
                    });
                crate::chrome::named(r.response, t("Table shown"));
                if pick != to {
                    self.fields_to = Some(pick);
                    self.field_sel.clear();
                    self.field_anchor = None;
                }
                if let Some(tb) = doc.db.table_of(pick) {
                    let shown: Vec<(u32, &str)> = tb
                        .fields
                        .iter()
                        .filter(|f| f.name.to_lowercase().contains(&needle))
                        .map(|f| (f.id, f.name.as_str()))
                        .collect();
                    egui::ScrollArea::vertical()
                        .id_salt("bc_fields_list")
                        .show(&mut lui, |ui| {
                            for (id, n) in &shown {
                                let on = self.field_sel.contains(id);
                                let r = ui
                                    .add(
                                        egui::Button::selectable(
                                            on,
                                            egui::RichText::new(*n).size(12.0),
                                        )
                                        .sense(egui::Sense::click_and_drag()),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::Grab);
                                if r.clicked() || (r.drag_started() && !on) {
                                    let m = ui.input(|i| i.modifiers);
                                    self.pick_field(*id, &shown, m);
                                }
                                if r.drag_started() {
                                    let fields = shown
                                        .iter()
                                        .map(|f| f.0)
                                        .filter(|f| self.field_sel.contains(f))
                                        .collect();
                                    r.dnd_set_drag_payload(super::FieldDrag { to: pick, fields });
                                }
                            }
                        });
                }
            }
            1 => {
                egui::ScrollArea::vertical()
                    .id_salt("bc_objects_list")
                    .show(&mut lui, |ui| {
                        for x in self.layout.objects.iter().filter(|x| x.parent.is_none()) {
                            let name = if x.name.is_empty() {
                                kind_name(x.kind)
                            } else {
                                x.name.as_str()
                            };
                            if name.to_lowercase().contains(&needle) {
                                ui.label(egui::RichText::new(name).size(12.0));
                            }
                        }
                    });
            }
            _ => {
                let hint = t(
                    "Click + to install an add-on in your custom app and drag it onto your layout.",
                );
                let r = at(o, [23.0, 323.0, 240.0, 45.0]);
                let resp = ui.interact(
                    r,
                    ui.scope_id().with("bc_addons_hint"),
                    egui::Sense::hover(),
                );
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, hint));
                crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 12.0);
                let job = egui::text::LayoutJob {
                    halign: egui::Align::Center,
                    wrap: egui::text::TextWrapping::wrap_at_width(r.width()),
                    ..egui::text::LayoutJob::simple(
                        hint.into(),
                        chrome::font(12.0),
                        Color32::BLACK,
                        r.width(),
                    )
                };
                let g = ui.painter().layout_job(job);
                ui.painter()
                    .galley(egui::pos2(r.center().x, r.top()), g, Color32::BLACK);
            }
        }
        // + (install an add-on) and ? (help).
        let plus = chrome::Look {
            fill: rgb(0xDDDDDD),
            border: rgb(0x707070),
            ink: rgb(0x555555),
        };
        let install = chrome::button(
            ui,
            at(o, [21.0, full.height() - 28.0, 22.0, 22.0]),
            t("Install add-on"),
            true,
            plus,
            |p, r, c| {
                let s = Stroke::new(1.0, c);
                p.hline((r.center().x - 5.0)..=(r.center().x + 5.0), r.center().y, s);
                p.vline(r.center().x, (r.center().y - 5.0)..=(r.center().y + 5.0), s);
            },
        );
        // The add-ons chooser (VIS-69), opened by the app.
        self.open_addons |= install.clicked();
        chrome::button(
            ui,
            at(o, [246.0, full.height() - 27.0, 20.0, 20.0]),
            t("Help"),
            false,
            chrome::FLAT,
            |p, r, _| {
                let c = rgb(0x545755);
                p.circle_stroke(r.center(), 8.0, Stroke::new(1.0, c));
                p.text(
                    r.center(),
                    Align2::CENTER_CENTER,
                    "?",
                    chrome::font(11.0),
                    c,
                );
            },
        );
    }

    /// A click on field `id` of the Fields tab's list (`shown`, in
    /// order): alone; with Ctrl, added or taken off; with Shift, the
    /// fields from the last one clicked.
    fn pick_field(&mut self, id: u32, shown: &[(u32, &str)], m: egui::Modifiers) {
        let at = |f: u32| shown.iter().position(|x| x.0 == f);
        match (m.shift, m.command, self.field_anchor.and_then(at), at(id)) {
            (true, _, Some(a), Some(b)) => {
                self.field_sel = shown[a.min(b)..=a.max(b)].iter().map(|f| f.0).collect();
                return;
            }
            (_, true, ..) => {
                if !self.field_sel.remove(&id) {
                    self.field_sel.insert(id);
                }
            }
            _ => self.field_sel = std::collections::BTreeSet::from([id]),
        }
        self.field_anchor = Some(id);
    }

    /// APP-13 v1.1 §2.4: the floating windows of View › Inspectors, shown
    /// in Layout mode only (the caller's), open as the preferences say
    /// (kept by the application, not in the file). *Nouvel Inspecteur*:
    /// a second Inspector, its own tab, following the selection.
    /// *Inspecteur d'accessibilité*: *Etiquette*, *Titre*, *Aide*, greyed
    /// with nothing selected. 🔸 What its buttons open and where its
    /// values are stored are not specified: the boxes are read-only.
    /// ponytail: one New Inspector at most (several are 🔸).
    pub fn extra_inspectors(&mut self, ctx: &egui::Context, doc: &Doc) {
        use crate::prefs::{self, A11Y_INSPECTOR, NEW_INSPECTOR};
        let p = prefs::get();
        if p.flag(NEW_INSPECTOR) {
            let mut open = true;
            let title = tr("Inspector");
            crate::wpf::tool_window(
                ctx,
                "bc_new_inspector",
                title,
                [273.0, 923.0],
                &mut open,
                |ui| {
                    std::mem::swap(&mut self.tab, &mut self.extra_tab);
                    self.inspector_pane(ui, doc);
                    std::mem::swap(&mut self.tab, &mut self.extra_tab);
                },
            );
            if !open {
                prefs::set_flag(NEW_INSPECTOR, false);
            }
        }
        if p.flag(A11Y_INSPECTOR) {
            let mut open = true;
            let title = t("Accessibility Inspector");
            let on = !self.sel.is_empty();
            crate::wpf::tool_window(
                ctx,
                "bc_a11y_inspector",
                title,
                [243.0, 120.0],
                &mut open,
                |ui| {
                    accessibility_body(ui, on);
                },
            );
            if !open {
                prefs::set_flag(A11Y_INSPECTOR, false);
            }
        }
    }

    /// The Inspector: its four tab icons (38 × 34), then the tab.
    pub fn inspector_pane(&mut self, ui: &mut egui::Ui, doc: &Doc) {
        let full = ui.max_rect();
        let o = full.min;
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(full));
        chrome::region(ui, full, tr("Inspector"));
        ui.painter().rect_filled(full, 0.0, chrome::PANE);
        ui.painter().vline(
            full.left() + 0.5,
            full.y_range(),
            Stroke::new(1.0, rgb(0xA0A0A0)),
        );
        for (i, (tab, name)) in [
            (Tab::Position, "Position"),
            (Tab::Styles, "Styles"),
            (Tab::Appearance, "Appearance"),
            (Tab::Data, "Data"),
        ]
        .into_iter()
        .enumerate()
        {
            let r = at(o, [53.0 + 38.0 * i as f32, 0.0, 38.0, 34.0]);
            let on = self.tab == tab;
            let ink = if on { rgb(0x237FE1) } else { rgb(0x6A6A6A) };
            let resp = chrome::button(ui, r, t(name), true, chrome::FLAT, |p, r, _| {
                tab_icon(p, r.center() - egui::vec2(0.0, 1.0), i, ink);
                if on {
                    p.rect_filled(
                        Rect::from_min_size(
                            r.left_bottom() - egui::vec2(0.0, 2.0),
                            egui::vec2(r.width(), 2.0),
                        ),
                        0.0,
                        rgb(0x0078D7),
                    );
                }
            });
            if resp.on_hover_text(t(name)).clicked() {
                self.tab = tab;
            }
        }
        let body = Rect::from_min_max(o + egui::vec2(1.0, 34.0), full.max);
        let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(body));
        egui::ScrollArea::vertical()
            .id_salt("bc_inspector")
            .auto_shrink(false)
            .show(&mut ui, |ui| {
                let ids: Vec<u64> = (self.layout.objects.iter())
                    .filter(|o| self.sel.contains(&o.id))
                    .map(|o| o.id)
                    .collect();
                if self.tab == Tab::Position && !ids.is_empty() {
                    self.position_fm(ui, doc, &ids);
                } else if self.tab == Tab::Styles && ids.len() == 1 {
                    self.styles_fm(ui, doc, &ids);
                } else if self.tab == Tab::Appearance && !ids.is_empty() {
                    self.appearance_fm(ui, doc, &ids);
                } else if self.tab == Tab::Data
                    && let [id] = ids[..]
                    && self.object(id).is_some_and(|o| o.kind == kind::FIELD)
                {
                    self.data_fm(ui, doc, &ids);
                } else {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(8, 6))
                        .show(ui, |ui| self.inspector_body(ui, doc));
                }
            });
    }

    /// Inspector › Position as FileMaker lays it out: Name, Tooltip, the
    /// six boxes in points, the autosizing anchors, Arrange & Align, then
    /// Sliding & visibility.
    fn position_fm(&mut self, ui: &mut egui::Ui, doc: &Doc, ids: &[u64]) {
        let (o, w) = (
            ui.max_rect().min - egui::vec2(1.0, 34.0),
            ui.max_rect().width(),
        );
        // The fixed part, down to the fourth header (583 pt and the item
        // spacing), in a child: placed widgets move the cursor.
        let (fixed, _) = ui.allocate_exact_size(egui::vec2(w, 583.0), egui::Sense::hover());
        let outer = ui;
        let ui = &mut outer.new_child(egui::UiBuilder::new().max_rect(fixed));
        let id = ids[0];
        let Some(obj) = self.object(id).cloned() else {
            return;
        };
        let one = ids.len() == 1;
        header(ui, at(o, [1.0, 34.0, 256.0, 17.0]), tr("Position"));
        text(
            ui,
            at(o, [11.0, 65.0, 29.0, 12.0]),
            t("Name"),
            9.0,
            Align2::LEFT_CENTER,
        );
        let mut name = if one { obj.name.clone() } else { String::new() };
        let r = edit_box(
            ui,
            at(o, [55.0, 62.0, 195.0, 18.0]),
            &mut name,
            "bc_obj_name",
        );
        let r = chrome::named(r, t("Object name"));
        if r.on_hover_text(t("Object name")).changed() && one {
            self.touch("name");
            if let Some(x) = self.object_mut(id) {
                x.name = name;
            }
        }
        text(
            ui,
            at(o, [11.0, 87.0, 38.0, 12.0]),
            t("Tooltip"),
            9.0,
            Align2::LEFT_CENTER,
        );
        let tip = at(o, [55.0, 87.0, 168.0, 18.0]);
        chrome::region(ui, tip, t("Tooltip"));
        // Its calculation is shown in the Inspector's 9 px.
        let tip_id = ui.scope_id().with(("bc_region", t("Tooltip")));
        crate::fonts::note(ui.ctx(), tip_id, "Segoe UI", 9.0);
        ui.painter().rect_filled(tip, 0.0, Color32::WHITE);
        ui.painter().rect_stroke(
            tip,
            0.0,
            Stroke::new(1.0, chrome::BOX_BORDER),
            egui::StrokeKind::Inside,
        );
        if one {
            let mut tui =
                ui.new_child(egui::UiBuilder::new().max_rect(tip.shrink2(egui::vec2(2.0, 0.0))));
            tui.spacing_mut().interact_size.y = tip.height();
            tui.visuals_mut().extreme_bg_color = Color32::WHITE;
            tui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
            tui.style_mut().override_font_id = Some(chrome::font(9.0));
            self.calc_field(
                &mut tui,
                doc,
                id,
                "tooltip",
                |o| o.tooltip.as_ref(),
                |o, t| o.tooltip = t,
            );
        }
        let pencil = chrome::Look {
            fill: chrome::PANE,
            border: rgb(0xA0A0A0),
            ink: rgb(0x7F7F7F),
        };
        chrome::button(
            ui,
            at(o, [225.0, 87.0, 25.0, 18.0]),
            t("Tooltip"),
            false,
            pencil,
            |p, r, c| {
                let s = Stroke::new(1.5, c);
                p.line_segment(
                    [
                        r.center() + egui::vec2(-4.0, 5.0),
                        r.center() + egui::vec2(4.0, -5.0),
                    ],
                    s,
                );
            },
        );
        // Left, top, right, bottom, width, height (points).
        let abs = self.layout.absolute(&obj);
        let vals = [
            abs.left,
            abs.top,
            abs.right,
            abs.bottom,
            abs.right - abs.left,
            abs.bottom - abs.top,
        ];
        let names = ["Left", "Top", "Right", "Bottom", "Width", "Height"];
        let rows = [(117.0, "Position"), (155.0, ""), (198.0, "Size")];
        let mut set = None;
        for (row, (y, title)) in rows.into_iter().enumerate() {
            if !title.is_empty() {
                text(
                    ui,
                    at(o, [11.0, y + 3.0, 36.0, 12.0]),
                    t(title),
                    9.0,
                    Align2::LEFT_CENTER,
                );
            }
            for col in 0..2 {
                let i = row * 2 + col;
                let x = 55.0 + 96.0 * col as f32;
                let key = ui.scope_id().with(("bc_pos_box", i));
                let shown = format!("{}", (vals[i] * 10.0).round() / 10.0);
                let mut buf: String = ui
                    .data(|d| d.get_temp(key))
                    .unwrap_or_else(|| shown.clone());
                let r = edit_box(ui, at(o, [x, y, 55.0, 18.0]), &mut buf, ("bc_pos", i));
                let r = chrome::named(r, tr(names[i]));
                if r.has_focus() {
                    ui.data_mut(|d| d.insert_temp(key, buf.clone()));
                } else {
                    ui.data_mut(|d| d.remove::<String>(key));
                }
                if r.lost_focus()
                    && let Ok(v) = buf.trim().replace(',', ".").parse::<f64>()
                    && v != vals[i]
                {
                    set = Some((i, v));
                }
                text(
                    ui,
                    at(o, [x + 56.0, y + 3.0, 31.0, 12.0]),
                    "pt",
                    9.0,
                    Align2::LEFT_CENTER,
                );
                text(
                    ui,
                    at(o, [x, y + 19.0, 55.0, 12.0]),
                    tr(names[i]),
                    9.0,
                    Align2::CENTER_CENTER,
                );
            }
        }
        if let Some((i, v)) = set.filter(|_| !Self::locked(&obj)) {
            self.set_position(id, i, v);
        }
        header(ui, at(o, [1.0, 239.0, 256.0, 17.0]), t("Autosizing"));
        self.anchors(ui, o, ids, &obj);
        header(ui, at(o, [1.0, 384.0, 256.0, 17.0]), t("Arrange & Align"));
        self.arrange_buttons(ui, o, ids.len());
        // VIS-100: Sliding & visibility and Grid at FileMaker's places
        // (the New Inspector shows them; the main one scrolls to them).
        let ui = outer;
        let (rest, _) = ui.allocate_exact_size(egui::vec2(w, 340.0), egui::Sense::hover());
        let ui = &mut ui.new_child(egui::UiBuilder::new().max_rect(rest));
        let o = rest.min - egui::vec2(0.0, 620.0);
        header(
            ui,
            at(o, [1.0, 620.0, 256.0, 17.0]),
            t("Sliding & visibility"),
        );
        self.sliding_fm(ui, o, ids, &obj);
        header(ui, at(o, [1.0, 811.0, 256.0, 17.0]), tr("Grid"));
        let mut show = self.show_grid;
        check(
            ui,
            at(o, [10.0, 839.0, 81.0, 15.0]),
            t("Show grid"),
            &mut show,
        );
        self.show_grid = show;
        let mut snap = self.snap_grid;
        check(
            ui,
            at(o, [112.0, 839.0, 94.0, 15.0]),
            tr("Snap to grid"),
            &mut snap,
        );
        self.snap_grid = snap;
        // ponytail: BaseCraft's grid is fixed (12 pt, a major line every 6):
        // shown, not edited.
        let (major, minor) = (crate::design::GRID * 6.0, 6.0);
        for (y, label, v) in [
            (866.0, t("Major grid spacing:"), major),
            (890.0, t("Minor steps:"), minor),
        ] {
            text(
                ui,
                at(o, [10.0, y + 3.0, 121.0, 12.0]),
                label,
                9.0,
                Align2::LEFT_CENTER,
            );
            let mut shown = format!("{v}");
            ui.add_enabled_ui(false, |ui| {
                let r = at(o, [137.0, y, 38.0, 21.0]);
                chrome::named(edit_box(ui, r, &mut shown, ("bc_grid", label)), label);
            });
        }
        text(
            ui,
            at(o, [180.0, 870.0, 31.0, 12.0]),
            "pt",
            9.0,
            Align2::LEFT_CENTER,
        );
        if let [id] = ids {
            let (h, _) = ui.allocate_exact_size(egui::vec2(w, 300.0), egui::Sense::hover());
            let mut below =
                ui.new_child(egui::UiBuilder::new().max_rect(h.translate(egui::vec2(10.0, 0.0))));
            below.style_mut().override_font_id = Some(chrome::font(9.0));
            self.control_options(&mut below, doc, *id);
        }
    }

    /// Inspector › Styles as FileMaker lays it out (VIS-27): the theme's
    /// name, « Styles : » and Show All, then the list of the theme's
    /// styles for the object's type, 25 pt rows under a grey header.
    fn styles_fm(&mut self, ui: &mut egui::Ui, doc: &Doc, ids: &[u64]) {
        let (o, w) = (
            ui.max_rect().min - egui::vec2(1.0, 34.0),
            ui.max_rect().width(),
        );
        let Some(obj) = self.object(ids[0]).cloned() else {
            return;
        };
        let theme = doc.db.themes.iter().find(|t| t.number == self.layout.theme);
        let style = fmp12::theme::ObjectStyle::parse(&obj.style_raw);
        let ty = style.object_type;
        // Named styles of the object's type (shapes share type 54), by
        // name; those the layout deleted (LAY-04 v1.4 §2.9) left out.
        let deleted = self.deleted_styles();
        let mut names: Vec<(String, String, u32)> = theme
            .map(|t| {
                t.styles
                    .keys()
                    .filter(|(t2, n)| {
                        !n.is_empty()
                            && !deleted.contains(n)
                            && (*t2 == ty || matches!(ty, 50..=53) && *t2 == 54)
                    })
                    .map(|(t2, n)| {
                        let d = self.displays.get(n).cloned().unwrap_or_else(|| n.clone());
                        (d, n.clone(), *t2)
                    })
                    .collect()
            })
            .unwrap_or_default();
        names.sort();
        names.dedup_by(|a, b| (&a.0, &a.1) == (&b.0, &b.1));
        names.insert(0, (tr("Default").to_string(), String::new(), ty));
        let rows = names.len() as f32;
        let (_, _) = ui.allocate_exact_size(
            egui::vec2(w, 90.0 + 23.0 + 25.0 * rows.max(28.0) - 34.0),
            egui::Sense::hover(),
        );
        text(
            ui,
            at(o, [11.0, 40.0, 35.0, 12.0]),
            t("Theme:"),
            9.0,
            Align2::LEFT_CENTER,
        );
        // LAY-04 §2.5: a theme with unsaved changes is shown `Name*`.
        let name = theme.map_or("", |t| t.name.as_str());
        let star = if self.theme_dirty() { "*" } else { "" };
        text(
            ui,
            at(o, [51.0, 40.0, 165.0, 12.0]),
            &format!("{name}{star}"),
            9.0,
            Align2::LEFT_CENTER,
        );
        let menu = round_menu(ui, at(o, [226.0, 37.0, 16.0, 17.0]), t("Theme menu"));
        egui::Popup::menu(&menu).show(|ui| self.theme_menu(ui, name));
        text(
            ui,
            at(o, [11.0, 64.0, 35.0, 12.0]),
            t("Styles:"),
            9.0,
            Align2::LEFT_CENTER,
        );
        let key = ui.scope_id().with("bc_styles_all");
        let mut all: bool = ui.data(|d| d.get_temp(key)).unwrap_or(false);
        if check(
            ui,
            at(o, [175.0, 64.0, 69.0, 15.0]),
            tr("Show All"),
            &mut all,
        ) {
            ui.data_mut(|d| d.insert_temp(key, all));
        }
        // The list: a white box, its header naming the object's type.
        let list = at(o, [11.0, 90.0, 240.0, 25.0 * rows.max(28.0)]);
        let p = ui.painter();
        p.rect_filled(list, 0.0, Color32::WHITE);
        p.rect_stroke(
            list,
            0.0,
            Stroke::new(1.0, rgb(0x828790)),
            egui::StrokeKind::Inside,
        );
        let head = at(o, [13.0, 92.0, 232.0, 18.0]);
        p.rect_filled(head, 0.0, PANE_HEADER);
        p.hline(
            head.x_range(),
            head.bottom() + 0.5,
            Stroke::new(1.0, rgb(0xB4B4B4)),
        );
        let kind = type_name(obj.kind);
        let resp = ui.interact(
            head,
            ui.scope_id().with("bc_styles_head"),
            egui::Sense::hover(),
        );
        resp.widget_info(|| words(kind));
        crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 9.0);
        p.text(
            head.left_center() + egui::vec2(12.0, 0.0),
            Align2::LEFT_CENTER,
            kind,
            chrome::font(9.0),
            rgb(0x808080),
        );
        // LAY-04 v1.2 §2.7: any override, and (1, 1) properties beyond 613.
        let (own, local) = super::local_changes(&obj.style_raw);
        let mut pick = None;
        for (i, (shown, name, class)) in names.iter().enumerate() {
            let r = at(o, [13.0, 111.0 + 25.0 * i as f32, 232.0, 24.0]);
            let on = *name == style.name;
            let resp = ui.interact(
                r,
                ui.scope_id().with(("bc_style_row", i)),
                egui::Sense::click(),
            );
            resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::ListItem, true, on, shown));
            crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 9.0);
            let p = ui.painter();
            p.rect_filled(r, 0.0, if on { rgb(0x0078D7) } else { Color32::WHITE });
            p.hline(
                r.x_range(),
                r.bottom() + 0.5,
                Stroke::new(1.0, chrome::PANE),
            );
            p.text(
                r.left_center() + egui::vec2(12.0, 0.0),
                Align2::LEFT_CENTER,
                shown,
                chrome::font(9.0),
                if on { Color32::WHITE } else { Color32::BLACK },
            );
            // §2.9: the badge on the object's style and on the row under
            // the mouse; its menu acts on that row's style.
            let b = Rect::from_center_size(
                r.right_center() - egui::vec2(14.0, 0.0),
                egui::vec2(16.0, 16.0),
            );
            let badge = ui.interact(
                b,
                ui.scope_id().with(("bc_style_badge", i)),
                egui::Sense::click(),
            );
            let open = egui::Popup::is_id_open(ui.ctx(), egui::Popup::default_response_id(&badge));
            if on || open || resp.hovered() || badge.hovered() {
                // §2.7: red with local changes; it opens the style menu.
                let (fill, ink) = if on && local {
                    (rgb(0xE81123), Color32::WHITE)
                } else {
                    (rgb(0xFCFCFC), rgb(0x787878))
                };
                let p = ui.painter();
                p.circle_filled(b.center(), 7.5, fill);
                chrome::arrow(p, b.center() + egui::vec2(0.0, 1.0), 7.0, ink);
                badge.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, t("Style menu"))
                });
            }
            egui::Popup::menu(&badge)
                .show(|ui| self.style_menu(ui, ids, (name, *class), on, (local, own)));
            if resp.clicked() && !badge.clicked() {
                pick = Some(name.clone());
            }
        }
        if let Some(n) = pick {
            let d = self.displays.get(&n).cloned().unwrap_or_else(|| n.clone());
            // LAY-04 v1.2 §2.7: 5.2 and 5.4, the overrides removed.
            self.set_styles(ids, "style", |s| {
                fmstore::themes::without_local(&fmp12::theme::with_style_name(s, &n, &d))
            });
        }
    }

    /// The theme and style names, then the object part and state with
    /// their copy and paste buttons (VIS-28's top rows).
    fn theme_rows(&mut self, ui: &mut egui::Ui, doc: &Doc, ids: &[u64], o: Pos2) {
        let Some(obj) = self.object(ids[0]).cloned() else {
            return;
        };
        let theme = doc.db.themes.iter().find(|t| t.number == self.layout.theme);
        let style = fmp12::theme::ObjectStyle::parse(&obj.style_raw);
        let shown = if style.name.is_empty() {
            tr("Default").to_string()
        } else {
            (self.displays.get(&style.name).cloned()).unwrap_or_else(|| style.name.clone())
        };
        for (y, cw, cap, name, menu) in [
            (
                40.0,
                35.0,
                t("Theme:"),
                theme.map_or("", |t| t.name.as_str()),
                t("Theme menu"),
            ),
            (64.0, 33.0, t("Style:"), shown.as_str(), t("Style menu")),
        ] {
            text(
                ui,
                at(o, [11.0, y, cw, 12.0]),
                cap,
                9.0,
                Align2::LEFT_CENTER,
            );
            text(
                ui,
                at(o, [51.0, y, 165.0, 12.0]),
                name,
                9.0,
                Align2::LEFT_CENTER,
            );
            round_menu(ui, at(o, [226.0, y - 3.0, 16.0, 17.0]), menu);
        }
        let key = egui::Id::NULL.with("bc_copied_style");
        let copied: Option<Vec<u8>> = ui.data(|d| d.get_temp(key));
        // VIS-28 measures a straight apostrophe here (VIS-27's list header
        // a typographic one).
        let part = type_name(obj.kind).replace('\u{2019}', "'");
        let part = part.as_str();
        for (y, list, item, copy, paste) in [
            (
                90.0,
                ("bc_part", t("Object part")),
                part,
                t("Copy style"),
                t("Paste style"),
            ),
            (
                118.0,
                ("bc_state", t("Object state")),
                t("Normal"),
                t("Copy state"),
                t("Paste state"),
            ),
        ] {
            pane_combo(ui, at(o, [11.0, y, 188.0, 20.0]), list, item, &[(0, item)]);
            let pipette = |p: &egui::Painter, r: Rect, c: Color32| {
                let s = Stroke::new(1.5, c);
                p.line_segment(
                    [
                        r.center() + egui::vec2(-5.0, 5.0),
                        r.center() + egui::vec2(3.0, -3.0),
                    ],
                    s,
                );
                p.circle_filled(r.center() + egui::vec2(4.0, -4.0), 2.5, c);
            };
            let r = at(o, [204.0, y - 2.0, 21.0, 24.0]);
            if icon_button(ui, r, copy, true, pipette) {
                ui.data_mut(|d| d.insert_temp(key, obj.style_raw.clone()));
            }
            let r = at(o, [225.0, y - 2.0, 21.0, 24.0]);
            if icon_button(ui, r, paste, copied.is_some(), pipette)
                && let Some(s) = copied.clone()
            {
                self.set_styles(ids, "style", |_| s.clone());
            }
        }
    }

    /// Inspector › Data of one field as FileMaker lays it out (VIS-29):
    /// *Field* closed (open, BaseCraft's full data tab), *Behavior*, then
    /// *Data Formatting*; the placeholder, triggers and formats after.
    fn data_fm(&mut self, ui: &mut egui::Ui, doc: &Doc, ids: &[u64]) {
        let (o, w) = (
            ui.max_rect().min - egui::vec2(1.0, 34.0),
            ui.max_rect().width(),
        );
        let key = egui::Id::NULL.with("bc_data_field_open");
        let open: bool = ui.data(|d| d.get_temp(key)).unwrap_or(false);
        let (h, _) = ui.allocate_exact_size(egui::vec2(w, 17.0), egui::Sense::hover());
        let r = Rect::from_min_size(h.min, egui::vec2(256.0, 17.0));
        if fold_header(ui, r, t("Field"), open) {
            ui.data_mut(|d| d.insert_temp(key, !open));
        }
        if open {
            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(8, 6))
                .show(ui, |ui| self.data_tab(ui, doc, ids));
            return;
        }
        let Some(obj) = self.object(ids[0]).cloned() else {
            return;
        };
        let (fixed, _) = ui.allocate_exact_size(egui::vec2(w, 549.0), egui::Sense::hover());
        let outer = ui;
        let ui = &mut outer.new_child(egui::UiBuilder::new().max_rect(fixed));
        header(ui, at(o, [1.0, 51.0, 256.0, 17.0]), t("Behavior"));
        // Masquer objet quand: the calculation and Apply in Find mode.
        group(ui, at(o, [11.0, 79.0, 240.0, 65.0]), t("Hide object when"));
        let calc = at(o, [17.0, 95.0, 193.0, 18.0]);
        calc_box(ui, calc, t("Hide object when"), true);
        let mut cui =
            ui.new_child(egui::UiBuilder::new().max_rect(calc.shrink2(egui::vec2(2.0, 0.0))));
        cui.spacing_mut().interact_size.y = calc.height();
        cui.visuals_mut().extreme_bg_color = Color32::WHITE;
        cui.visuals_mut().widgets.inactive.bg_stroke = Stroke::NONE;
        cui.style_mut().override_font_id = Some(chrome::font(9.0));
        self.calc_field(
            &mut cui,
            doc,
            obj.id,
            "hide",
            |o| o.hide.as_ref(),
            |o, t| o.hide = t,
        );
        pencil(
            ui,
            at(o, [216.0, 95.0, 25.0, 18.0]),
            rgb(0x7F7F7F),
            0,
            false,
        );
        let mut find = obj.options & fmp12::layouts::HIDE_IN_FIND != 0;
        let r = at(o, [17.0, 119.0, 165.0, 15.0]);
        if check(ui, r, t("Apply in Find mode"), &mut find) {
            self.touch("hide_find");
            if let Some(x) = self.object_mut(obj.id) {
                x.options ^= fmp12::layouts::HIDE_IN_FIND;
            }
        }
        // LAY-02 v1.13 §2.11: Behavior, stored in field 8.1, 8.4 and 8.7
        // of every selected field object.
        use fmp12::layouts::field_flags as ff;
        use fmstore::layouts::{FieldEntry, INPUT_METHODS, KEYBOARDS};
        let flags = obj.field_flags;
        group(ui, at(o, [11.0, 151.0, 240.0, 107.0]), t("Field entry"));
        let entries: Vec<(FieldEntry, &str)> = FieldEntry::ALL
            .iter()
            .map(|&e| (e, entry_label(e)))
            .collect();
        for (y, name, salt, find) in [
            (166.0, t("In Browse mode"), "bc_entry_browse", false),
            (187.0, t("In Find mode"), "bc_entry_find", true),
        ] {
            text(
                ui,
                at(o, [17.0, y + 1.0, 100.0, 15.0]),
                name,
                9.0,
                Align2::LEFT_CENTER,
            );
            let cur = entry_label(FieldEntry::of(flags, find));
            if let Some(e) = pane_combo(
                ui,
                at(o, [107.0, y, 134.0, 20.0]),
                (salt, name),
                cur,
                &entries,
            ) {
                self.each_field(ids, "field_entry", |x| {
                    x.field_flags = e.store(x.field_flags, find);
                    // v1.19 §2.11.1: `CanEntryCalc` only with the option;
                    // v1.22 E10: in either mode, one calculation for both.
                    if !FieldEntry::calculated(x.field_flags) {
                        x.entry_calc = None;
                    }
                });
            }
        }
        // LAY-02 v1.19 §2.11: *Défini par calcul*'s calculation, set in
        // Specify Calculation; v1.21: Browse or Find mode's.
        let calc_on = FieldEntry::calculated(flags);
        let r = at(o, [17.0, 211.0, 193.0, 18.0]);
        calc_box(ui, r, t("Calculation"), calc_on);
        let cur = (obj.entry_calc.as_ref())
            .filter(|_| calc_on)
            .map(|c| super::objects::calc_shown(doc, c))
            .unwrap_or_default();
        ui.painter_at(r).text(
            r.left_center() + egui::vec2(3.0, 0.0),
            Align2::LEFT_CENTER,
            &cur,
            chrome::font(9.0),
            Color32::BLACK,
        );
        if pencil(
            ui,
            at(o, [216.0, 211.0, 25.0, 18.0]),
            rgb(0x838383),
            1,
            calc_on,
        ) {
            let to = (self.layout.table_occurrence & 0xFFF) as u32;
            self.extra.entry_calc = Some((ids.to_vec(), (cur, to, String::new())));
        }
        let bit_check = |s: &mut Self, ui: &egui::Ui, r: [f32; 4], label: &str, bit: u64| {
            let mut on = flags & bit != 0;
            if check(ui, at(o, r), label, &mut on) {
                s.each_field(ids, "field_behavior", |x| {
                    x.field_flags = if on {
                        x.field_flags | bit
                    } else {
                        x.field_flags & !bit
                    };
                });
            }
        };
        bit_check(
            self,
            ui,
            [17.0, 233.0, 240.0, 15.0],
            t("Select entire contents on entry"),
            ff::FO_SELECT_ALL,
        );
        group(
            ui,
            at(o, [11.0, 269.0, 240.0, 41.0]),
            t("Go to next object using"),
        );
        for (x, wd, name, bit) in [
            (17.0, 60.0, t("Tab"), ff::FO_NEXT_TAB),
            (107.0, 56.0, t("Return"), ff::FO_NEXT_RETURN),
            (185.0, 43.0, t("Enter"), ff::FO_NEXT_ENTER),
        ] {
            bit_check(self, ui, [x, 284.0, wd, 15.0], name, bit);
        }
        let mut qf = crate::layout_setup::in_quick_find(&obj);
        let r = at(o, [11.0, 317.0, 200.0, 15.0]);
        if check(
            ui,
            r,
            crate::layout_setup::t("Include field for Quick Find"),
            &mut qf,
        ) {
            self.touch("quickfind");
            for x in (self.layout.objects.iter_mut())
                .filter(|x| ids.contains(&x.id) && x.kind == kind::FIELD)
            {
                crate::layout_setup::set_quick_find(x, qf);
            }
        }
        bit_check(
            self,
            ui,
            [11.0, 340.0, 240.0, 15.0],
            t("Do not apply visual spell-checking"),
            ff::FO_NO_SPELL,
        );
        // Stored and shown only: no effect on Windows' desktop.
        group(ui, at(o, [11.0, 370.0, 240.0, 45.0]), t("Set input method"));
        let ime: Vec<(u64, &str)> = (INPUT_METHODS.iter().zip(IME_EN))
            .map(|(&(v, fr), en)| (v, if french() { fr } else { tr(en) }))
            .collect();
        let cur = obj.input_method.unwrap_or(0);
        let shown = ime.iter().find(|i| i.0 == cur).map_or("", |i| i.1);
        if let Some(v) = pane_combo(
            ui,
            at(o, [17.0, 383.0, 225.0, 20.0]),
            ("bc_ime", t("Set input method")),
            shown,
            &ime,
        ) {
            self.each_field(ids, "input_method", |x| x.input_method = Some(v));
        }
        group(
            ui,
            at(o, [11.0, 422.0, 240.0, 45.0]),
            t("Touch keyboard type"),
        );
        let kbs: Vec<(u64, &str)> = (KEYBOARDS.iter().zip(KEYBOARD_EN))
            .map(|(&(v, fr), en)| (v, if french() { fr } else { tr(en) }))
            .collect();
        let cur = obj.keyboard.unwrap_or(1);
        let shown = kbs.iter().find(|i| i.0 == cur).map_or("", |i| i.1);
        if let Some(v) = pane_combo(
            ui,
            at(o, [17.0, 437.0, 225.0, 20.0]),
            ("bc_kb", t("Touch keyboard type")),
            shown,
            &kbs,
        ) {
            self.each_field(ids, "keyboard", |x| x.keyboard = Some(v));
        }
        header(ui, at(o, [1.0, 473.0, 256.0, 17.0]), t("Data Formatting"));
        // The kinds of format; BaseCraft's format editor follows below
        // for the fields that take one.
        for (i, (x, name)) in [
            (80.0, t("Number format")),
            (106.0, t("Date format")),
            (132.0, t("Time format")),
            (159.0, t("Image format")),
        ]
        .into_iter()
        .enumerate()
        {
            let look = chrome::Look {
                fill: chrome::PANE,
                border: rgb(0xA0A0A0),
                ink: rgb(0x838383),
            };
            chrome::button(
                ui,
                at(o, [x, 502.0, 25.0, 24.0]),
                name,
                false,
                look,
                |p, r, c| {
                    let s = ["0.1", "12", "1:00", "▣"][i];
                    p.text(r.center(), Align2::CENTER_CENTER, s, chrome::font(8.0), c);
                },
            );
        }
        text(
            ui,
            at(o, [11.0, 541.0, 31.0, 15.0]),
            t("Format"),
            9.0,
            Align2::LEFT_CENTER,
        );
        let asis = t("As entered");
        ui.scope(|ui| {
            ui.disable();
            pane_combo(
                ui,
                at(o, [51.0, 538.0, 194.0, 20.0]),
                ("bc_format", t("Field format")),
                asis,
                &[(0, asis)],
            );
        });
        text(
            ui,
            at(o, [14.0, 568.0, 113.0, 15.0]),
            t("No options available"),
            9.0,
            Align2::LEFT_CENTER,
        );
        let ui = outer;
        egui::Frame::NONE
            .inner_margin(egui::Margin {
                left: 10,
                right: 8,
                top: 4,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.style_mut().override_font_id = Some(chrome::font(9.0));
                if crate::layout_setup::reset_quick_find_button(ui, &self.layout.objects) {
                    self.touch("quickfind_reset");
                    crate::layout_setup::reset_quick_find(&mut self.layout.objects);
                }
                self.data_extra(ui, doc, ids, false);
            });
    }

    /// Inspector › Appearance as FileMaker lays it out (VIS-28): Graphic
    /// (fill, line, corner radius), Advanced Graphic (effects, padding),
    /// then the text settings.
    fn appearance_fm(&mut self, ui: &mut egui::Ui, doc: &Doc, ids: &[u64]) {
        use fmp12::theme::{self as th, INNER_BORDER, NORMAL, PropsExt, SELF, prop};
        let (o, w) = (
            ui.max_rect().min - egui::vec2(1.0, 34.0),
            ui.max_rect().width(),
        );
        let (fixed, _) = ui.allocate_exact_size(egui::vec2(w, 680.0), egui::Sense::hover());
        let outer = ui;
        let ui = &mut outer.new_child(egui::UiBuilder::new().max_rect(fixed));
        let Some(obj) = self.object(ids[0]).cloned() else {
            return;
        };
        let theme = doc.db.themes.iter().find(|t| t.number == self.layout.theme);
        let style = th::ObjectStyle::parse(&obj.style_raw);
        let lk = crate::look::resolve(theme, &style);
        let props = theme
            .map(|t| t.resolve(&style, SELF, NORMAL))
            .unwrap_or_default();
        self.theme_rows(ui, doc, ids, o);
        header(ui, at(o, [1.0, 148.0, 256.0, 17.0]), t("Graphic"));
        // Fond: none or a solid colour, its swatch.
        group(ui, at(o, [11.0, 177.0, 240.0, 135.0]), t("Fill"));
        let fill = lk.background.filter(|c| c.a() > 0);
        let items = [(0, tr("None")), (1, t("Solid Color"))];
        let cur = items[usize::from(fill.is_some())].1;
        let set_fill = |ds: &mut Self, c: Color32| {
            let v = th::Value::Color(super::rgba(c));
            ds.set_prop(ids, "fill", prop::BACKGROUND_COLOR, Some(v));
        };
        match pane_combo(
            ui,
            at(o, [19.0, 192.0, 224.0, 20.0]),
            ("bc_fill", t("Fill")),
            cur,
            &items,
        ) {
            Some(0) if fill.is_some() => set_fill(self, Color32::TRANSPARENT),
            Some(1) if fill.is_none() => set_fill(self, Color32::WHITE),
            _ => {}
        }
        let mut c = fill.unwrap_or(Color32::TRANSPARENT);
        let r = at(o, [24.0, 222.0, 90.0, 83.0]);
        if swatch(ui, r, t("Fill color swatch"), &mut c) {
            set_fill(self, c);
        }
        // Ligne: style, width and colour on the chosen sides.
        group(ui, at(o, [11.0, 320.0, 240.0, 114.0]), t("Line"));
        let sides_key = ui.scope_id().with("bc_sides");
        let mut sides: u8 = ui.data(|d| d.get_temp(sides_key)).unwrap_or(15);
        let first = (0..4).find(|i| sides & (1 << i) != 0).unwrap_or(0);
        let (w0, c0) = lk.borders[first];
        let st0 = props
            .enum_value(prop::BORDER_STYLE + first as u32)
            .unwrap_or(1);
        let st = if w0 > 0.0 && st0 != 1 { st0 } else { 1 };
        let names = [
            (1, tr("None")),
            (5, t("Solid")),
            (4, tr("Dashed")),
            (3, tr("Dotted")),
            (6, tr("Double")),
        ];
        let label = names.iter().find(|n| n.0 == st).map_or("", |n| n.1);
        let mut line = None;
        if let Some(s) = pane_combo(
            ui,
            at(o, [19.0, 341.0, 129.0, 20.0]),
            ("bc_line", t("Line style")),
            label,
            &names,
        ) {
            line = Some((s, if s != 1 && w0 == 0.0 { 1.0 } else { w0 }, c0));
        }
        let widths: Vec<(u32, String)> = (0..=10).map(|i| (i, i.to_string())).collect();
        let witems: Vec<(u32, &str)> = widths.iter().map(|(i, s)| (*i, s.as_str())).collect();
        let shown = format!("{}", (w0 * 10.0).round() / 10.0);
        let r = at(o, [151.0, 341.0, 61.0, 20.0]);
        if let Some(v) = pane_combo(ui, r, ("bc_line_w", t("Line width")), &shown, &witems) {
            line = Some((if st == 1 && v > 0 { 5 } else { st }, v as f32, c0));
        }
        let mut lc = c0;
        let r = at(o, [216.0, 341.0, 33.0, 21.0]);
        if swatch(ui, r, t("Line color swatch"), &mut lc) {
            line = Some((st, w0, lc));
        }
        if let Some((s, wd, c)) = line {
            let (cv, wv, sv) = (
                th::Value::Color(super::rgba(c)),
                super::pt(f64::from(wd)),
                th::Value::Enum(s),
            );
            self.set_styles(ids, "border", |b| {
                let mut b = b.to_vec();
                for i in (0..4).filter(|i| sides & (1 << i) != 0) {
                    for (p, v) in [
                        (prop::BORDER_COLOR, &cv),
                        (prop::BORDER_STYLE, &sv),
                        (prop::BORDER_WIDTH, &wv),
                    ] {
                        b = th::with_local_prop(&b, SELF, NORMAL, p + i, Some(v));
                    }
                }
                b
            });
        }
        // The sides the line applies to: all, left, top, right, bottom
        // (bits top 1, right 2, bottom 4, left 8).
        for (x, name, bits) in [
            (19.0, t("All borders"), 15u8),
            (47.0, t("Left border"), 8),
            (70.0, t("Top border"), 1),
            (94.0, t("Right border"), 2),
            (115.0, t("Bottom border"), 4),
        ] {
            let on = if bits == 15 {
                sides == 15
            } else {
                sides != 15 && sides & bits != 0
            };
            let r = at(o, [x, 372.0, 23.0, 21.0]);
            if side_button(ui, r, name, true, on, bits) {
                sides = if bits == 15 || sides == 15 {
                    bits
                } else {
                    (sides ^ bits).max(1)
                };
                ui.data_mut(|d| d.insert_temp(sides_key, sides));
            }
        }
        // ponytail: inner borders (a portal's rows) are not edited here.
        side_button(
            ui,
            at(o, [144.0, 372.0, 23.0, 21.0]),
            t("Inside borders"),
            false,
            false,
            0,
        );
        // Corner radius on the chosen corners (props: top-right,
        // bottom-right, bottom-left, top-left).
        text(
            ui,
            at(o, [20.0, 404.0, 66.0, 12.0]),
            t("Corner radius:"),
            9.0,
            Align2::LEFT_CENTER,
        );
        // LAY-14 §2.2: a corner is off when its radius is 0 and another's
        // is not; the box shows the largest. Greyed on an ellipse.
        let most = lk.radii.iter().copied().fold(0.0f32, f32::max);
        let corners: u8 = (0..4)
            .filter(|&i| most == 0.0 || lk.radii[i] > 0.0)
            .fold(0, |c, i| c | 1 << i);
        let oval = obj.kind == 7;
        let mut set: Option<(u8, f64)> = None;
        ui.scope(|ui| {
            if oval {
                ui.disable();
            }
            if let Some(v) = spin(ui, o, [91.0, 399.0], t("Corner radius"), most as f64) {
                set = Some((corners, v));
            }
            for (x, y, name, bit) in [
                (159.0, 395.0, t("Top left corner"), 8u8),
                (177.0, 395.0, t("Top right corner"), 1),
                (159.0, 410.0, t("Bottom left corner"), 4),
                (177.0, 410.0, t("Bottom right corner"), 2),
            ] {
                let on = corners & bit != 0;
                if corner_button(ui, at(o, [x, y, 19.0, 16.0]), name, on, bit) {
                    // Off: that corner's radius 0 (G05); on: the others'.
                    set = Some((bit, if on { 0.0 } else { most as f64 }));
                }
            }
        });
        if let Some((bits, v)) = set {
            self.set_radius(ids, bits, v);
        }
        header(ui, at(o, [1.0, 444.0, 256.0, 17.0]), t("Advanced Graphic"));
        group(ui, at(o, [11.0, 473.0, 240.0, 72.0]), t("Effects"));
        // ponytail: BaseCraft draws no shadows; the boxes stay unticked.
        for (y, name) in [(496.0, t("Outer shadow")), (518.0, t("Inner shadow"))] {
            check(ui, at(o, [25.0, y, 78.0, 15.0]), name, &mut false);
            let pencil = chrome::Look {
                fill: chrome::PANE,
                border: rgb(0xA0A0A0),
                ink: rgb(0x838383),
            };
            let r = at(o, [112.0, y - 5.0, 23.0, 21.0]);
            ui.push_id(y as i32, |ui| {
                chrome::button(ui, r, t("Pencil"), false, pencil, |p, r, c| {
                    p.line_segment(
                        [
                            r.center() + egui::vec2(-4.0, 5.0),
                            r.center() + egui::vec2(4.0, -5.0),
                        ],
                        Stroke::new(1.5, c),
                    );
                });
            });
        }
        // Espacement: the padding, top, left, right and bottom.
        group(ui, at(o, [11.0, 551.0, 240.0, 147.0]), t("Padding"));
        for (i, x, y, name) in [
            (0u32, 100.0, 574.0, "Top"),
            (3, 42.0, 614.0, "Left"),
            (1, 156.0, 614.0, "Right"),
            (2, 100.0, 653.0, "Bottom"),
        ] {
            let v = lk.padding[i as usize] as f64;
            if let Some(v) = spin(ui, o, [x, y], t(name), v) {
                let pv = super::pt(v.max(0.0));
                self.set_styles(ids, "padding", |s| {
                    th::with_local_prop(s, INNER_BORDER, NORMAL, prop::PADDING + i, Some(&pv))
                });
            }
            if i != 2 {
                text(
                    ui,
                    at(o, [x, y + 24.0, 41.0, 12.0]),
                    t(name),
                    9.0,
                    Align2::CENTER_CENTER,
                );
            }
        }
        let ui = outer;
        let (h, _) = ui.allocate_exact_size(egui::vec2(w, 17.0), egui::Sense::hover());
        header(
            ui,
            Rect::from_min_size(h.min, egui::vec2(256.0, 17.0)),
            tr("Text"),
        );
        egui::Frame::NONE
            .inner_margin(egui::Margin {
                left: 10,
                right: 8,
                top: 4,
                bottom: 8,
            })
            .show(ui, |ui| {
                ui.style_mut().override_font_id = Some(chrome::font(9.0));
                self.appearance_text(ui, doc, ids);
            });
    }

    /// Box `i` (left, top, right, bottom, width, height) of object `id`
    /// set to `v` points.
    fn set_position(&mut self, id: u64, i: usize, v: f64) {
        let Some(obj) = self.object(id).cloned() else {
            return;
        };
        self.touch("position");
        let abs = self.layout.absolute(&obj);
        let mut b = abs.clone();
        match i {
            0 => {
                b.right += v - b.left;
                b.left = v;
            }
            1 => {
                b.bottom += v - b.top;
                b.top = v;
            }
            2 => b.right = v.max(b.left),
            3 => b.bottom = v.max(b.top),
            4 => b.right = b.left + v.max(0.0),
            _ => b.bottom = b.top + v.max(0.0),
        }
        let (dy, dx) = (abs.top - obj.bounds.top, abs.left - obj.bounds.left);
        if let Some(x) = self.object_mut(id) {
            x.bounds = fmp12::layouts::Bounds {
                top: b.top - dy,
                left: b.left - dx,
                bottom: b.bottom - dy,
                right: b.right - dx,
            };
        }
    }

    /// The autosizing diagram: an object in a frame, a lock on each side
    /// (anchored: a line and a closed lock; else a grey open lock).
    fn anchors(&mut self, ui: &egui::Ui, o: Pos2, ids: &[u64], obj: &fmp12::layouts::LayoutObject) {
        let p = ui.painter();
        let frame = at(o, [16.0, 272.0, 136.0, 97.0]);
        p.rect_filled(frame, 0.0, Color32::WHITE);
        p.rect_stroke(
            frame,
            0.0,
            Stroke::new(1.0, rgb(0x989898)),
            egui::StrokeKind::Inside,
        );
        let inner = at(o, [52.0, 309.0, 65.0, 23.0]);
        p.rect_stroke(
            inner,
            0.0,
            Stroke::new(1.0, rgb(0x424242)),
            egui::StrokeKind::Inside,
        );
        for (bit, r, name, vertical) in [
            (
                anchor::TOP,
                at(o, [76.0, 273.0, 17.0, 36.0]),
                "Anchor top",
                true,
            ),
            (
                anchor::LEFT,
                at(o, [17.0, 312.0, 35.0, 17.0]),
                "Anchor left",
                false,
            ),
            (
                anchor::RIGHT,
                at(o, [117.0, 312.0, 35.0, 17.0]),
                "Anchor right",
                false,
            ),
            (
                anchor::BOTTOM,
                at(o, [76.0, 332.0, 17.0, 36.0]),
                "Anchor bottom",
                true,
            ),
        ] {
            let on = obj.options & bit != 0;
            let resp = ui.interact(
                r,
                ui.scope_id().with(("bc_anchor", bit)),
                egui::Sense::click(),
            );
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, t(name))
            });
            let p = ui.painter();
            let c = r.center();
            if on {
                let s = Stroke::new(1.0, rgb(0x0E0E0E));
                if vertical {
                    p.vline(c.x, r.y_range(), s);
                } else {
                    p.hline(r.x_range(), c.y, s);
                }
                lock(p, c, true, rgb(0x0E0E0E));
            } else {
                lock(p, c, false, rgb(0xC0C0C0));
            }
            if resp.clicked() {
                self.touch("anchors");
                for x in self
                    .layout
                    .objects
                    .iter_mut()
                    .filter(|x| ids.contains(&x.id))
                {
                    x.options ^= bit;
                }
            }
        }
    }

    /// Align, Space, Resize, Group, Arrange and Lock: icon buttons in rows.
    fn arrange_buttons(&mut self, ui: &egui::Ui, o: Pos2, n: usize) {
        let label = |x: f32, y: f32, w: f32, s: &str| {
            text(ui, at(o, [x, y, w, 12.0]), s, 9.0, Align2::LEFT_CENTER);
        };
        label(10.0, 413.0, 31.0, t("Align"));
        label(155.0, 413.0, 40.0, t("Space"));
        let g = |x: f32, y: f32| at(o, [x, y, 23.0, 24.0]);
        let aligns = [
            (
                Align::Left,
                "Align Left Edges",
                [
                    [5.0, 5.0, 1.0, 14.0],
                    [7.0, 7.0, 10.0, 4.0],
                    [7.0, 13.0, 6.0, 4.0],
                ],
            ),
            (
                Align::HCenter,
                "Align Centers",
                [
                    [11.0, 5.0, 1.0, 14.0],
                    [6.0, 7.0, 11.0, 4.0],
                    [8.0, 13.0, 7.0, 4.0],
                ],
            ),
            (
                Align::Right,
                "Align Right Edges",
                [
                    [17.0, 5.0, 1.0, 14.0],
                    [6.0, 7.0, 10.0, 4.0],
                    [10.0, 13.0, 6.0, 4.0],
                ],
            ),
            (
                Align::Top,
                "Align Top Edges",
                [
                    [4.0, 5.0, 15.0, 1.0],
                    [6.0, 7.0, 4.0, 10.0],
                    [12.0, 7.0, 4.0, 6.0],
                ],
            ),
            (
                Align::VCenter,
                "Align Middles",
                [
                    [4.0, 11.0, 15.0, 1.0],
                    [6.0, 6.0, 4.0, 11.0],
                    [12.0, 8.0, 4.0, 7.0],
                ],
            ),
            (
                Align::Bottom,
                "Align Bottom Edges",
                [
                    [4.0, 18.0, 15.0, 1.0],
                    [6.0, 7.0, 4.0, 10.0],
                    [12.0, 11.0, 4.0, 6.0],
                ],
            ),
        ];
        for (i, (a, name, shape)) in aligns.into_iter().enumerate() {
            let x = [10.0, 32.0, 55.0, 82.0, 105.0, 127.0][i];
            if icon_button(ui, g(x, 428.0), t(name), n >= 2, |p, r, c| {
                bars(p, r, &shape, c)
            }) {
                self.align(a);
            }
        }
        for (i, name) in ["Distribute Horizontally", "Distribute Vertically"]
            .into_iter()
            .enumerate()
        {
            let shape = if i == 0 {
                [
                    [5.0, 7.0, 4.0, 10.0],
                    [14.0, 7.0, 4.0, 10.0],
                    [11.0, 5.0, 1.0, 14.0],
                ]
            } else {
                [
                    [6.0, 5.0, 11.0, 4.0],
                    [6.0, 14.0, 11.0, 4.0],
                    [4.0, 11.0, 15.0, 1.0],
                ]
            };
            if icon_button(
                ui,
                g(154.0 + 22.0 * i as f32, 428.0),
                t(name),
                n >= 3,
                |p, r, c| bars(p, r, &shape, c),
            ) {
                self.distribute(i == 0);
            }
        }
        label(10.0, 458.0, 85.0, t("Resize"));
        let resizes = [
            (false, true, false, "Resize to Smallest Width"),
            (true, true, false, "Resize to Largest Width"),
            (false, false, true, "Resize to Smallest Height"),
            (true, false, true, "Resize to Largest Height"),
            (false, true, true, "Resize to Smallest Width and Height"),
            (true, true, true, "Resize to Largest Width and Height"),
        ];
        for (i, (largest, wd, ht, name)) in resizes.into_iter().enumerate() {
            let x = [10.0, 32.0, 57.0, 80.0, 105.0, 127.0][i];
            let (bw, bh) = match (wd, ht, largest) {
                (true, false, l) => (if l { 15.0 } else { 9.0 }, 5.0),
                (false, true, l) => (5.0, if l { 15.0 } else { 9.0 }),
                (_, _, l) => {
                    if l {
                        (15.0, 12.0)
                    } else {
                        (9.0, 8.0)
                    }
                }
            };
            let label = ranked("Resize", i, tr(name));
            let hint = Some(tr(name));
            if icon_button_hint(ui, g(x, 473.0), &label, hint, n >= 2, |p, r, c| {
                bars(p, r, &[[4.0, 5.0, bw, bh], [4.0, 18.0, 15.0, 1.0]], c);
            }) {
                self.resize_to(largest, wd, ht);
            }
        }
        label(10.0, 512.0, 44.0, t("Group"));
        label(106.0, 512.0, 50.0, t("Arrange"));
        let grouped = self.group_selected();
        let groups: [(&str, bool, bool); 4] = [
            ("Group objects", n >= 2, true),
            ("Ungroup", grouped, false),
            ("Group 3", false, true),
            ("Group 4", false, false),
        ];
        for (i, (name, on, plus)) in groups.into_iter().enumerate() {
            let x = [10.0, 32.0, 55.0, 77.0][i];
            // The third and fourth have no command yet: named by rank.
            let label = if i >= 2 {
                ranked("Group", i, name)
            } else {
                t(name).to_owned()
            };
            let clicked = icon_button(ui, g(x, 527.0), &label, on, |p, r, c| {
                let s = Stroke::new(1.0, c);
                p.rect_stroke(
                    r.shrink2(egui::vec2(5.0, 6.0)),
                    0.0,
                    s,
                    egui::StrokeKind::Inside,
                );
                if plus {
                    p.rect_filled(
                        Rect::from_center_size(r.center(), egui::vec2(5.0, 5.0)),
                        0.0,
                        c,
                    );
                }
            });
            if clicked && i == 0 {
                self.group();
            } else if clicked && i == 1 {
                self.ungroup();
            }
        }
        let arrange = [
            ("Bring to Front", true, true),
            ("Bring Forward", true, false),
            ("Send Backward", false, false),
            ("Send to Back", false, true),
        ];
        for (i, (name, front, all)) in arrange.into_iter().enumerate() {
            let x = [105.0, 127.0, 150.0, 172.0][i];
            let label = ranked("Arrange", i, t(name));
            if icon_button_hint(ui, g(x, 527.0), &label, Some(t(name)), n >= 1, |p, r, c| {
                let back = Rect::from_min_size(r.min + egui::vec2(5.0, 6.0), egui::vec2(9.0, 8.0));
                let fore = back.translate(egui::vec2(4.0, 4.0));
                let (a, b) = if front { (back, fore) } else { (fore, back) };
                p.rect_stroke(a, 0.0, Stroke::new(1.0, c), egui::StrokeKind::Inside);
                p.rect_filled(b, 0.0, c);
            }) {
                self.arrange_z(front, all);
            }
        }
        label(10.0, 557.0, 63.0, t("Lock"));
        let locked = self
            .sel
            .iter()
            .any(|i| self.object(*i).is_some_and(Self::locked));
        if icon_button(ui, g(10.0, 572.0), t("Lock"), n >= 1, |p, r, c| {
            lock(p, r.center(), true, c)
        }) {
            self.set_locked(true);
        }
        if icon_button(ui, g(32.0, 572.0), t("Unlock"), locked, |p, r, c| {
            lock(p, r.center(), false, c)
        }) {
            self.set_locked(false);
        }
    }

    /// *Glissement et visibilité* at VIS-100's rectangles (`o`: the
    /// sheet's capture origin less the title bar): *Supprimer espace
    /// blanc par* (left, up, then all or only the objects directly above,
    /// and the enclosing part) and *Visibilité de l'objet*.
    fn sliding_fm(
        &mut self,
        ui: &mut egui::Ui,
        o: Pos2,
        ids: &[u64],
        obj: &fmp12::layouts::LayoutObject,
    ) {
        use fmp12::layouts::{self as ly, HIDE_WHEN_PRINTING, SLIDE_LEFT, SLIDE_UP};
        group(
            ui,
            at(o, [11.0, 649.0, 240.0, 107.0]),
            t("Remove blank space by"),
        );
        group(
            ui,
            at(o, [11.0, 760.0, 240.0, 39.0]),
            t("Object visibility"),
        );
        let up = obj.options & SLIDE_UP != 0;
        let mut set = None;
        let mut on = obj.options & SLIDE_LEFT != 0;
        if check(
            ui,
            at(o, [21.0, 666.0, 113.0, 15.0]),
            tr("Slide left"),
            &mut on,
        ) {
            set = Some((SLIDE_LEFT, on));
        }
        let mut on = up;
        if check(
            ui,
            at(o, [21.0, 682.0, 163.0, 15.0]),
            t("Slide up based on:"),
            &mut on,
        ) {
            set = Some((SLIDE_UP, on));
        }
        let direct = obj.options & ly::SLIDE_DIRECTLY_ABOVE != 0;
        if radio9(
            ui,
            at(o, [32.0, 699.0, 125.0, 15.0]),
            t("All objects above"),
            !direct,
            up,
        ) {
            set = Some((ly::SLIDE_DIRECTLY_ABOVE, false));
        }
        if radio9(
            ui,
            at(o, [32.0, 717.0, 175.0, 15.0]),
            t("Only objects directly above"),
            direct,
            up,
        ) {
            set = Some((ly::SLIDE_DIRECTLY_ABOVE, true));
        }
        let mut on = obj.options & ly::RESIZE_PART != 0;
        let r = at(o, [32.0, 735.0, 211.0, 15.0]);
        if ui
            .add_enabled_ui(up, |ui| {
                check(ui, r, t("Also resize enclosing part"), &mut on)
            })
            .inner
        {
            set = Some((ly::RESIZE_PART, on));
        }
        let mut on = obj.options & HIDE_WHEN_PRINTING != 0;
        if check(
            ui,
            at(o, [21.0, 777.0, 160.0, 15.0]),
            tr("Hide when printing"),
            &mut on,
        ) {
            set = Some((HIDE_WHEN_PRINTING, on));
        }
        if let Some((bit, on)) = set {
            self.touch("sliding");
            for x in self
                .layout
                .objects
                .iter_mut()
                .filter(|x| ids.contains(&x.id))
            {
                if on {
                    x.options |= bit;
                } else {
                    x.options &= !bit;
                }
            }
        }
    }
}

/// The header colour of the Inspector's lists.
const PANE_HEADER: Color32 = chrome::PANE;

/// An object's type as the Inspector's style list names it.
fn type_name(k: u64) -> &'static str {
    match (french(), k) {
        // VIS-27 measures a typographic apostrophe here.
        (true, kind::FIELD) => "Zone d\u{2019}édition",
        (false, kind::FIELD) => "Edit Box",
        _ => kind_name(k),
    }
}

/// The round ▾ menu button (16 × 17) named `name`.
fn round_menu(ui: &egui::Ui, r: Rect, name: &str) -> egui::Response {
    let resp = ui.interact(
        r,
        ui.scope_id().with(("bc_round_menu", name)),
        egui::Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    let p = ui.painter();
    p.circle(
        r.center(),
        7.5,
        rgb(0xFCFCFC),
        Stroke::new(1.0, rgb(0xC8C8C8)),
    );
    chrome::arrow(p, r.center() + egui::vec2(0.0, 1.0), 7.0, rgb(0x787878));
    resp
}

/// A 9 pt check box over `r`: its 13 pt box, then the caption; whether
/// it was toggled.
fn check(ui: &egui::Ui, r: Rect, label: &str, on: &mut bool) -> bool {
    let resp = ui.interact(
        r,
        ui.scope_id().with(("bc_check", label)),
        egui::Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, label));
    crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 9.0);
    let b = Rect::from_min_size(
        egui::pos2(r.left(), (r.center().y - 6.5).floor()),
        egui::vec2(13.0, 13.0),
    );
    let p = ui.painter();
    if *on {
        p.rect_filled(b, 2.0, rgb(0x005FB8));
        p.line(
            vec![
                b.min + egui::vec2(3.0, 6.5),
                b.min + egui::vec2(5.5, 9.0),
                b.min + egui::vec2(10.0, 4.0),
            ],
            Stroke::new(1.3, Color32::WHITE),
        );
    } else {
        p.rect_filled(b, 2.0, Color32::WHITE);
        p.rect_stroke(
            b,
            2.0,
            Stroke::new(1.0, rgb(0x5D5D5D)),
            egui::StrokeKind::Inside,
        );
    }
    p.text(
        egui::pos2(r.left() + 17.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        chrome::font(9.0),
        Color32::BLACK,
    );
    if resp.clicked() {
        *on = !*on;
    }
    resp.clicked()
}

/// A 9 pt radio button over `r`: its 13 pt circle, then the caption;
/// whether it was clicked (`enabled`).
fn radio9(ui: &egui::Ui, r: Rect, label: &str, on: bool, enabled: bool) -> bool {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let resp = ui.interact(r, ui.scope_id().with(("bc_radio", label)), sense);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, on, label));
    crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 9.0);
    let ink = if enabled {
        Color32::BLACK
    } else {
        rgb(0xA0A0A0)
    };
    let c = egui::pos2(r.left() + 6.5, r.center().y);
    let p = ui.painter();
    p.circle(c, 6.0, Color32::WHITE, Stroke::new(1.0, ink));
    if on {
        p.circle_filled(c, 3.0, ink);
    }
    p.text(
        egui::pos2(r.left() + 17.0, r.center().y),
        Align2::LEFT_CENTER,
        label,
        chrome::font(9.0),
        ink,
    );
    resp.clicked()
}

/// The Inspector's drop-down over `r` (#FDFDFD, #D2D2D2 border, 9 pt)
/// named `name`, showing `current`; the value picked, if any.
fn pane_combo<T: Copy>(
    ui: &mut egui::Ui,
    r: Rect,
    (id, name): (&str, &str),
    current: &str,
    items: &[(T, &str)],
) -> Option<T> {
    ui.painter().rect_filled(r, 0.0, rgb(0xFDFDFD));
    let mut child = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(r)
            .layout(egui::Layout::left_to_right(egui::Align::Center)),
    );
    {
        let st = child.style_mut();
        st.spacing.interact_size.y = r.height();
        st.spacing.button_padding = egui::vec2(4.0, 0.0);
        st.override_font_id = Some(chrome::font(9.0));
        let w = &mut st.visuals.widgets;
        for v in [&mut w.inactive, &mut w.hovered, &mut w.active, &mut w.open] {
            v.bg_fill = Color32::TRANSPARENT;
            v.weak_bg_fill = Color32::TRANSPARENT;
            v.bg_stroke = Stroke::new(1.0, rgb(0xD2D2D2));
            v.fg_stroke.color = Color32::BLACK;
            v.corner_radius = egui::CornerRadius::ZERO;
            v.expansion = 0.0;
        }
    }
    let mut picked = None;
    let resp = egui::ComboBox::from_id_salt(id)
        .width(r.width())
        .truncate()
        .height(300.0)
        .icon(|ui, r, _, _| chrome::arrow(ui.painter(), r.center(), 7.0, rgb(0x606060)))
        .selected_text(current)
        .show_ui(&mut child, |ui| {
            for &(v, item) in items {
                if ui.selectable_label(item == current, item).clicked() {
                    picked = Some(v);
                }
            }
        });
    crate::fonts::note(ui.ctx(), resp.response.id, "Segoe UI", 9.0);
    chrome::named(resp.response, name);
    picked
}

/// A group frame over `r` named `title`: a thin #DCDCDC border from the
/// title's middle, the 9 pt title on it.
fn group(ui: &egui::Ui, r: Rect, title: &str) {
    let resp = ui.interact(
        r,
        ui.scope_id().with(("bc_group", title)),
        egui::Sense::hover(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, title));
    crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 9.0);
    let p = ui.painter();
    let frame = Rect::from_min_max(r.min + egui::vec2(0.0, 6.0), r.max);
    p.rect_stroke(
        frame,
        2.0,
        Stroke::new(1.0, rgb(0xDCDCDC)),
        egui::StrokeKind::Inside,
    );
    let g = p.layout_no_wrap(title.to_owned(), chrome::font(9.0), Color32::BLACK);
    let at = r.min + egui::vec2(8.0, 0.0);
    p.rect_filled(
        Rect::from_min_size(at - egui::vec2(2.0, 0.0), g.size() + egui::vec2(4.0, 0.0)),
        0.0,
        chrome::PANE,
    );
    p.galley(at, g, Color32::BLACK);
}

/// A colour swatch with a ▼ over `r` named `name`: egui's colour picker
/// on a click. Whether `c` changed.
fn swatch(ui: &mut egui::Ui, r: Rect, name: &str, c: &mut Color32) -> bool {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
    child.spacing_mut().interact_size = r.size();
    let resp = child.color_edit_button_srgba(c);
    let resp = chrome::named(resp, name);
    let p = ui.painter();
    p.rect_stroke(
        r,
        0.0,
        Stroke::new(1.0, rgb(0xA0A0A0)),
        egui::StrokeKind::Inside,
    );
    let corner = Rect::from_min_size(
        r.right_top() - egui::vec2(12.0, 0.0),
        egui::vec2(12.0, 10.0),
    );
    p.rect_filled(corner, 0.0, rgb(0xF9F9F9));
    chrome::arrow(p, corner.center(), 7.0, rgb(0x333333));
    resp.changed()
}

/// A border side button (23 × 21): the square's sides, `bits`' in black.
fn side_button(ui: &egui::Ui, r: Rect, name: &str, enabled: bool, on: bool, bits: u8) -> bool {
    let look = chrome::Look {
        fill: if on { rgb(0xCCE4F7) } else { chrome::PANE },
        border: if on { rgb(0xA0A0A0) } else { chrome::PANE },
        ink: if enabled {
            Color32::BLACK
        } else {
            rgb(0x838383)
        },
    };
    chrome::button(ui, r, name, enabled, look, |p, r, c| {
        let b = Rect::from_center_size(r.center(), egui::vec2(11.0, 11.0));
        let light = Stroke::new(1.0, rgb(0xB0B0B0));
        p.rect_stroke(b, 0.0, light, egui::StrokeKind::Inside);
        let s = Stroke::new(1.0, c);
        let (l, t, rr, bt) = (
            b.left() + 0.5,
            b.top() + 0.5,
            b.right() - 0.5,
            b.bottom() - 0.5,
        );
        if bits & 1 != 0 {
            p.hline(b.x_range(), t, s);
        }
        if bits & 2 != 0 {
            p.vline(rr, b.y_range(), s);
        }
        if bits & 4 != 0 {
            p.hline(b.x_range(), bt, s);
        }
        if bits & 8 != 0 {
            p.vline(l, b.y_range(), s);
        }
        if bits == 0 {
            p.hline(b.x_range(), b.center().y, s);
            p.vline(b.center().x, b.y_range(), s);
        }
    })
    .clicked()
}

/// A quarter of the corner selector (19 × 16): `bit` 8 top left, 1 top
/// right, 4 bottom left, 2 bottom right; blue when chosen.
fn corner_button(ui: &egui::Ui, r: Rect, name: &str, on: bool, bit: u8) -> bool {
    let look = chrome::Look {
        fill: Color32::WHITE,
        border: rgb(0x929292),
        ink: if on { rgb(0x225585) } else { rgb(0xB0B0B0) },
    };
    chrome::button(ui, r, name, true, look, |p, r, c| {
        let (right, bottom) = (matches!(bit, 1 | 2), matches!(bit, 2 | 4));
        let x = if right {
            r.left() + 4.0
        } else {
            r.right() - 4.0
        };
        let y = if bottom {
            r.top() + 3.0
        } else {
            r.bottom() - 3.0
        };
        let dx = if right { 7.0 } else { -7.0 };
        let dy = if bottom { 7.0 } else { -7.0 };
        let s = Stroke::new(1.5, c);
        p.line_segment([egui::pos2(x, y), egui::pos2(x + dx * 0.5, y)], s);
        p.line_segment(
            [egui::pos2(x + dx, y + dy * 0.5), egui::pos2(x + dx, y + dy)],
            s,
        );
        p.line_segment(
            [
                egui::pos2(x + dx * 0.5, y),
                egui::pos2(x + dx, y + dy * 0.5),
            ],
            s,
        );
    })
    .clicked()
}

/// A 41 × 21 number box at `[x, y]` named `name` showing `v`, its ▲▼
/// arrows after it; the new value when typed or stepped.
fn spin(ui: &mut egui::Ui, o: Pos2, [x, y]: [f32; 2], name: &str, v: f64) -> Option<f64> {
    let key = ui.scope_id().with(("bc_spin", name));
    let shown = format!("{}", (v * 10.0).round() / 10.0);
    let mut buf: String = ui
        .data(|d| d.get_temp(key))
        .unwrap_or_else(|| shown.clone());
    let r = edit_box(ui, at(o, [x, y, 41.0, 21.0]), &mut buf, ("bc_spin", name));
    let r = chrome::named(r, name);
    let mut out = None;
    if r.has_focus() {
        ui.data_mut(|d| d.insert_temp(key, buf.clone()));
    } else {
        ui.data_mut(|d| d.remove::<String>(key));
    }
    if r.lost_focus()
        && let Ok(n) = buf.trim().replace(',', ".").parse::<f64>()
        && n != v
    {
        out = Some(n);
    }
    let arrows = at(o, [x + 43.0, y - 1.0, 17.0, 24.0]);
    for (i, up) in [(0, true), (1, false)] {
        let half = Rect::from_min_size(
            arrows.min + egui::vec2(0.0, 12.0 * i as f32),
            egui::vec2(17.0, 12.0),
        );
        let resp = ui.interact(
            half,
            ui.scope_id().with(("bc_spin_arrow", name, i)),
            egui::Sense::click(),
        );
        resp.widget_info(|| {
            let step = t(if up { "Increase" } else { "Decrease" });
            egui::WidgetInfo::labeled(egui::Role::Button, true, format!("{step} ({name})"))
        });
        let p = ui.painter();
        p.rect_filled(half, 0.0, rgb(0xFAFAFA));
        let c = half.center();
        let d = if up { -2.0 } else { 2.0 };
        p.add(egui::Shape::convex_polygon(
            vec![
                c + egui::vec2(0.0, d),
                c + egui::vec2(-3.0, -d),
                c + egui::vec2(3.0, -d),
            ],
            rgb(0x1A1A1A),
            Stroke::NONE,
        ));
        if resp.clicked() {
            out = Some(if up { v + 1.0 } else { (v - 1.0).max(0.0) });
        }
    }
    out
}

/// A section header that folds (▼ open, ▶ closed); whether it was clicked.
fn fold_header(ui: &egui::Ui, r: Rect, title: &str, open: bool) -> bool {
    let p = ui.painter();
    p.rect_filled(r, 0.0, rgb(0x979797));
    p.hline(r.x_range(), r.top() + 0.5, Stroke::new(1.0, rgb(0xCFCFCF)));
    let c = r.left_center() + egui::vec2(6.0, 0.0);
    if open {
        chrome::arrow(p, c, 7.0, Color32::BLACK);
    } else {
        p.add(egui::Shape::convex_polygon(
            vec![
                c + egui::vec2(-2.0, -3.5),
                c + egui::vec2(2.0, 0.0),
                c + egui::vec2(-2.0, 3.5),
            ],
            Color32::BLACK,
            Stroke::NONE,
        ));
    }
    let resp = ui.interact(
        r,
        ui.scope_id().with(("bc_fold", title)),
        egui::Sense::click(),
    );
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, title));
    crate::fonts::note(ui.ctx(), resp.id, "Segoe UI", 9.0);
    p.text(
        r.left_center() + egui::vec2(15.0, 0.0),
        Align2::LEFT_CENTER,
        title,
        chrome::font(9.0),
        Color32::BLACK,
    );
    resp.clicked()
}

/// A calculation box's frame named `name` (white, greyed #F0F0F0).
fn calc_box(ui: &egui::Ui, r: Rect, name: &str, enabled: bool) {
    chrome::region(ui, r, name);
    let p = ui.painter();
    p.rect_filled(
        r,
        0.0,
        if enabled {
            Color32::WHITE
        } else {
            chrome::PANE
        },
    );
    p.rect_stroke(
        r,
        0.0,
        Stroke::new(1.0, chrome::BOX_BORDER),
        egui::StrokeKind::Inside,
    );
}

/// The ✎ button beside a calculation box, drawn in `ink`; clicked.
fn pencil(ui: &mut egui::Ui, r: Rect, ink: Color32, salt: i32, enabled: bool) -> bool {
    let look = chrome::Look {
        fill: chrome::PANE,
        border: rgb(0xA0A0A0),
        ink,
    };
    ui.push_id(salt, |ui| {
        chrome::button(ui, r, t("Pencil"), enabled, look, |p, r, c| {
            p.line_segment(
                [
                    r.center() + egui::vec2(-4.0, 5.0),
                    r.center() + egui::vec2(4.0, -5.0),
                ],
                Stroke::new(1.5, c),
            );
        })
        .clicked()
    })
    .inner
}

/// An unnamed object in the Objects pane: its kind.
fn kind_name(k: u64) -> &'static str {
    tr(match k {
        kind::FIELD => "Field",
        kind::TEXT => "Text",
        kind::PORTAL => "Portal",
        kind::BUTTON => "Button",
        kind::GROUP => "Group",
        kind::TAB_CONTROL => "Tab Control",
        _ => "Object",
    })
}

/// A padlock centred at `c`, closed or open.
fn lock(p: &egui::Painter, c: Pos2, closed: bool, color: Color32) {
    let body = Rect::from_center_size(c + egui::vec2(0.0, 2.0), egui::vec2(7.0, 5.0));
    p.rect_filled(body, 0.0, color);
    let s = Stroke::new(1.0, color);
    let top = body.top();
    let (l, r) = (body.left() + 1.5, body.right() - 1.5);
    let right_end = if closed { top } else { top - 2.0 };
    p.line_segment([egui::pos2(l, top), egui::pos2(l, top - 2.5)], s);
    p.line_segment([egui::pos2(r, right_end), egui::pos2(r, top - 2.5)], s);
    p.hline(l..=r, top - 3.0, s);
}

/// The Inspector's tab icons: ruler, brushes, palette, cylinder.
fn tab_icon(p: &egui::Painter, c: Pos2, i: usize, color: Color32) {
    let s = Stroke::new(1.3, color);
    match i {
        0 => {
            let a = c + egui::vec2(-7.0, 5.0);
            let b = c + egui::vec2(5.0, -7.0);
            let d = egui::vec2(3.0, 3.0);
            p.line_segment([a, b], s);
            p.line_segment([a + d, b + d], s);
            p.line_segment([a, a + d], s);
            p.line_segment([b, b + d], s);
        }
        1 => {
            p.line_segment([c + egui::vec2(-7.0, -7.0), c + egui::vec2(7.0, 7.0)], s);
            p.line_segment([c + egui::vec2(7.0, -7.0), c + egui::vec2(-7.0, 7.0)], s);
            p.circle_stroke(c + egui::vec2(-5.0, 5.0), 2.0, s);
            p.circle_stroke(c + egui::vec2(5.0, 5.0), 2.0, s);
        }
        2 => {
            p.circle_stroke(c, 7.5, s);
            for d in [
                egui::vec2(-3.0, -3.0),
                egui::vec2(2.0, -4.0),
                egui::vec2(4.0, 1.0),
            ] {
                p.circle_filled(c + d, 1.3, color);
            }
        }
        _ => {
            let w = 6.0;
            for y in [-6.0, 6.0] {
                p.add(egui::Shape::ellipse_stroke(
                    c + egui::vec2(0.0, y),
                    egui::vec2(w, 2.0),
                    s,
                ));
            }
            p.vline(c.x - w, (c.y - 6.0)..=(c.y + 6.0), s);
            p.vline(c.x + w, (c.y - 6.0)..=(c.y + 6.0), s);
        }
    }
}

/// The Accessibility Inspector's three rows (APP-13 v1.1 §2.4), enabled
/// with an object selected.
fn accessibility_body(ui: &mut egui::Ui, on: bool) {
    use crate::wpf::{self, INK, at};
    // VIS-99: 243 × 120 px, Segoe UI 9 px as the Inspector.
    wpf::set_face(ui.ctx(), "Segoe UI", "Segoe UI", 9.0);
    let o = wpf::origin(ui);
    let label = |ui: &egui::Ui, r: [f32; 4], s: &str| {
        wpf::text_in(ui, at(o, r), s, s, INK);
    };
    label(ui, [6.0, 45.0, 38.0, 12.0], t("A11y label"));
    let r = at(o, [49.0, 42.0, 150.0, 18.0]);
    wpf::icon_button(ui, r, t("Click to select..."), on, [2.0, 0.0], |p, sq| {
        let (c, s) = (sq.center(), egui::Stroke::new(1.0, INK));
        p.line_segment([c - egui::vec2(4.0, 0.0), c + egui::vec2(4.0, 0.0)], s);
        p.line_segment([c - egui::vec2(0.0, 4.0), c + egui::vec2(0.0, 4.0)], s);
    });
    for (i, (name, y, h)) in [("A11y title", 67.0, 18.0), ("A11y help", 90.0, 39.0)]
        .into_iter()
        .enumerate()
    {
        label(ui, [24.0, y, 29.0, 12.0], t(name));
        // 🔸 read-only: where the values are stored is not specified.
        let mut empty = String::new();
        wpf::text_box(ui, at(o, [49.0, y, 150.0, h]), &mut empty, t(name), on);
        let r = at(o, [204.0, y, 23.0, 18.0]);
        let _ = ui.push_id(i, |ui| wpf::button(ui, r, "...", on, false));
    }
    let r = at(o, [204.0, 42.0, 23.0, 18.0]);
    wpf::button(ui, r, "...", on, false);
    wpf::plain_face(ui.ctx());
}
