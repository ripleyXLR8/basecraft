//! SCH-08 v1.6: *Gérer les menus personnalisés*:
//! - the *Jeux de menus personnalisés* tab (§2.1, §2.9): the sets with
//!   their menus or comments (the column header switches), the count,
//!   *Créer…* and *Modifier…* open *Modifier le jeu de menus
//!   personnalisés* (name, comment, the menus with *Ajouter…*
//!   (« Sélectionner un menu ») and *Supprimer*), *Dupliquer*, *Supprimer*
//!   (at once, no question);
//! - the *Menus personnalisés* tab: the custom menus, *Créer…* (an empty
//!   menu or one started from a standard menu, §2.5) and *Modifier le menu
//!   personnalisé* (name, comment, title, *Installer si*, *Inclure dans le
//!   mode*, §2.6, §2.10, and the items: type (*Commande*, *Sous-menu* with
//!   « Sélectionner un menu », *Séparateur*), « En fonction de la commande
//!   existante » with *Spécifier une commande FileMaker*, *Nom de
//!   l'élément*, *Raccourci clavier* (« Définir un Raccourci »), *Action*
//!   (« Définir une action de script »), *Installer si*);
//! - *Menus par défaut du fichier* at the bottom (§2.4), *Mettre à jour*
//!   greyed (§2.9).
//!
//! Each OK writes into the file in memory (`fmstore::menus`), and so do
//! *Dupliquer* and *Supprimer*: the dialog has no Cancel, so this is what
//! §2.9's « on *OK* » gives.
//!
//! Not here (no rule in SCH-08): *Modifier…* in the set editor, moving
//! items, the chosen action step (🔸: only the flag is stored; the step is
//! shown until the editor closes).

use eframe::egui::{self, Stroke, StrokeKind::Inside};
use fmstore::menus::{self as mn, StdKind, opt};

use crate::chrome::rgb;
use crate::wpf::{self, INK, ROW_INK, at};
use crate::{App, i18n};

/// UI strings: English keys, French as SCH-08 gives them.
pub fn t(key: &'static str) -> &'static str {
    if !i18n::french() {
        return key;
    }
    match key {
        "Manage Custom Menus" => "Gérer les menus personnalisés",
        "Custom Menus" => "Menus personnalisés",
        "Custom Menu Sets" => "Jeux de menus personnalisés",
        "Menu Name" => "Nom de menu",
        "Display Title" => "Titre de l'écran",
        "Menu Set Name" => "Nom du jeu de menus",
        "Menus/Comments" => "Menus/Commentaires",
        "Create…" => "Créer...",
        "Edit…" => "Modifier...",
        "Duplicate" => "Dupliquer",
        "Delete" => "Supprimer",
        "Create" => "Créer",
        "Add…" => "Ajouter…",
        "Default menu set for this file:" => "Menus par défaut du fichier :",
        "[Standard FileMaker Menus]" => "[Menus FileMaker standard]",
        "Start with an empty menu" => "Commencer avec un menu vide",
        "Start with a standard FileMaker menu" => "Commencer avec un menu standard de FileMaker",
        "Edit Custom Menu" => "Modifier le menu personnalisé",
        "Edit Custom Menu Set" => "Modifier le jeu de menus personnalisés",
        "Select a Menu" => "Sélectionner un menu",
        "Specify FileMaker Command" => "Spécifier une commande FileMaker",
        "Comment:" => "Commentaire :",
        "Menu Title:" => "Titre du menu :",
        "Default:" => "Par défaut :",
        "Override:" => "Ignorer le titre :",
        "Include in mode:" => "Inclure dans le mode :",
        "Browse" => "Utilisation(z)",
        "Find" => "Recherche",
        "Preview" => "Prévisualisation",
        "Menu Items:" => "Eléments de menu(k) :",
        "Menu Item Type:" => "Type d'élément de menu :",
        "Command" => "Commande",
        "Submenu" => "Sous-menu",
        "Separator" => "Séparateur",
        "Based on existing command" => "En fonction de la commande existante :",
        "Specify…" => "Spécifier…",
        "Item Name:" => "Nom de l'élément :",
        "Keyboard Shortcut:" => "Raccourci clavier :",
        "Action:" => "Action:",
        "Install when:" => "Installer si :",
        "Normally Appears On" => "Apparaît normalement sur",
        "Menus in" => "Menus dans",
        "Standard FileMaker menus (shown in brackets \"[ ]\") can be included, but cannot be customized." => {
            "Les menus standard de FileMaker (indiqués entre crochets \"[ ]\") peuvent être inclus, mais ne sont pas personnalisables."
        }
        "Cancel" => "Annuler",
        "<None>" => "<Aucun>",
        "Menus/Comments (Click to toggle)" => "Menus/Commentaires (Cliquer pour permuter)",
        "Update" => "Mettre à jour",
        "Perform Script [ “<unknown>” ; Specified: From list ]" => {
            "Exécuter script [ “<inconnu>” ; Spécifié: Depuis liste ]"
        }
        "Menu sets" => "Jeux de menu",
        "Standard FileMaker menu list" => "Liste des menus FileMaker standard",
        "Specify options for this custom menu. Changes affect all menu sets that include it." => {
            "Spécifiez des options pour ce menu personnalisé. Les modifications affectent tous les jeux de menus dont il fait partie."
        }
        "Menu Name:" => "Nom de menu :",
        "Used in menu sets:" => "Utilisé dans les jeux de menus :",
        // FileMaker's own captions show their access keys this way.
        "Define…(h)" => "Définir...(h)",
        "Define…(w)" => "Définir...(w)",
        "Install when (b):" => "Installer si (b):",
        "Override default behaviors:" => "Remplacer les comportements par défaut :",
        "(Provides the default item name, shortcut, enabling and action.)" => {
            "(Fournit le nom d'élément par défaut, le raccourci, l'activation et l'action.)"
        }
        "Command list" => "Liste des commandes",
        "Select a menu to use:" => "Sélectionner un menu à utiliser :",
        "New" => "Nouveau",
        "Select a standard FileMaker command to provide default behavior for the menu item." => {
            "Sélectionnez une commande FileMaker standard pour indiquer un comportement par défaut pour l'élément de menu."
        }
        "Select a standard FileMaker command to provide default behavior for the\nmenu item." => {
            "Sélectionnez une commande FileMaker standard pour indiquer un comportement par\ndéfaut pour l'élément de menu."
        }
        "Menu Item:" => "Elément de menu :",
        "Shortcut:" => "Raccourci :",
        "Clear" => "Effacer",
        "Press Ctrl and another key to set the shortcut for this menu item. You can also include Shift and Alt." => {
            "Appuyez sur Ctrl et sur une autre touche pour définir le raccourci de cet élément de menu. Vous pouvez également inclure Maj et Alt."
        }
        "Press Ctrl and another key to set the shortcut for this menu item.
You can also include Shift and Alt." => {
            "Appuyez sur Ctrl et sur une autre touche pour définir le raccourci de
cet élément de menu. Vous pouvez également inclure Maj et Alt."
        }
        "Create Custom Menu" => "Créer un menu personnalisé",
        "Specify a standard FileMaker menu to use as the starting point for a custom menu, or create an empty menu." => {
            "Spécifier un menu FileMaker standard à utiliser comme point de départ d'un menu personnalisé ou créer un menu vide."
        }
        "Specify a standard FileMaker menu to use as the starting point
for a custom menu, or create an empty menu." => {
            "Spécifier un menu FileMaker standard à utiliser comme point de départ
d'un menu personnalisé ou créer un menu vide."
        }
        "Reorder" => "Réorganiser",
        "View by:" => "Afficher par :",
        "creation order" => "ordre de création",
        "Used in Menu Sets/Comments (Click to toggle)" => {
            "Utilisé dans les jeux de menus/commentaires (Cliquer pour permuter)"
        }
        "Custom menus are used in menu sets. Start with an empty menu or a copy of a standard FileMaker menu." => {
            "Les menus personnalisés sont utilisés dans les jeux de menus. Commencez avec un menu vide ou une copie d'un menu standard de FileMaker."
        }
        "Custom menus are used in menu sets. Start with an empty menu or a copy
of a standard FileMaker menu." => {
            "Les menus personnalisés sont utilisés dans les jeux de menus. Commencez avec un menu vide ou une copie
d'un menu standard de FileMaker."
        }
        "item(s)" => "élément(s)",
        "Define…" => "Définir...",
        "Specify Shortcut" => "Définir un Raccourci",
        "Specify Script Step Action" => "Définir une action de script",
        "Select" => "Sélectionner",
        "(Submenu)" => "(sous-menu)",
        "Menu sets are collections of custom menus. A custom menu set can be used in place of FileMaker's standard menu set in your database solution." => {
            "Les jeux de menus sont des ensembles de menus personnalisés. Un jeu de menus personnalisé peut être utilisé à la place du jeu de menus standard de FileMaker dans votre solution de base de données."
        }
        _ => key,
    }
}

/// §2.1: a new item's *Action*, as the editor shows it (🔸 not editable).
const DEFAULT_ACTION: &str = "Perform Script [ “<unknown>” ; Specified: From list ]";

/// *Créer…*'s choice: empty, or the standard menu at this place of
/// [`mn::CREATE_LIST`].
#[derive(Clone, Debug)]
struct Create {
    standard: bool,
    pick: usize,
}

/// *Type d'élément de menu*.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Command,
    Submenu,
    Separator,
}

/// One item of the menu being edited.
#[derive(Clone, Debug)]
struct Row {
    /// Its place in the stored table; `None` for a new item.
    orig: Option<usize>,
    kind: Kind,
    /// The standard command (0 = none).
    command: u32,
    /// *Nom de l'élément*'s calculation text when overridden.
    name: Option<String>,
    /// *Installer si*'s calculation text.
    install: String,
    /// The standard item it was copied from (name, shortcut), §2.5.
    std: Option<(String, String)>,
    /// A sub-menu copied from a standard menu (no link, kept as it is).
    std_sub: bool,
    /// v1.6 §2.10: the sub-menu's menu (id, title shown).
    link: Option<(u32, String)>,
    /// v1.6 §2.10: the overriding shortcut (key, modifiers).
    shortcut: Option<(u8, u8)>,
    /// v1.6 §2.10: the action is overridden; the step picked this time
    /// (🔸 not stored).
    action: bool,
    step: Option<u16>,
    changed: bool,
}

impl Row {
    fn new() -> Self {
        Self {
            orig: None,
            kind: Kind::Command,
            command: 0,
            name: None,
            install: "1".to_string(),
            std: None,
            std_sub: false,
            link: None,
            shortcut: None,
            action: false,
            step: None,
            changed: true,
        }
    }

    /// The shortcut shown: the overriding one, else the command's.
    fn keys(&self) -> String {
        match self.shortcut {
            Some((k, m)) => mn::shortcut_text(k, m).unwrap_or_default(),
            None => self.default_name().map(|d| d.1).unwrap_or_default(),
        }
    }

    /// The command's default name (`&` removed) and shortcut.
    fn default_name(&self) -> Option<(String, String)> {
        mn::command_info(self.command)
            .map(|(n, k)| (n.replace('&', ""), k.to_string()))
            .or_else(|| self.std.clone())
    }

    /// The row as the list shows it (« <inconnu> » for an item with no
    /// settings, §2.1).
    fn label(&self) -> String {
        if self.kind == Kind::Separator {
            return "-".to_string();
        }
        // §2.10: « Sans titre (sous-menu) ».
        if let Some((_, title)) = &self.link {
            return format!("{title} {}", t("(Submenu)"));
        }
        let def = self.default_name();
        let name = match &self.name {
            Some(n) => unquote(n).replace('&', ""),
            None => def
                .as_ref()
                .map_or("<inconnu>".to_string(), |d| d.0.clone()),
        };
        let keys = self.keys();
        match self.kind {
            Kind::Submenu => format!("{name} ▸"),
            _ if !keys.is_empty() => format!("{name}    {keys}"),
            _ => name,
        }
    }
}

/// A text constant's text, else the calculation as typed.
fn unquote(s: &str) -> String {
    let s = s.trim();
    match s.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
        Some(x) if !x.contains('"') => x.to_string(),
        _ => s.to_string(),
    }
}

/// *Modifier le menu personnalisé* on menu `id`.
#[derive(Clone, Debug)]
struct Edit {
    id: u32,
    base: u32,
    name: String,
    comment: String,
    override_title: bool,
    title: String,
    modes: [bool; 3],
    /// v1.6 §2.10: the menu's own *Installer si*, and as read.
    install: String,
    install_was: String,
    rows: Vec<Row>,
    /// Stored items deleted (their places in the stored table).
    removed: Vec<usize>,
    sel: Option<usize>,
    /// *Spécifier une commande FileMaker* while open: the command picked.
    specify: Option<Option<u32>>,
    /// « Sélectionner un menu » for a sub-menu while open.
    pick: Option<Option<u32>>,
    /// « Définir un Raccourci » while open: the keys pressed.
    keys: Option<Option<(u8, u8)>>,
    /// « Définir une action de script » while open: the step picked.
    step: Option<Option<u16>>,
}

impl Edit {
    /// The items as the list shows them.
    fn labels(&self) -> Vec<String> {
        self.rows.iter().map(Row::label).collect()
    }
}

/// *Modifier le jeu de menus personnalisés*.
#[derive(Clone, Debug)]
struct SetEdit {
    /// `None` for *Créer…*.
    id: Option<u32>,
    name: String,
    comment: String,
    menus: Vec<u32>,
    sel: Option<usize>,
    /// « Sélectionner un menu » while open: the menu picked.
    pick: Option<Option<u32>>,
}

#[derive(Clone, Debug, Default)]
struct Dialog {
    /// 0 = *Jeux de menus personnalisés*, 1 = *Menus personnalisés*.
    tab: usize,
    /// (id, name, title shown).
    menus: Vec<(u32, String, String)>,
    /// Every menu, standard ones as `[Name]` (« Sélectionner un menu »).
    names: Vec<(u32, String)>,
    /// (id, name, comment), the standard set first.
    sets: Vec<(u32, String, String)>,
    /// Each custom set's menus, in order.
    set_menus: Vec<(u32, Vec<u32>)>,
    default_set: u32,
    selected: Option<u32>,
    set_selected: Option<u32>,
    create: Option<Create>,
    edit: Option<Edit>,
    set_edit: Option<SetEdit>,
    error: Option<String>,
    /// §2.9: the second column shows the comments (header clicked).
    comments: bool,
}

impl Dialog {
    fn menu_name(&self, id: u32) -> String {
        self.names
            .iter()
            .find(|n| n.0 == id)
            .map_or_else(|| id.to_string(), |n| n.1.clone())
    }

    /// A menu's title as the lists show it (`Sans titre`).
    fn menu_title(&self, id: u32) -> String {
        match self.menus.iter().find(|m| m.0 == id) {
            Some(m) => unquote(&m.2),
            None => self.menu_name(id).trim_matches(['[', ']']).to_string(),
        }
    }

    /// « Sélectionner un menu »'s rows (§2.9): « <name> <title> », the
    /// standard menus as « [Format] Format », without `except`.
    fn pick_rows(&self, except: Option<u32>) -> Vec<(u32, String, String)> {
        self.names
            .iter()
            .filter(|n| Some(n.0) != except)
            .map(|(id, n)| (*id, n.clone(), self.menu_title(*id)))
            .collect()
    }

    /// §2.9: the second column of set `id`: its menus, comma-separated,
    /// or its comment; nothing for the standard set.
    fn set_column(&self, id: u32, comment: &str) -> String {
        if self.comments {
            return comment.to_string();
        }
        self.set_menus
            .iter()
            .find(|s| s.0 == id && id > mn::STANDARD_SET)
            .map_or(String::new(), |s| {
                let names: Vec<String> = s.1.iter().map(|m| self.menu_name(*m)).collect();
                names.join(", ")
            })
    }
}

/// « Définir un Raccourci » is open: the window's own keys wait.
pub(crate) fn capturing(ctx: &egui::Context) -> bool {
    ctx.data(|m| m.get_temp::<Dialog>(dialog_id()))
        .is_some_and(|d| d.edit.is_some_and(|e| e.keys.is_some()))
}

fn dialog_id() -> egui::Id {
    egui::Id::NULL.with("manage_custom_menus")
}

const MODE_BITS: [u32; 3] = [opt::BROWSE, opt::FIND, opt::PREVIEW];

impl App {
    /// Opens *Gérer les menus personnalisés* for the open file.
    pub(crate) fn open_custom_menus(&mut self, ctx: &egui::Context) {
        let mut dlg = Dialog {
            tab: 1,
            ..Dialog::default()
        };
        self.read_custom_menus(&mut dlg);
        dlg.selected = dlg.menus.first().map(|m| m.0);
        dlg.set_selected = dlg.sets.first().map(|s| s.0);
        ctx.data_mut(|m| m.insert_temp(dialog_id(), dlg));
    }

    fn read_custom_menus(&self, dlg: &mut Dialog) {
        let Some(d) = self.doc.as_ref() else { return };
        let menus = mn::read_menus(d.file.bytes()).unwrap_or_default();
        dlg.menus = menus
            .values()
            .filter(|m| !m.standard)
            .map(|m| (m.id, m.name.clone(), self.menu_title_text(m)))
            .collect();
        dlg.names = menus
            .values()
            .map(|m| {
                let n = if m.standard {
                    format!("[{}]", m.name)
                } else {
                    m.name.clone()
                };
                (m.id, n)
            })
            .collect();
        let sets = mn::read_menu_sets(d.file.bytes()).unwrap_or_default();
        dlg.set_menus = sets.values().map(|s| (s.id, s.menus.clone())).collect();
        dlg.sets = sets
            .into_values()
            .map(|s| {
                let name = if s.standard {
                    t("[Standard FileMaker Menus]").to_string()
                } else {
                    s.name
                };
                (s.id, name, s.comment)
            })
            .collect();
        dlg.default_set = mn::read_default_set(d.file.bytes()).unwrap_or(mn::STANDARD_SET);
    }

    /// The title as the list shows it: the calculation's text, else the
    /// standard menu's name.
    fn menu_title_text(&self, m: &mn::Menu) -> String {
        match (&m.title, self.doc.as_ref()) {
            (Some(c), Some(d)) => crate::design::objects::calc_shown(d, &c.source),
            _ => mn::standard_base(m.base())
                .map_or("", |b| b.name)
                .to_string(),
        }
    }

    /// Shows the dialog and its sub-dialogs while it is open.
    pub(crate) fn custom_menus_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = ctx.data(|m| m.get_temp::<Dialog>(dialog_id())) else {
            return;
        };
        let title = self.doc.as_ref().map_or(String::new(), |d| {
            format!("{} « {} »", t("Manage Custom Menus"), d.name)
        });
        let mut click = None;
        let shut = wpf::dialog(ctx, "manage_custom_menus", &title, [620.0, 480.0], |ui| {
            click = main_page(ui, &mut dlg);
        });
        let done = shut || matches!(click, Some(Click::Ok));
        match click {
            Some(Click::Edit) => {
                if let Some(id) = dlg.selected {
                    dlg.edit = self.begin_edit(id);
                }
            }
            Some(Click::Default(set)) => {
                match self.write_file(|b| mn::write_default_set(b, set, Default::default())) {
                    Ok(()) => dlg.default_set = set,
                    Err(e) => dlg.error = Some(e),
                }
            }
            // §2.9: *Dupliquer* adds « <name> Copie »; *Supprimer* removes
            // the set at once (the file default goes back to the standard
            // set, layouts keep the id).
            Some(Click::Duplicate(id)) => {
                let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
                let mut made = None;
                let r = self.write_file(|b| {
                    made = Some(mn::duplicate_menu_set(b, id, who, st)?);
                    Ok(())
                });
                match r {
                    Ok(()) => {
                        self.read_custom_menus(&mut dlg);
                        dlg.set_selected = made;
                    }
                    Err(e) => dlg.error = Some(e),
                }
            }
            Some(Click::Delete(id)) => {
                let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
                match self.write_file(|b| mn::delete_menu_set(b, id, who, st)) {
                    Ok(()) => {
                        self.read_custom_menus(&mut dlg);
                        dlg.set_selected = None;
                    }
                    Err(e) => dlg.error = Some(e),
                }
            }
            _ => {}
        }
        if dlg.create.is_some() {
            self.create_dialog(ctx, &mut dlg);
        }
        if dlg.edit.is_some() {
            self.edit_dialog(ctx, &mut dlg);
        }
        if dlg.set_edit.is_some() {
            self.set_dialog(ctx, &mut dlg);
        }
        ctx.data_mut(|m| {
            if done {
                m.remove::<Dialog>(dialog_id());
            } else {
                m.insert_temp(dialog_id(), dlg);
            }
        });
    }

    /// Runs `f` on a copy of the file's bytes, then reloads the schema.
    fn write_file(
        &mut self,
        f: impl FnOnce(&mut Vec<u8>) -> Result<(), fmstore::scripts::ScriptError>,
    ) -> Result<(), String> {
        let d = self.doc.as_mut().ok_or("no file")?;
        let mut b = d.file.bytes().to_vec();
        f(&mut b).map_err(|e| format!("{e:?}"))?;
        d.db.reload_schema(&mut d.file, b)
            .map_err(|e| e.to_string())?;
        self.refresh_menus();
        self.dirty = true;
        Ok(())
    }

    /// After a write: the bar's menus are read again, and the engine's
    /// sets and file default follow (the bar changes at once, §2.9).
    pub(crate) fn refresh_menus(&mut self) {
        self.menu_state.custom = None;
        let (Some(d), Some(e)) = (self.doc.as_ref(), self.engine.as_mut()) else {
            return;
        };
        let b = d.file.bytes();
        e.menu_sets = mn::read_menu_sets(b)
            .unwrap_or_default()
            .into_values()
            .filter(|s| !s.standard)
            .map(|s| (s.id, s.name))
            .collect();
        e.default_menu_set = mn::read_default_set(b).unwrap_or(mn::STANDARD_SET);
    }

    /// *Créer…*: « Commencer avec un menu standard de FileMaker » chosen
    /// by default (§2.5); only the standard menus whose number is known
    /// can be picked.
    fn create_dialog(&mut self, ctx: &egui::Context, dlg: &mut Dialog) {
        let Some(mut c) = dlg.create.clone() else {
            return;
        };
        let mut ok = None;
        let shut = wpf::dialog(
            ctx,
            "create_custom_menu",
            t("Create Custom Menu"),
            [424.0, 253.0],
            |ui| {
                // VIS-87c: capture pixels.
                let o = wpf::origin(ui);
                let intro = t(
                    "Specify a standard FileMaker menu to use as the starting point for a custom menu, or create an empty menu.",
                );
                let shown = t(
                    "Specify a standard FileMaker menu to use as the starting point
for a custom menu, or create an empty menu.",
                );
                wpf::para_lines(ui, at(o, [11.0, 41.0, 374.0, 30.0]), intro, shown);
                let empty = t("Start with an empty menu");
                if wpf::radio_in(
                    ui,
                    at(o, [11.0, 79.0, 400.0, 16.0]),
                    empty,
                    !c.standard,
                    true,
                ) {
                    c.standard = false;
                }
                let std = t("Start with a standard FileMaker menu");
                if wpf::radio_in(ui, at(o, [11.0, 99.0, 297.0, 16.0]), std, c.standard, true) {
                    c.standard = true;
                }
                let frame = at(o, [29.0, 122.0, 385.0, 117.0]);
                wpf::list_box(ui, frame, rgb(0xB7D9ED));
                crate::chrome::region(ui, frame, t("Standard FileMaker menu list"));
                let inner = at(o, [31.0, 124.0, 381.0, 113.0]);
                let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(inner));
                rows.set_clip_rect(inner.intersect(ui.clip_rect()));
                egui::ScrollArea::vertical()
                    .id_salt("cm_create_rows")
                    .auto_shrink(false)
                    .show(&mut rows, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        for (i, name) in mn::CREATE_LIST.iter().enumerate() {
                            let (rr, _) = ui
                                .allocate_exact_size(egui::vec2(364.0, 20.0), egui::Sense::hover());
                            let rr = rr.with_max_y(rr.bottom() - 1.0);
                            let o = rr.min - egui::vec2(31.0, 124.0);
                            let known = STD.iter().any(|b| b.name == *name);
                            if c.standard && c.pick == i {
                                fill_selected(ui, rr);
                            }
                            let ink = if known && c.standard {
                                ROW_INK
                            } else {
                                wpf::INK_OFF
                            };
                            let row = wpf::named_row(ui, rr, name);
                            let hit =
                                wpf::cell(ui, at(o, [41.0, 126.0, 340.0, 15.0]), 340.0, name, ink);
                            if known && c.standard && (hit.clicked() || row.clicked()) {
                                c.pick = i;
                            }
                        }
                    });
                ok = ok_cancel(ui, o, 259.0, 250.0);
            },
        );
        dlg.create = Some(c.clone());
        match ok.or(shut.then_some(false)) {
            Some(true) => {
                dlg.create = None;
                let number = STD
                    .iter()
                    .find(|b| b.name == mn::CREATE_LIST[c.pick])
                    .map(|b| b.number)
                    .filter(|_| c.standard);
                match self.create_custom_menu(number) {
                    Ok(id) => {
                        self.read_custom_menus(dlg);
                        dlg.selected = Some(id);
                        dlg.edit = self.begin_edit(id);
                    }
                    Err(e) => dlg.error = Some(e),
                }
            }
            Some(false) => dlg.create = None,
            None => {}
        }
    }

    /// Creates an empty menu (« Sans titre », title `"Sans titre"`, key
    /// `02` = `3F`) or one started from standard menu `number`.
    fn create_custom_menu(&mut self, number: Option<u32>) -> Result<u32, String> {
        let d = self.doc.as_mut().ok_or("no file")?;
        let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
        let mut b = d.file.bytes().to_vec();
        let id = match number {
            Some(n) => mn::create_menu_from_standard(&mut b, n, who, st),
            None => {
                let title = crate::design::objects::compile(d, "\"Sans titre\"")?;
                // v1.7 §2.12: `Sans titre`, then `Sans titre 2`.
                let taken = mn::read_menus(&b).map_err(|e| format!("{e:?}"))?;
                let taken = |n: &str| taken.values().any(|m| m.name.eq_ignore_ascii_case(n));
                let name = std::iter::once("Sans titre".to_string())
                    .chain((2..).map(|i| format!("Sans titre {i}")))
                    .find(|n| !taken(n))
                    .unwrap_or_default();
                let new = mn::NewMenu {
                    name: &name,
                    comment: "",
                    title: Some(calc(title)),
                    options: mn::encode_options(0, opt::TITLE | opt::STARTED_EMPTY | opt::MODES),
                };
                mn::create_menu(&mut b, &new, who, st)
            }
        }
        .map_err(|e| format!("{e:?}"))?;
        d.db.reload_schema(&mut d.file, b)
            .map_err(|e| e.to_string())?;
        self.refresh_menus();
        self.dirty = true;
        Ok(id)
    }

    fn begin_edit(&self, id: u32) -> Option<Edit> {
        let d = self.doc.as_ref()?;
        let mut all = mn::read_menus(d.file.bytes()).ok()?;
        let m = all.remove(&id)?;
        let base = mn::standard_base(m.base());
        let text = |c: &fmstore::scripts::Calc| crate::design::objects::calc_text(d, &c.source);
        let rows = m
            .items
            .iter()
            .enumerate()
            .map(|(n, i)| {
                let std = m.std_item(i);
                let std_sub = std.is_some_and(|s| s.2 == StdKind::Submenu);
                let link = i.submenu();
                let kind = match std {
                    _ if i.separator() => Kind::Separator,
                    _ if std_sub || link.is_some() => Kind::Submenu,
                    _ => Kind::Command,
                };
                Row {
                    orig: Some(n),
                    kind,
                    command: i.command(),
                    name: i.name.as_ref().map(text),
                    install: i.install.as_ref().map_or("1".to_string(), text),
                    std: std.map(|&(n, k, _, _)| (n.replace('&', ""), k.to_string())),
                    std_sub,
                    link: link.map(|l| {
                        let t = all.get(&l).map_or("<inconnu>".to_string(), |x| {
                            if x.standard {
                                x.name.clone()
                            } else {
                                unquote(&self.menu_title_text(x))
                            }
                        });
                        (l, t)
                    }),
                    shortcut: i.shortcut(),
                    action: i.action(),
                    step: None,
                    changed: false,
                }
            })
            .collect();
        let install = m.install.as_ref().map_or("1".to_string(), text);
        Some(Edit {
            id,
            base: m.base(),
            name: m.name.clone(),
            comment: m.comment.clone(),
            override_title: m.title.is_some(),
            // §2.5: *Ignorer le titre* offers `"&Edition"`.
            title: match (&m.title, base) {
                (Some(c), _) => text(c),
                (None, Some(b)) => b.title.to_string(),
                (None, None) => "\"Sans titre\"".to_string(),
            },
            modes: MODE_BITS.map(|b| m.in_mode(b)),
            install_was: install.clone(),
            install,
            rows,
            removed: Vec::new(),
            sel: None,
            specify: None,
            pick: None,
            keys: None,
            step: None,
        })
    }

    /// *Modifier le menu personnalisé*.
    fn edit_dialog(&mut self, ctx: &egui::Context, dlg: &mut Dialog) {
        let Some(mut e) = dlg.edit.clone() else {
            return;
        };
        let used = dlg.set_menus.iter().filter(|s| s.1.contains(&e.id)).count();
        let mut ok = None;
        let shut = wpf::dialog(
            ctx,
            "edit_custom_menu",
            t("Edit Custom Menu"),
            [757.0, 520.0],
            |ui| {
                // VIS-87: capture pixels.
                let o = wpf::origin(ui);
                let intro = t(
                    "Specify options for this custom menu. Changes affect all menu sets that include it.",
                );
                wpf::text(ui, o, 11.0, 42.0, intro, INK);
                let name = t("Menu Name:");
                wpf::ink(ui, o, 11.0, 68.0, name, INK);
                wpf::text_box(
                    ui,
                    at(o, [125.0, 64.0, 320.0, 22.0]),
                    &mut e.name,
                    name,
                    true,
                );
                let used = format!("({} {used})", t("Used in menu sets:"));
                crate::chrome::region(ui, at(o, [460.0, 64.0, 275.0, 22.0]), &used);
                wpf::text(ui, o, 460.0, 68.0, &used, INK);
                let comment = t("Comment:");
                wpf::ink(ui, o, 11.0, 95.0, comment, INK);
                let r = at(o, [125.0, 91.0, 616.0, 22.0]);
                wpf::text_box(ui, r, &mut e.comment, comment, true);
                let title = t("Menu Title:");
                crate::chrome::region(ui, at(o, [11.0, 118.0, 81.0, 22.0]), title);
                wpf::text(ui, o, 11.0, 122.0, title, INK);
                // An empty menu has no default title (§2.1: « "<Aucun>" »).
                let default = match mn::standard_base(e.base) {
                    Some(b) => format!("{} \"{}\"", t("Default:"), b.name),
                    None => format!("{} \"{}\"", t("Default:"), t("<None>")),
                };
                let r = at(o, [125.0, 118.0, 143.0, 22.0]);
                if wpf::radio_in(ui, r, &default, !e.override_title, e.base != 0) {
                    e.override_title = false;
                }
                let r = at(o, [331.0, 118.0, 99.0, 22.0]);
                if wpf::radio_in(ui, r, t("Override:"), e.override_title, true) {
                    e.override_title = true;
                }
                let on = e.override_title;
                wpf::text_box(
                    ui,
                    at(o, [441.0, 118.0, 221.0, 22.0]),
                    &mut e.title,
                    "cm_title",
                    on,
                );
                // 🔸 no calculation dialog here yet: the boxes take the text.
                wpf::button(
                    ui,
                    at(o, [666.0, 118.0, 75.0, 22.0]),
                    t("Define…(h)"),
                    false,
                    false,
                );
                wpf::group(ui, o, [125.0, 141.0, 622.0, 68.0], "", wpf::BG);
                // v1.6 §2.10: the menu's own *Installer si*.
                let install = t("Install when:");
                wpf::ink(ui, o, 161.0, 163.0, install, INK);
                let r = at(o, [301.0, 159.0, 300.0, 22.0]);
                wpf::text_box(ui, r, &mut e.install, install, true);
                wpf::button(
                    ui,
                    at(o, [611.0, 159.0, 75.0, 22.0]),
                    t("Define…(w)"),
                    false,
                    false,
                );
                let modes = t("Include in mode:");
                crate::chrome::region(ui, at(o, [161.0, 186.0, 119.0, 15.0]), modes);
                wpf::text(ui, o, 161.0, 186.0, modes, INK);
                for (i, (x, w, label)) in [
                    (301.0, 86.0, "Browse"),
                    (406.0, 75.0, "Find"),
                    (501.0, 102.0, "Preview"),
                ]
                .into_iter()
                .enumerate()
                {
                    let r = at(o, [x, 187.0, w, 15.0]);
                    wpf::check_in(ui, r, t(label), true, &mut e.modes[i], true);
                }
                let items = t("Menu Items:");
                wpf::ink(ui, o, 11.0, 230.0, items, INK);
                let frame = at(o, [11.0, 248.0, 262.0, 260.0]);
                wpf::list_box(ui, frame, rgb(0xB7D9ED));
                crate::chrome::region(ui, frame, items);
                let rows_r = at(o, [13.0, 250.0, 258.0, 256.0]);
                let mut rows_ui = ui.new_child(egui::UiBuilder::new().max_rect(rows_r));
                rows_ui.set_clip_rect(rows_r.intersect(ui.clip_rect()));
                let labels = e.labels();
                egui::ScrollArea::vertical()
                    .id_salt("cm_items")
                    .auto_shrink(false)
                    .show(&mut rows_ui, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        for (i, s) in labels.iter().enumerate() {
                            let size = egui::vec2(258.0, 20.0);
                            let (rr, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                            if e.sel == Some(i) {
                                ui.painter().rect_filled(rr, 0.0, rgb(0xDDF5FE));
                                ui.painter().rect_stroke(
                                    rr,
                                    0.0,
                                    Stroke::new(1.0, rgb(0x98DDFB)),
                                    Inside,
                                );
                            }
                            let name = format!("{} {s}", t("Reorder"));
                            let mut hit = wpf::named_row(ui, rr, &name).clicked();
                            let ro = rr.min;
                            wpf::handle(ui, at(ro, [4.0, 2.0, 16.0, 16.0]), INK);
                            let r = at(ro, [22.0, 2.0, 132.0, 15.0]);
                            hit |= wpf::cell(ui, r, 132.0, s, ROW_INK).clicked();
                            if hit {
                                e.sel = Some(i);
                            }
                        }
                    });
                let b = |x: f32, s: &str, on: bool| {
                    wpf::button(ui, at(o, [x, 518.0, 75.0, 22.0]), s, on, false)
                };
                if b(23.0, t("Create"), true).clicked() {
                    e.rows.push(Row::new());
                    e.sel = Some(e.rows.len() - 1);
                }
                // 🔸 no rule for duplicating an item in SCH-08.
                b(106.0, t("Duplicate"), false);
                if b(185.0, t("Delete"), e.sel.is_some()).clicked()
                    && let Some(i) = e.sel.take()
                {
                    let r = e.rows.remove(i);
                    e.removed.extend(r.orig);
                }
                wpf::group(ui, o, [289.0, 235.0, 458.0, 273.0], "", wpf::BG);
                item_panel(ui, o, &mut e);
                ok = ok_cancel(ui, o, 591.0, 518.0);
            },
        );
        if e.specify.is_some() {
            specify_dialog(ctx, &mut e);
        }
        if e.pick.is_some() {
            let rows = dlg.pick_rows(Some(e.id));
            if let Some(id) = pick_menu_dialog(ctx, &rows, &mut e.pick)
                && let Some(r) = e.sel.and_then(|i| e.rows.get_mut(i))
            {
                r.link = Some((id, dlg.menu_title(id)));
                r.changed = true;
            }
        }
        if e.keys.is_some() {
            shortcut_dialog(ctx, &mut e);
        }
        if e.step.is_some() {
            action_dialog(ctx, &mut e);
        }
        dlg.edit = Some(e.clone());
        match ok.or(shut.then_some(false)) {
            Some(true) => match self.apply_menu_edit(&e) {
                Ok(()) => {
                    dlg.edit = None;
                    self.read_custom_menus(dlg);
                }
                Err(x) => dlg.error = Some(x),
            },
            Some(false) => dlg.edit = None,
            None => {}
        }
    }

    /// Writes the edit: key `02` = the base, the §2.6 bits (0x06 as an
    /// empty menu has it), the title calculation when overridden; then
    /// the items: those deleted, those changed, those created (appended).
    fn apply_menu_edit(&mut self, e: &Edit) -> Result<(), String> {
        let d = self.doc.as_mut().ok_or("no file")?;
        let compile = |s: &str| crate::design::objects::compile(&*d, s).map(calc);
        let title = if e.override_title {
            Some(compile(&e.title)?)
        } else {
            None
        };
        let mut bits = MODE_BITS
            .iter()
            .zip(e.modes)
            .filter(|(_, on)| *on)
            .fold(0, |a, (b, _)| a | b);
        if e.base == 0 {
            bits |= opt::STARTED_EMPTY;
        }
        if title.is_some() {
            bits |= opt::TITLE;
        }
        let new = mn::NewMenu {
            name: &e.name,
            comment: &e.comment,
            title,
            options: mn::encode_options(e.base, bits),
        };
        // Each item as stored: its kind, command, name and *Installer si*
        // (`None` for the constant `1`, as a new item has it).
        let install = match e.install.trim() {
            s if s == e.install_was.trim() => None,
            "1" | "" => Some(None),
            s => Some(Some(compile(s)?)),
        };
        let mut items = Vec::new();
        for r in &e.rows {
            let item = match (r.kind, r.link.as_ref()) {
                (Kind::Separator, _) => mn::NewItem::Separator,
                (Kind::Submenu, Some((id, _))) => mn::NewItem::Submenu(*id),
                _ => mn::NewItem::Command {
                    command: r.command,
                    name: match r.name.as_deref().map(str::trim) {
                        Some(n) if !n.is_empty() => Some(compile(n)?),
                        _ => None,
                    },
                },
            };
            let install = match r.install.trim() {
                "1" | "" => None,
                s => Some(compile(s)?),
            };
            items.push((item, install));
        }
        let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
        let mut b = d.file.bytes().to_vec();
        let err = |x: fmstore::scripts::ScriptError| format!("{x:?}");
        mn::update_menu(&mut b, e.id, &new, who, st).map_err(err)?;
        if let Some(c) = install {
            mn::set_menu_install(&mut b, e.id, c.as_ref(), who, st).map_err(err)?;
        }
        let mut removed = e.removed.clone();
        removed.sort_unstable();
        for &p in removed.iter().rev() {
            mn::remove_menu_item(&mut b, e.id, p, who, st).map_err(err)?;
        }
        for (r, (item, install)) in e.rows.iter().zip(items) {
            let pos = match r.orig {
                Some(p) if r.changed => {
                    let pos = p - removed.iter().filter(|&&x| x < p).count();
                    mn::update_menu_item(&mut b, e.id, pos, &item, install, who, st)
                        .map_err(err)?;
                    pos
                }
                Some(_) => continue,
                None => mn::add_menu_item(&mut b, e.id, &item, install, who, st).map_err(err)?,
            };
            // §2.10: a separator or a sub-menu has neither.
            let command = r.kind == Kind::Command;
            let keys = r.shortcut.filter(|_| command);
            mn::set_item_overrides(&mut b, e.id, pos, keys, r.action && command, who, st)
                .map_err(err)?;
        }
        d.db.reload_schema(&mut d.file, b)
            .map_err(|x| x.to_string())?;
        self.refresh_menus();
        self.dirty = true;
        Ok(())
    }

    /// *Modifier le jeu de menus personnalisés* (§2.1, §2.4).
    fn set_dialog(&mut self, ctx: &egui::Context, dlg: &mut Dialog) {
        let Some(mut s) = dlg.set_edit.clone() else {
            return;
        };
        let mut ok = None;
        let shut = wpf::dialog(
            ctx,
            "edit_custom_menu_set",
            t("Edit Custom Menu Set"),
            [460.0, 400.0],
            |ui| {
                // Client coordinates (the title bar is above them).
                let o = ui.max_rect().min;
                wpf::text(ui, o, 12.0, 14.0, t("Menu Set Name"), INK);
                wpf::text_box(
                    ui,
                    at(o, [150.0, 10.0, 298.0, 22.0]),
                    &mut s.name,
                    "cms_name",
                    true,
                );
                wpf::text(ui, o, 12.0, 44.0, t("Comment:"), INK);
                wpf::text_box(
                    ui,
                    at(o, [150.0, 40.0, 298.0, 22.0]),
                    &mut s.comment,
                    "cms_comment",
                    true,
                );
                let head = format!("{} \"{}\"", t("Menus in"), s.name);
                wpf::text(ui, o, 12.0, 74.0, &head, INK);
                wpf::list_box(ui, at(o, [12.0, 92.0, 436.0, 190.0]), rgb(0xB7D9ED));
                for (i, id) in s.menus.iter().enumerate() {
                    let y = 94.0 + 20.0 * i as f32;
                    if y > 262.0 {
                        break;
                    }
                    let rr = at(o, [14.0, y, 432.0, 20.0]);
                    if s.sel == Some(i) {
                        fill_selected(ui, rr);
                    }
                    let name = dlg.menu_name(*id);
                    let hit = wpf::cell(
                        ui,
                        at(o, [18.0, y + 2.0, 420.0, 15.0]),
                        420.0,
                        &name,
                        ROW_INK,
                    );
                    if hit.clicked() || wpf::row(ui, rr, ("set_menu", i)).clicked() {
                        s.sel = Some(i);
                    }
                }
                let b = |x: f32, l: &str, on: bool| {
                    wpf::button(ui, at(o, [x, 290.0, 90.0, 22.0]), l, on, false)
                };
                if b(12.0, t("Add…"), true).clicked() {
                    s.pick = Some(None);
                }
                b(110.0, t("Edit…"), false);
                if b(208.0, t("Delete"), s.sel.is_some()).clicked()
                    && let Some(i) = s.sel.take()
                {
                    s.menus.remove(i);
                }
                wpf::para(
                    ui,
                    at(o, [12.0, 320.0, 436.0, 32.0]),
                    t(
                        "Standard FileMaker menus (shown in brackets \"[ ]\") can be included, but cannot be customized.",
                    ),
                );
                ok = ok_cancel(ui, o, 276.0, 366.0);
            },
        );
        if s.pick.is_some() {
            let rows = dlg.pick_rows(None);
            if let Some(id) = pick_menu_dialog(ctx, &rows, &mut s.pick) {
                s.menus.push(id);
                s.sel = Some(s.menus.len() - 1);
            }
        }
        dlg.set_edit = Some(s.clone());
        match ok.or(shut.then_some(false)) {
            Some(true) => {
                let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
                let mut made = None;
                let r = self.write_file(|b| match s.id {
                    Some(id) => {
                        made = Some(id);
                        mn::update_menu_set(b, id, &s.name, &s.comment, &s.menus, who, st)
                    }
                    None => {
                        made = Some(mn::create_menu_set(
                            b, &s.name, &s.comment, &s.menus, who, st,
                        )?);
                        Ok(())
                    }
                });
                match r {
                    Ok(()) => {
                        dlg.set_edit = None;
                        self.read_custom_menus(dlg);
                        dlg.set_selected = made;
                    }
                    Err(x) => dlg.error = Some(x),
                }
            }
            Some(false) => dlg.set_edit = None,
            None => {}
        }
    }
}

/// The item part of *Modifier le menu personnalisé* (§2.1) for the
/// selected row.
/// A check box over `r`, widened to its caption when that is longer
/// (the English interface; the sheets' widths are French).
fn check_fit(ui: &egui::Ui, r: egui::Rect, label: &str, on: &mut bool, enabled: bool) {
    let w = r.width().max(19.0 + wpf::width(ui, label));
    wpf::check_in(ui, r.with_max_x(r.min.x + w), label, true, on, enabled);
}

fn item_panel(ui: &mut egui::Ui, o: egui::Pos2, e: &mut Edit) {
    let kind_label = t("Menu Item Type:");
    crate::chrome::region(ui, at(o, [299.0, 256.0, 145.0, 22.0]), kind_label);
    let Some(r) = e.sel.and_then(|i| e.rows.get_mut(i)) else {
        wpf::text(ui, o, 299.0, 260.0, kind_label, wpf::INK_OFF);
        return;
    };
    let state = |r: &Row| {
        (
            r.kind,
            r.command,
            r.name.clone(),
            r.install.clone(),
            r.link.clone(),
            r.shortcut,
            r.action,
        )
    };
    let before = state(r);
    wpf::text(ui, o, 299.0, 260.0, kind_label, INK);
    // A sub-menu copied from a standard menu has no link (§2.5): kept.
    let locked = r.std_sub;
    let kinds = [
        (Kind::Command, t("Command"), r.kind == Kind::Command),
        (Kind::Submenu, t("Submenu"), r.kind == Kind::Submenu),
        (Kind::Separator, t("Separator"), r.kind == Kind::Separator),
    ];
    let cur = kinds.iter().find(|k| k.2).map_or("", |k| k.1);
    let kr = at(o, [451.0, 256.0, 150.0, 21.0]);
    match wpf::combo(ui, kr, "cm_item_kind", cur, !locked, &kinds) {
        Some(Kind::Command) if r.kind != Kind::Command => {
            r.kind = Kind::Command;
            r.link = None;
        }
        // v1.6 §2.10: *Sous-menu*, then *Définir…* (« Sélectionner un menu »).
        Some(Kind::Submenu) if r.kind != Kind::Submenu => {
            r.kind = Kind::Submenu;
            r.command = 0;
            r.name = None;
            e.pick = Some(None);
        }
        Some(Kind::Separator) => {
            r.kind = Kind::Separator;
            r.command = 0;
            r.name = None;
            r.link = None;
        }
        _ => {}
    }
    let sub = r.kind == Kind::Submenu;
    let cmd = r.kind == Kind::Command;
    let mut based = r.command != 0;
    let br = at(o, [299.0, 287.0, 228.0, 18.0]);
    check_fit(ui, br, t("Based on existing command"), &mut based, cmd);
    if !based {
        r.command = 0;
    }
    // *Définir…*: the command (*Spécifier une commande FileMaker*), or the
    // sub-menu's menu (« Sélectionner un menu »).
    let on = (cmd && based) || (sub && !locked);
    let define = wpf::button(
        ui,
        at(o, [662.0, 281.0, 75.0, 22.0]),
        t("Define…"),
        on,
        false,
    );
    if define.clicked() && sub {
        e.pick = Some(r.link.as_ref().map(|l| l.0));
    } else if (define.clicked() && cmd) || (based && r.command == 0) {
        e.specify = Some(None);
    }
    let def = r.default_name();
    if let Some((n, _)) = def.as_ref().filter(|_| r.command != 0) {
        let w = 657.0 - 531.0;
        wpf::text_in(ui, at(o, [531.0, 289.0, w, 15.0]), n, n, INK);
    }
    let hint = t("(Provides the default item name, shortcut, enabling and action.)");
    wpf::text_in(ui, at(o, [314.0, 307.0, 423.0, 15.0]), hint, hint, INK);
    let over_label = t("Override default behaviors:");
    wpf::text_in(
        ui,
        at(o, [299.0, 349.0, 360.0, 15.0]),
        over_label,
        over_label,
        INK,
    );
    let mut over = r.name.is_some();
    let nr = at(o, [299.0, 372.0, 121.0, 15.0]);
    check_fit(ui, nr, t("Item Name:"), &mut over, cmd);
    match (over, r.name.is_some()) {
        // M08: a command's default name, `"Copi&er"`.
        (true, false) => {
            let n = mn::command_info(r.command).map_or(String::new(), |(n, _)| n.to_string());
            r.name = Some(format!("\"{n}\""));
        }
        (false, true) => r.name = None,
        _ => {}
    }
    let mut name = r.name.clone().unwrap_or_else(|| {
        def.as_ref()
            .map_or(String::new(), |d| format!("\"{}\"", d.0))
    });
    let name_r = at(o, [436.0, 369.0, 221.0, 22.0]);
    wpf::text_box(ui, name_r, &mut name, "cm_item_name", over);
    if over {
        r.name = Some(name);
    }
    wpf::button(
        ui,
        at(o, [662.0, 369.0, 75.0, 22.0]),
        t("Define…"),
        false,
        false,
    );
    // v1.6 §2.10: *Raccourci clavier* with « Définir un Raccourci ».
    let mut keys_on = r.shortcut.is_some();
    let kr = at(o, [299.0, 401.0, 115.0, 15.0]);
    check_fit(ui, kr, t("Keyboard Shortcut:"), &mut keys_on, cmd);
    if !keys_on {
        r.shortcut = None;
    }
    let ink = if keys_on { INK } else { rgb(0x6D6D6D) };
    let keys_text = match r.keys() {
        k if k.is_empty() => t("<None>").to_string(),
        k => k,
    };
    wpf::text_in(
        ui,
        at(o, [430.0, 401.0, 223.0, 15.0]),
        &keys_text,
        &keys_text,
        ink,
    );
    let keys = wpf::button(
        ui,
        at(o, [662.0, 398.0, 75.0, 22.0]),
        t("Define…"),
        cmd && keys_on,
        false,
    );
    if keys.clicked() || (keys_on && r.shortcut.is_none()) {
        e.keys = Some(r.shortcut);
    }
    // *Action* with « Définir une action de script ».
    let mut act_on = r.action;
    let ar = at(o, [299.0, 431.0, 58.0, 15.0]);
    check_fit(ui, ar, t("Action:"), &mut act_on, cmd);
    if act_on != r.action {
        r.action = act_on;
        r.step = None;
        if act_on {
            e.step = Some(None);
        }
    }
    let act = wpf::button(
        ui,
        at(o, [662.0, 427.0, 75.0, 22.0]),
        t("Define…"),
        cmd && r.action,
        false,
    );
    if act.clicked() {
        e.step = Some(r.step);
    }
    let action = match r.step.and_then(crate::workspace::step_label) {
        Some(n) if r.action => n,
        _ if cmd && (r.action || r.command == 0) => t(DEFAULT_ACTION),
        _ => "",
    };
    let ink = if r.action { INK } else { rgb(0x6D6D6D) };
    let ar = at(o, [373.0, 431.0, 280.0, 40.0]);
    crate::chrome::region(ui, ar, action);
    wpf::ink(ui, o, 373.0, 431.0, action, ink);
    let install = t("Install when (b):");
    wpf::ink(ui, o, 299.0, 480.0, install, INK);
    let ir = at(o, [386.0, 476.0, 271.0, 22.0]);
    wpf::text_box(ui, ir, &mut r.install, install, true);
    wpf::button(
        ui,
        at(o, [662.0, 476.0, 75.0, 22.0]),
        t("Define…"),
        false,
        false,
    );
    if before != state(r) {
        r.changed = true;
    }
}

/// « Définir un Raccourci » (§2.10): the keys are pressed (a letter or a
/// digit with its modifiers), then OK.
fn shortcut_dialog(ctx: &egui::Context, e: &mut Edit) {
    let Some(mut keys) = e.keys else { return };
    let pressed = ctx.input(|i| {
        i.events.iter().find_map(|ev| match ev {
            egui::Event::Key {
                key,
                pressed: true,
                modifiers,
                ..
            } => {
                let c = key
                    .name()
                    .chars()
                    .next()
                    .filter(|_| key.name().len() == 1)?;
                let mut m = 0;
                for (on, bit) in [
                    (modifiers.command, mn::modifier::CTRL),
                    (modifiers.alt, mn::modifier::ALT),
                    (modifiers.shift, mn::modifier::SHIFT),
                ] {
                    if on {
                        m |= bit;
                    }
                }
                c.is_ascii_alphanumeric()
                    .then(|| (c.to_ascii_uppercase() as u8, m))
            }
            _ => None,
        })
    });
    if pressed.is_some() {
        keys = pressed;
    }
    let item = e
        .sel
        .and_then(|i| e.rows.get(i))
        .map(Row::label)
        .unwrap_or_default();
    let mut ok = None;
    let shut = wpf::dialog(
        ctx,
        "cm_define_shortcut",
        t("Specify Shortcut"),
        [390.0, 133.0],
        |ui| {
            // VIS-88: capture pixels.
            let o = wpf::origin(ui);
            let intro = t(
                "Press Ctrl and another key to set the shortcut for this menu item. You can also include Shift and Alt.",
            );
            let shown = t(
                "Press Ctrl and another key to set the shortcut for this menu item.
You can also include Shift and Alt.",
            );
            wpf::para_lines(ui, at(o, [11.0, 42.0, 357.0, 30.0]), intro, shown);
            let keys_text = keys
                .and_then(|(k, m)| mn::shortcut_text(k, m))
                .unwrap_or_default();
            for (y, w, label, value) in [
                (79.0, 105.0, t("Menu Item:"), item.as_str()),
                (99.0, 89.0, t("Shortcut:"), keys_text.as_str()),
            ] {
                crate::chrome::region(ui, at(o, [29.0, y, w, 22.0]), label);
                wpf::text(ui, o, 29.0, y + 4.0, label, INK);
                let r = at(o, [138.0, y, 234.0, 22.0]);
                if y < 90.0 {
                    crate::chrome::region(ui, r, value);
                    wpf::text(ui, o, 138.0, y + 4.0, value, INK);
                } else {
                    crate::chrome::region(ui, r, "texte");
                    wpf::ink(ui, o, 138.0, y + 4.0, value, INK);
                }
            }
            if wpf::button(
                ui,
                at(o, [11.0, 130.0, 75.0, 22.0]),
                t("Clear"),
                true,
                false,
            )
            .clicked()
            {
                keys = None;
            }
            ok = pick_cancel(ui, o, [224.0, 130.0], "OK", keys.is_some(), false);
        },
    );
    e.keys = Some(keys);
    match ok.or(shut.then_some(false)) {
        Some(true) => {
            e.keys = None;
            if let Some(r) = e.sel.and_then(|i| e.rows.get_mut(i)) {
                r.shortcut = keys;
                r.changed = true;
            }
        }
        Some(false) => e.keys = None,
        None => {}
    }
}

/// « Définir une action de script » (§2.10): the script steps; OK keeps
/// the action checked (🔸 the step itself is not stored).
fn action_dialog(ctx: &egui::Context, e: &mut Edit) {
    let Some(mut pick) = e.step else { return };
    let mut ok = None;
    let shut = wpf::dialog(
        ctx,
        "cm_define_action",
        t("Specify Script Step Action"),
        [360.0, 420.0],
        |ui| {
            // Client coordinates (the title bar is above them).
            let o = ui.max_rect().min;
            wpf::list_box(ui, at(o, [12.0, 12.0, 336.0, 356.0]), rgb(0xB7D9ED));
            let r = at(o, [14.0, 14.0, 332.0, 352.0]);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
            egui::ScrollArea::vertical()
                .id_salt("cm_steps")
                .auto_shrink(false)
                .show(&mut child, |ui| {
                    for id in crate::workspace::palette_steps() {
                        let Some(name) = crate::workspace::step_label(id) else {
                            continue;
                        };
                        let text = egui::RichText::new(name).color(ROW_INK);
                        if ui.selectable_label(pick == Some(id), text).clicked() {
                            pick = Some(id);
                        }
                    }
                });
            ok = ok_cancel(ui, o, 176.0, 384.0);
        },
    );
    e.step = Some(pick);
    let row = e.sel.and_then(|i| e.rows.get_mut(i));
    match (ok.or(shut.then_some(false)), row) {
        (Some(true), Some(r)) => {
            r.action = true;
            r.step = pick;
            r.changed = true;
            e.step = None;
        }
        (Some(_), _) => e.step = None,
        (None, _) => {}
    }
}

/// Where a standard command normally appears (§2.8).
fn appears_on(command: u32) -> &'static str {
    use mn::cmd::*;
    if let Some(b) = mn::STANDARD_BASES
        .iter()
        .find(|b| b.items.iter().any(|i| i.3 == command))
    {
        return b.name;
    }
    match command {
        FIND_REPLACE | FIND_AGAIN | REPLACE_FIND_AGAIN | FIND_SELECTED => "Rechercher et remplacer",
        CHECK_SELECTION | CHECK_RECORD | CHECK_ALL | CORRECT_WORD | DICTIONARIES
        | USER_DICTIONARY => "Orthographe",
        _ => "Edition",
    }
}

/// A list of two columns (VIS-89, VIS-90): its frame named `name` at
/// `list` (capture pixels from `o`), the header, then 19 px rows at a
/// 20 px pitch named « <first> <second> », scrolled. Sets `pick`.
fn column_list<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    o: egui::Pos2,
    list: [f32; 4],
    name: &str,
    (titles, split): ([&str; 2], f32),
    rows: &[(T, String, String)],
    pick: &mut Option<T>,
) {
    let [x, y, w, h] = list;
    let frame = at(o, list);
    wpf::list_box(ui, frame, rgb(0xB7D9ED));
    crate::chrome::region(ui, frame, name);
    let columns = [
        (x + 4.0, split, titles[0]),
        (x + 4.0 + split, w - 25.0 - split, titles[1]),
    ];
    wpf::header(ui, o, [x + 4.0, y + 2.0, w - 25.0, 20.0], &columns);
    let inner = at(o, [x + 2.0, y + 22.0, w - 4.0, h - 24.0]);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
    child.set_clip_rect(inner.intersect(ui.clip_rect()));
    egui::ScrollArea::vertical()
        .id_salt(("cm_column_list", name))
        .auto_shrink(false)
        .show(&mut child, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            for (id, a, b) in rows {
                let size = egui::vec2(w - 21.0, 20.0);
                let (rr, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let rr = rr.with_max_y(rr.bottom() - 1.0);
                if *pick == Some(*id) {
                    fill_selected(ui, rr);
                }
                let o = rr.min;
                let mut hit = wpf::named_row(ui, rr, &format!("{a} {b}")).clicked();
                // The cells' text cut 5 px inside their zones (VIS-90).
                let (wa, wb) = (split - 17.0, w - 36.0 - split);
                hit |= wpf::cell_dots(ui, at(o, [10.0, 2.0, wa, 15.0]), wa, a, ROW_INK).clicked();
                let xb = split + 10.0;
                hit |= wpf::cell_dots(ui, at(o, [xb, 2.0, wb, 15.0]), wb, b, ROW_INK).clicked();
                if hit {
                    *pick = Some(*id);
                }
            }
        });
}

/// *Spécifier une commande FileMaker* (§2.1, VIS-89): every known
/// command by name with « Apparaît normalement sur »; *Sélectionner*
/// sets the selected row's command.
fn specify_dialog(ctx: &egui::Context, e: &mut Edit) {
    let Some(mut pick) = e.specify else { return };
    let mut rows: Vec<(u32, String, String)> = mn::STANDARD_COMMANDS
        .iter()
        .map(|&(id, name, _)| (id, name.replace('&', ""), appears_on(id).to_string()))
        .collect();
    rows.sort_by_key(|r| r.1.to_lowercase());
    let mut ok = None;
    let shut = wpf::dialog(
        ctx,
        "specify_fm_command",
        t("Specify FileMaker Command"),
        [504.0, 292.0],
        |ui| {
            let o = wpf::origin(ui);
            let intro = t(
                "Select a standard FileMaker command to provide default behavior for the menu item.",
            );
            let shown = t(
                "Select a standard FileMaker command to provide default behavior for the\nmenu item.",
            );
            wpf::para_lines(ui, at(o, [11.0, 36.0, 451.0, 30.0]), intro, shown);
            let titles = [t("Command"), t("Normally Appears On")];
            let name = t("Command list");
            column_list(
                ui,
                o,
                [13.0, 73.0, 480.0, 207.0],
                name,
                (titles, 200.0),
                &rows,
                &mut pick,
            );
            ok = pick_cancel(ui, o, [338.0, 294.0], t("Select"), pick.is_some(), false);
        },
    );
    e.specify = Some(pick);
    match ok.or(shut.then_some(false)) {
        Some(true) => {
            e.specify = None;
            if let (Some(c), Some(r)) = (pick, e.sel.and_then(|i| e.rows.get_mut(i))) {
                r.command = c;
                r.changed = true;
            }
        }
        Some(false) => e.specify = None,
        None => {}
    }
}

/// « Sélectionner un menu » (§2.9, VIS-90): one row per menu, its name
/// and title; returns the menu chosen on *Sélectionner*. Its + and −
/// stay greyed (no rule for them in SCH-08).
fn pick_menu_dialog(
    ctx: &egui::Context,
    rows: &[(u32, String, String)],
    state: &mut Option<Option<u32>>,
) -> Option<u32> {
    let mut pick = (*state)?;
    let mut ok = None;
    let shut = wpf::dialog(
        ctx,
        "select_a_menu",
        t("Select a Menu"),
        [442.0, 294.0],
        |ui| {
            let o = wpf::origin(ui);
            let label = t("Select a menu to use:");
            wpf::ink(ui, o, 11.0, 44.0, label, INK);
            let titles = [t("Menu Name"), t("Display Title")];
            column_list(
                ui,
                o,
                [11.0, 61.0, 421.0, 217.0],
                label,
                (titles, 140.0),
                rows,
                &mut pick,
            );
            for (x, name, sign) in [(11.0, t("New"), true), (34.0, t("Delete"), false)] {
                let r = at(o, [x, 279.0, 22.0, 22.0]);
                wpf::bare_button(ui, r, name, false);
                let (c, p) = (r.center(), ui.painter());
                let s = Stroke::new(1.0, rgb(0xC9C9C9));
                p.hline(
                    egui::Rangef::new(c.x - 5.0, c.x + 5.0),
                    c.y.floor() + 0.5,
                    s,
                );
                if sign {
                    let x = c.x.floor() + 0.5;
                    p.vline(x, egui::Rangef::new(c.y - 5.0, c.y + 5.0), s);
                }
            }
            ok = pick_cancel(ui, o, [277.0, 291.0], t("Select"), pick.is_some(), false);
        },
    );
    *state = Some(pick);
    match ok.or(shut.then_some(false)) {
        Some(true) => {
            *state = None;
            pick
        }
        Some(false) => {
            *state = None;
            None
        }
        None => None,
    }
}

/// OK (the default) and *Annuler* from `(x, y)`, 75 × 22 px, 81 px
/// apart: `Some(true)` for OK.
fn ok_cancel(ui: &egui::Ui, o: egui::Pos2, x: f32, y: f32) -> Option<bool> {
    pick_cancel(ui, o, [x, y], "OK", true, true)
}

/// `ok` (enabled if `on`, the default if `default`) and *Annuler*.
fn pick_cancel(
    ui: &egui::Ui,
    o: egui::Pos2,
    [x, y]: [f32; 2],
    ok: &str,
    on: bool,
    default: bool,
) -> Option<bool> {
    if wpf::button(ui, at(o, [x, y, 75.0, 22.0]), ok, on, default).clicked() {
        return Some(true);
    }
    let cancel = wpf::button(
        ui,
        at(o, [x + 81.0, y, 75.0, 22.0]),
        t("Cancel"),
        true,
        false,
    );
    cancel.clicked().then_some(false)
}

const STD: [mn::StandardBase; 2] = mn::STANDARD_BASES;

fn calc(source: Vec<u8>) -> fmstore::scripts::Calc {
    let exec = fmp12::calc::compiled(&source).unwrap_or_else(|_| source.clone());
    fmstore::scripts::Calc { source, exec }
}

fn fill_selected(ui: &egui::Ui, r: egui::Rect) {
    ui.painter().rect_filled(r, 0.0, rgb(0xDFF5FF));
    ui.painter()
        .rect_stroke(r, 0.0, Stroke::new(1.0, rgb(0x98DDFB)), Inside);
}

#[derive(Clone, Copy)]
enum Click {
    Ok,
    Edit,
    /// *Menus par défaut du fichier* changed to this set.
    Default(u32),
    /// §2.9 *Dupliquer* / *Supprimer* on this set.
    Duplicate(u32),
    Delete(u32),
}

/// The two tabs, *Menus par défaut du fichier*, OK and *Annuler* (VIS-85,
/// VIS-86: capture pixels from [`wpf::origin`]).
fn main_page(ui: &mut egui::Ui, dlg: &mut Dialog) -> Option<Click> {
    let o = wpf::origin(ui);
    let labels = [t("Custom Menu Sets"), t("Custom Menus")];
    crate::chrome::region(ui, at(o, [11.0, 41.0, 600.0, 416.0]), "onglets");
    let page = at(o, [11.0, 62.0, 600.0, 395.0]);
    if let Some(i) = wpf::tabs(ui, o, 13.0, 41.0, &labels, dlg.tab, page) {
        dlg.tab = i;
    }
    let mut click = if dlg.tab == 0 {
        sets_tab(ui, o, dlg)
    } else {
        list(ui, o, dlg)
    };
    if let Some(e) = &dlg.error {
        wpf::text(ui, o, 336.0, 426.0, e, rgb(0xC00000));
    }
    let names: Vec<(u32, &str, bool)> = dlg
        .sets
        .iter()
        .map(|s| (s.0, s.1.as_str(), s.0 == dlg.default_set))
        .collect();
    let current = names
        .iter()
        .find(|n| n.2)
        .map_or(String::new(), |n| n.1.to_string());
    let label = t("Default menu set for this file:");
    wpf::ink(ui, o, 11.0, 483.0, label, INK);
    let r = at(o, [171.0, 479.0, 195.0, 22.0]);
    crate::chrome::region(ui, r, label);
    if let Some(set) = wpf::combo(ui, r, "cm_default_set", &current, true, &names)
        && set != dlg.default_set
    {
        click = Some(Click::Default(set));
    }
    // §2.9: greyed in every state tried (🔸 what it does).
    let b = |x: f32, w: f32, s: &str, on: bool, default: bool| {
        wpf::button(ui, at(o, [x, 479.0, w, 22.0]), s, on, default)
    };
    b(371.0, 80.0, t("Update"), false, false);
    if b(456.0, 75.0, "OK", true, false).clicked() {
        click = Some(Click::Ok);
    }
    // Each change is already written (see the module): *Annuler* closes,
    // as the close box does.
    if b(536.0, 75.0, t("Cancel"), true, false).clicked() {
        click = Some(Click::Ok);
    }
    click
}

/// The count, *Afficher par* (one order: creation) and the list's frame
/// and header (VIS-85, VIS-86).
fn list_top(
    ui: &mut egui::Ui,
    o: egui::Pos2,
    name: &str,
    n: usize,
    by_x: f32,
    columns: &[(f32, f32, &str)],
) {
    let count = format!("{n} {}", t("item(s)"));
    crate::chrome::region(ui, at(o, [24.0, 110.0, 178.0, 23.0]), &count);
    wpf::text(ui, o, 24.0, 114.0, &count, INK);
    let view_by = t("View by:");
    wpf::ink_right(ui, o, by_x - 8.0, 114.0, view_by);
    let r = at(o, [by_x, 110.0, 597.0 - by_x, 21.0]);
    crate::chrome::region(ui, r, view_by);
    let order = t("creation order");
    wpf::combo(ui, r, "cm_view_by", order, true, &[((), order, true)]);
    let frame = at(o, [24.0, 136.0, 573.0, 275.0]);
    wpf::list_box(ui, frame, rgb(0x828790));
    crate::chrome::region(ui, frame, name);
    wpf::header(ui, o, [28.0, 138.0, 565.0, 20.0], columns);
}

/// A list row from y `y`: its ⬍ handle, then its cells `(x, w, text)`;
/// named « Réorganiser <first cell> » as WPF names it. Clicked?
fn list_row(ui: &egui::Ui, o: egui::Pos2, y: f32, on: bool, cells: &[(f32, f32, &str)]) -> bool {
    let rr = at(o, [26.0, y, 569.0, 20.0]);
    if on {
        fill_selected(ui, rr);
    }
    let name = format!("{} {}", t("Reorder"), cells[0].2);
    let mut hit = wpf::named_row(ui, rr, &name).clicked();
    wpf::handle(ui, at(o, [30.0, y + 2.0, 16.0, 16.0]), INK);
    for &(x, w, s) in cells {
        hit |= wpf::cell(ui, at(o, [x, y + 2.0, w, 15.0]), w, s, ROW_INK).clicked();
    }
    hit
}

/// The *Jeux de menus personnalisés* tab (§2.1, §2.9).
fn sets_tab(ui: &mut egui::Ui, o: egui::Pos2, dlg: &mut Dialog) -> Option<Click> {
    let intro = t(
        "Menu sets are collections of custom menus. A custom menu set can be used in place of FileMaker's standard menu set in your database solution.",
    );
    wpf::para_lines(ui, at(o, [24.0, 74.0, 545.0, 30.0]), intro, intro);
    let head = t("Menus/Comments (Click to toggle)");
    let columns = [(28.0, 180.0, t("Menu Set Name")), (208.0, 383.0, head)];
    list_top(ui, o, t("Menu sets"), dlg.sets.len(), 450.0, &columns);
    let toggle = at(o, [208.0, 138.0, 383.0, 20.0]);
    if ui
        .interact(
            toggle,
            ui.scope_id().with("cm_toggle"),
            egui::Sense::click(),
        )
        .clicked()
    {
        dlg.comments ^= true;
    }
    for (i, (id, name, comment)) in dlg.sets.iter().enumerate() {
        let y = 158.0 + 20.0 * i as f32;
        if y > 390.0 {
            break;
        }
        let second = dlg.set_column(*id, comment);
        let cells = [
            (48.0, 147.0, name.as_str()),
            (216.0, 369.0, second.as_str()),
        ];
        if list_row(ui, o, y, dlg.set_selected == Some(*id), &cells) {
            dlg.set_selected = Some(*id);
        }
    }
    let b = |x: f32, s: &str, on: bool, default: bool| {
        wpf::button(ui, at(o, [x, 422.0, 72.0, 22.0]), s, on, default)
    };
    if b(24.0, t("Create…"), true, true).clicked() {
        dlg.error = None;
        dlg.set_edit = Some(SetEdit {
            id: None,
            name: "Nouveau jeu de menus".to_string(),
            comment: String::new(),
            menus: Vec::new(),
            sel: None,
            pick: None,
        });
    }
    // Greyed until a custom set is selected (🔸 with the standard set).
    let custom = dlg
        .set_selected
        .filter(|&s| s > mn::STANDARD_SET && dlg.sets.iter().any(|x| x.0 == s));
    if b(101.0, t("Edit…"), custom.is_some(), false).clicked()
        && let Some(id) = custom
        && let Some(d) = dlg.doc_set(id)
    {
        dlg.error = None;
        dlg.set_edit = Some(d);
    }
    let dup = b(177.0, t("Duplicate"), custom.is_some(), false).clicked();
    let del = b(254.0, t("Delete"), custom.is_some(), false).clicked();
    let click = match custom? {
        id if dup => Click::Duplicate(id),
        id if del => Click::Delete(id),
        _ => return None,
    };
    dlg.error = None;
    Some(click)
}

/// The *Menus personnalisés* tab: the list, *Créer…*, *Modifier…*;
/// *Dupliquer* and *Supprimer* greyed (no rule for them in SCH-08).
fn list(ui: &mut egui::Ui, o: egui::Pos2, dlg: &mut Dialog) -> Option<Click> {
    let intro = t(
        "Custom menus are used in menu sets. Start with an empty menu or a copy of a standard FileMaker menu.",
    );
    let shown = t(
        "Custom menus are used in menu sets. Start with an empty menu or a copy
of a standard FileMaker menu.",
    );
    wpf::para_lines(ui, at(o, [24.0, 74.0, 567.0, 30.0]), intro, shown);
    let columns = [
        (28.0, 145.0, t("Menu Name")),
        (173.0, 145.0, t("Display Title")),
        (
            318.0,
            273.0,
            t("Used in Menu Sets/Comments (Click to toggle)"),
        ),
    ];
    list_top(ui, o, t("Custom Menus"), dlg.menus.len(), 453.0, &columns);
    for (i, (id, name, title)) in dlg.menus.iter().enumerate() {
        let y = 158.0 + 20.0 * i as f32;
        if y > 390.0 {
            break;
        }
        let sets: Vec<&str> = dlg
            .set_menus
            .iter()
            .filter(|s| s.1.contains(id))
            .filter_map(|s| dlg.sets.iter().find(|x| x.0 == s.0))
            .map(|s| s.1.as_str())
            .collect();
        let sets = sets.join(", ");
        let cells = [
            (48.0, 119.0, name.as_str()),
            (175.0, 139.0, title.as_str()),
            (320.0, 267.0, sets.as_str()),
        ];
        if list_row(ui, o, y, dlg.selected == Some(*id), &cells) {
            dlg.selected = Some(*id);
        }
    }
    let b = |x: f32, s: &str, on: bool, default: bool| {
        wpf::button(ui, at(o, [x, 422.0, 72.0, 22.0]), s, on, default)
    };
    if b(24.0, t("Create…"), true, true).clicked() {
        dlg.error = None;
        dlg.create = Some(Create {
            standard: true,
            pick: 0,
        });
    }
    let sel = dlg
        .selected
        .is_some_and(|s| dlg.menus.iter().any(|m| m.0 == s));
    let edit = b(101.0, t("Edit…"), sel, false).clicked();
    b(178.0, t("Duplicate"), false, false);
    b(255.0, t("Delete"), false, false);
    edit.then_some(Click::Edit)
}

impl Dialog {
    /// The set editor on stored set `id`.
    fn doc_set(&self, id: u32) -> Option<SetEdit> {
        let (_, name, comment) = self.sets.iter().find(|s| s.0 == id)?;
        Some(SetEdit {
            id: Some(id),
            name: name.clone(),
            comment: comment.clone(),
            menus: self.set_menus.iter().find(|s| s.0 == id)?.1.clone(),
            sel: None,
            pick: None,
        })
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    fn dlg(h: &Harness<'_, App>) -> Dialog {
        h.ctx.data(|m| m.get_temp::<Dialog>(dialog_id())).unwrap()
    }

    fn put(h: &mut Harness<'_, App>, d: Dialog) {
        h.ctx.data_mut(|m| m.insert_temp(dialog_id(), d));
        h.run_steps(2);
    }

    fn click_last(h: &mut Harness<'_, App>, label: &str) {
        h.get_all_by_label(label).last().unwrap().click();
        h.run_steps(2);
    }

    /// The item type drop-down set to `kind`.
    fn pick_kind(h: &mut Harness<'_, App>, kind: &str) {
        h.get_by_value(t("Command")).click();
        h.run_steps(2);
        h.get_all_by_label(kind).last().unwrap().click();
        h.run_steps(2);
    }

    fn opened() -> Harness<'static, App> {
        let mut app = App::default();
        app.open("cm".into(), fmp12::schema_edit::new_file("cm").unwrap());
        let mut h = crate::ui_tests::harness_for(app);
        h.run_steps(2);
        let ctx = h.ctx.clone();
        h.state_mut().open_custom_menus(&ctx);
        h.run_steps(2);
        h
    }

    /// v1.4 §2.5, CM10 through egui's input: *Créer…* starts from a
    /// standard menu by default; *Edition* gives « Edition Copie », its
    /// 16 items; *Ignorer le titre* offers `"&Edition"`; *Recherche* off
    /// and the title overridden give key `02` = `0000000300000029`.
    #[test]
    fn edition_copy_through_the_dialog() {
        let mut h = opened();
        h.get_by_label(t("Create…")).click();
        h.run_steps(2);
        let c = dlg(&h).create.unwrap();
        assert!(c.standard, "« Commencer avec un menu standard » by default");
        let mut d = dlg(&h);
        d.create.as_mut().unwrap().pick = mn::CREATE_LIST
            .iter()
            .position(|n| *n == "Edition")
            .unwrap();
        put(&mut h, d);
        click_last(&mut h, "OK");
        let e = dlg(&h).edit.expect("the editor opens on the new menu");
        assert_eq!(
            (
                e.name.as_str(),
                e.title.as_str(),
                e.override_title,
                e.labels().len()
            ),
            ("Edition Copie", "\"&Edition\"", false, 16)
        );
        assert_eq!(e.labels()[4], "Copier    Ctrl+C");
        h.get_by_label(t("Override:")).click();
        h.run_steps(2);
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, t("Find"))
            .click();
        h.run_steps(2);
        click_last(&mut h, "OK");
        assert!(dlg(&h).edit.is_none(), "{:?}", dlg(&h).error);
        let d = h.state().doc.as_ref().unwrap();
        let m = mn::read_menus(d.file.bytes()).unwrap().remove(&25).unwrap();
        let hex: String = m
            .options
            .unwrap()
            .iter()
            .map(|b| format!("{b:02X}"))
            .collect();
        assert_eq!(hex, "0000000300000029", "CM10 02");
        assert_eq!(m.name, "Edition Copie", "CM10 10");
        assert_eq!(
            m.title.as_ref().and_then(mn::constant_value).as_deref(),
            Some("&Edition"),
            "CM10 01"
        );
        // SCH-08 v1.5 §2.8: byte 3 `70`, `30` for the two sub-menus, `40`
        // for *Réglages…*; the items not edited are not rewritten.
        let b3: Vec<u8> = m.items.iter().map(|i| i.bytes[3]).collect();
        assert_eq!(b3.len(), 16);
        assert_eq!((b3[10], b3[11], b3[15]), (0x30, 0x30, 0x40));
        assert!(b3[..10].iter().all(|&b| b == 0x70), "{b3:?}");
        assert_eq!(
            dlg(&h).menus,
            [(25, "Edition Copie".into(), "\"&Edition\"".into())]
        );
        assert!(h.state().dirty);
    }

    /// GAPS B8, §2.2 / §2.3 through the dialogs: an empty menu `MM`, its
    /// items `It1`, a separator and *Copier* made in the item editor
    /// (*Spécifier une commande FileMaker*), then set `MS1` = `MM` +
    /// `[Fenêtre]` made on the *Jeux de menus personnalisés* tab, and the
    /// file default set changed (§2.4).
    #[test]
    fn items_and_set_through_the_dialogs() {
        let mut h = opened();
        h.get_by_label(t("Create…")).click();
        h.run_steps(2);
        h.get_by_label(t("Start with an empty menu")).click();
        h.run_steps(2);
        click_last(&mut h, "OK");
        let mut d = dlg(&h);
        let e = d.edit.as_mut().expect("the editor opens on the new menu");
        assert_eq!((e.id, e.rows.len()), (25, 0));
        e.name = "MM".into();
        put(&mut h, d);
        // Three new items: « <inconnu> » each.
        for _ in 0..3 {
            click_last(&mut h, t("Create"));
        }
        assert_eq!(dlg(&h).edit.unwrap().labels(), ["<inconnu>"; 3]);
        // Item 1: its name overridden, `"It1"`.
        let mut d = dlg(&h);
        d.edit.as_mut().unwrap().sel = Some(0);
        put(&mut h, d);
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, t("Item Name:"))
            .click();
        h.run_steps(2);
        let mut d = dlg(&h);
        d.edit.as_mut().unwrap().rows[0].name = Some("\"It1\"".into());
        d.edit.as_mut().unwrap().sel = Some(1);
        put(&mut h, d);
        // Item 2: a separator.
        pick_kind(&mut h, t("Separator"));
        // Item 3: *Copier* from *Spécifier une commande FileMaker*.
        let mut d = dlg(&h);
        d.edit.as_mut().unwrap().sel = Some(2);
        put(&mut h, d);
        h.get_by_label(t("Based on existing command")).click();
        h.run_steps(2);
        // *Copier* picked (the list is sorted by name, scrolled).
        let mut d = dlg(&h);
        d.edit.as_mut().unwrap().specify = Some(Some(mn::cmd::COPY));
        put(&mut h, d);
        h.run_steps(2);
        click_last(&mut h, t("Select"));
        let e = dlg(&h).edit.unwrap();
        assert!(e.specify.is_none());
        assert_eq!(e.labels(), ["It1", "-", "Copier    Ctrl+C"]);
        click_last(&mut h, "OK");
        assert!(dlg(&h).edit.is_none(), "{:?}", dlg(&h).error);
        let bytes = h.state().doc.as_ref().unwrap().file.bytes().to_vec();
        let m = mn::read_menus(&bytes).unwrap().remove(&25).unwrap();
        let rows: Vec<(bool, u8, u32)> = m
            .items
            .iter()
            .map(|i| (i.separator(), i.bytes[3], i.command()))
            .collect();
        assert_eq!(
            rows,
            [(false, 0x41, 0), (true, 0x40, 0), (false, 0x40, mn::COPY)],
            "§2.3 bytes 0, 3, 4–7"
        );
        assert_eq!(
            m.items[0]
                .name
                .as_ref()
                .and_then(mn::constant_value)
                .as_deref(),
            Some("It1")
        );

        // The sets tab: *Créer…* opens « Nouveau jeu de menus ».
        h.get_by_role_and_label(egui::accesskit::Role::Tab, t("Custom Menu Sets"))
            .click();
        h.run_steps(2);
        assert_eq!(dlg(&h).tab, 0);
        h.get_by_label(t("Create…")).click();
        h.run_steps(2);
        let mut d = dlg(&h);
        let s = d.set_edit.as_mut().unwrap();
        assert_eq!(s.name, "Nouveau jeu de menus");
        s.name = "MS1".into();
        s.comment = "k1".into();
        put(&mut h, d);
        for id in [25, 3] {
            h.get_by_label(t("Add…")).click();
            h.run_steps(2);
            let mut d = dlg(&h);
            d.set_edit.as_mut().unwrap().pick = Some(Some(id));
            put(&mut h, d);
            click_last(&mut h, t("Select"));
        }
        assert_eq!(dlg(&h).set_edit.unwrap().menus, [25, 3]);
        click_last(&mut h, "OK");
        let d = dlg(&h);
        assert!(d.set_edit.is_none(), "{:?}", d.error);
        assert_eq!(d.set_selected, Some(2));
        let bytes = h.state().doc.as_ref().unwrap().file.bytes().to_vec();
        let set = mn::read_menu_sets(&bytes).unwrap().remove(&2).unwrap();
        assert_eq!(
            (
                set.name.as_str(),
                set.comment.as_str(),
                set.menus.as_slice()
            ),
            ("MS1", "k1", &[25, 3][..]),
            "M05"
        );
        // §2.4: the bottom pop-up writes key 40/01/18.
        assert_eq!(dlg(&h).default_set, 1);
        h.state_mut()
            .write_file(|b| mn::write_default_set(b, 2, Default::default()))
            .unwrap();
        let bytes = h.state().doc.as_ref().unwrap().file.bytes().to_vec();
        assert_eq!(mn::read_default_set(&bytes).unwrap(), 2);
        // *Modifier…* reopens the set with its menus.
        h.get_by_label(t("Edit…")).click();
        h.run_steps(2);
        let s = dlg(&h).set_edit.expect("the set editor");
        assert_eq!((s.id, s.menus), (Some(2), vec![25, 3]));
    }

    /// SCH-08 v1.6 §2.9 (CM20–CM22) through the dialog: the second column
    /// lists `[Fenêtre]`, its header switches to `k1`; *Dupliquer* adds
    /// `S1 Copie` (« 3 élément(s) »); deleting the file's default set puts
    /// it back to the standard set at once; *Mettre à jour* greyed.
    #[test]
    fn sets_tab_v16() {
        let mut h = opened();
        let (who, st) = (fmp12::save::AUTHOR, fmstore::update::Layout::default());
        h.state_mut()
            .write_file(|b| mn::create_menu_set(b, "S1", "k1", &[3], who, st).map(|_| ()))
            .unwrap();
        let mut d = dlg(&h);
        h.state().read_custom_menus(&mut d);
        d.tab = 0;
        d.set_selected = Some(2);
        put(&mut h, d);
        assert_eq!(dlg(&h).set_column(2, "k1"), "[Fenêtre]", "CM20");
        assert_eq!(dlg(&h).set_column(1, ""), "", "the standard set");
        h.get_by_label(t("Menus/Comments (Click to toggle)"))
            .click();
        h.run_steps(2);
        assert_eq!(dlg(&h).set_column(2, "k1"), "k1", "CM20 toggled");
        assert!(
            h.get_by_label(t("Update")).accesskit_node().is_disabled(),
            "CM24"
        );
        h.get_by_label(t("Duplicate")).click();
        h.run_steps(2);
        let d = dlg(&h);
        assert_eq!(d.error, None);
        assert_eq!(
            (d.sets.len(), d.sets[2].1.as_str(), d.set_selected),
            (3, "S1 Copie", Some(3)),
            "CM21"
        );
        assert!(h.get_all_by_label(&format!("3 {}", t("item(s)"))).count() > 0);
        // CM22: the copy is the file default; deleted at once.
        h.state_mut()
            .write_file(|b| mn::write_default_set(b, 3, Default::default()))
            .unwrap();
        assert_eq!(h.state().engine.as_ref().unwrap().default_menu_set, 3);
        h.get_by_label(t("Delete")).click();
        h.run_steps(2);
        let d = dlg(&h);
        assert_eq!((d.sets.len(), d.set_selected), (2, None));
        let bytes = h.state().doc.as_ref().unwrap().file.bytes().to_vec();
        assert_eq!(mn::read_default_set(&bytes).unwrap(), 1, "CM22 0101");
        assert_eq!(h.state().engine.as_ref().unwrap().default_menu_set, 1);
    }

    /// SCH-08 v1.7 §2.12: two new empty menus are `Sans titre` and
    /// `Sans titre 2`; *Mettre à jour* is greyed with only the standard set.
    #[test]
    fn empty_menu_names_v17() {
        let mut h = opened();
        assert!(h.get_by_label(t("Update")).accesskit_node().is_disabled());
        assert_eq!(h.state_mut().create_custom_menu(None), Ok(25));
        assert_eq!(h.state_mut().create_custom_menu(None), Ok(26));
        let bytes = h.state().doc.as_ref().unwrap().file.bytes().to_vec();
        let all = mn::read_menus(&bytes).unwrap();
        assert_eq!(all[&25].name, "Sans titre");
        assert_eq!(all[&26].name, "Sans titre 2");
    }

    /// SCH-08 v1.6 §2.10 (CM25, CM26) through the menu editor: the menu's
    /// *Installer si* `7 > 3`, and items with a shortcut (« Définir un
    /// Raccourci »), an action (« Définir une action de script »), a
    /// sub-menu (« Sélectionner un menu »).
    #[test]
    fn item_settings_v16() {
        let mut h = opened();
        // The first empty menu is renamed `MS`.
        assert_eq!(h.state_mut().create_custom_menu(None), Ok(25));
        let mut ms = h.state().begin_edit(25).unwrap();
        ms.name = "MS".into();
        h.state_mut().apply_menu_edit(&ms).unwrap();
        assert_eq!(h.state_mut().create_custom_menu(None), Ok(26));
        let mut d = dlg(&h);
        h.state().read_custom_menus(&mut d);
        d.edit = h.state().begin_edit(26);
        let e = d.edit.as_mut().unwrap();
        e.install = "7 > 3".into();
        put(&mut h, d);
        for _ in 0..3 {
            click_last(&mut h, t("Create"));
        }
        // Item 1: the shortcut box opens « Définir un Raccourci »; the keys
        // pressed are taken.
        let mut d = dlg(&h);
        d.edit.as_mut().unwrap().sel = Some(0);
        put(&mut h, d);
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, t("Keyboard Shortcut:"))
            .click();
        h.run_steps(2);
        assert_eq!(dlg(&h).edit.unwrap().keys, Some(None));
        assert!(capturing(&h.ctx));
        h.key_press_modifiers(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::K,
        );
        h.run_steps(2);
        assert_eq!(dlg(&h).edit.unwrap().keys, Some(Some((0x4B, 5))));
        click_last(&mut h, "OK");
        assert_eq!(dlg(&h).edit.unwrap().labels()[0], "<inconnu>    Ctrl+Maj+K");
        // Item 2: an action.
        let mut d = dlg(&h);
        d.edit.as_mut().unwrap().sel = Some(1);
        put(&mut h, d);
        h.get_by_role_and_label(egui::accesskit::Role::CheckBox, t("Action:"))
            .click();
        h.run_steps(2);
        assert_eq!(dlg(&h).edit.unwrap().step, Some(None));
        click_last(&mut h, "OK");
        assert!(dlg(&h).edit.unwrap().rows[1].action);
        // Item 3: a sub-menu showing menu 25.
        let mut d = dlg(&h);
        d.edit.as_mut().unwrap().sel = Some(2);
        put(&mut h, d);
        pick_kind(&mut h, t("Submenu"));
        let mut d = dlg(&h);
        assert_eq!(d.edit.as_ref().unwrap().pick, Some(None));
        assert!(!d.pick_rows(Some(26)).iter().any(|r| r.0 == 26));
        assert_eq!(d.pick_rows(None)[0].1, "[Format]");
        assert_eq!(d.pick_rows(None)[0].2, "Format");
        d.edit.as_mut().unwrap().pick = Some(Some(25));
        put(&mut h, d);
        click_last(&mut h, t("Select"));
        assert_eq!(
            dlg(&h).edit.unwrap().labels()[2],
            format!("Sans titre {}", t("(Submenu)"))
        );
        click_last(&mut h, "OK");
        assert!(dlg(&h).edit.is_none(), "{:?}", dlg(&h).error);
        let bytes = h.state().doc.as_ref().unwrap().file.bytes().to_vec();
        let m = mn::read_menus(&bytes).unwrap().remove(&26).unwrap();
        assert!(m.install.is_some(), "CM25 41/05/1A/25");
        let got: Vec<(u8, u8, u8, u8, u8, u8)> = m
            .items
            .iter()
            .map(|i| {
                let x = i.bytes;
                (x[0], x[3], x[9], x[11], x[15], x[25])
            })
            .collect();
        assert_eq!(
            got,
            [
                (0, 0x42, 0x4B, 5, 0, 0),
                (0, 0x48, 0, 0, 4, 0),
                (0x40, 0x40, 0, 0, 0, 0x19)
            ],
            "CM26"
        );
    }
}
