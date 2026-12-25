//! SCH-08 v1.1: custom menus (catalogue `41`) and menu sets (catalogue
//! `40`), the menu bar they give, and `Get ( CustomMenuSetName )`.
//!
//! - [`read_menus`] / [`create_menu`] / [`add_menu_item`] /
//!   [`update_menu_item`] / [`remove_menu_item`]: `41/05/<id>` (`10` name, `03` comment, `01`
//!   title calculation, `02` options, `05/<n>` item sub-nodes, `07` the
//!   37-byte item table). Ids 1–24 are the [`STANDARD_MENUS`].
//! - [`read_menu_sets`] / [`create_menu_set`] / [`update_menu_set`]: `40/05/<id>` (`10`, `03`,
//!   `07` the ordered menus). Id 1 is the standard set.
//! - [`name_key`]: the name index key of both catalogues.
//! - [`menu_bar`]: the modelled bar of a set (§2.2), [`custom_menu_set_name`].
//! - The layout's set (field 3) is [`crate::layouts::LayoutEntry::menu_set`]
//!   and [`crate::layouts::set_layout_menu_set`]; 0 is the file's default
//!   set ([`read_default_set`] / [`write_default_set`], key `40/01/18`,
//!   v1.1 §2.4), resolved by [`layout_set`].
//! - v1.6: [`duplicate_menu_set`], [`delete_menu_set`] (§2.9), the menu's
//!   own *Installer si* `41/05/<id>/25` ([`set_menu_install`]), the item's
//!   shortcut, action flag and sub-menu link ([`set_item_overrides`],
//!   [`NewItem::Submenu`], §2.10).
//!
//! Choices, each 🔸 or silent in the spec:
//! - header: `01` name index, `03` keyed by the id (4 bytes), `04` = the
//!   last id (4 bytes, as the spec says; it equalled the count in every
//!   sample), `07/<id 4 bytes>` empty; no `00`; the standard entries 1–24
//!   and set 1 are not written to a file that lacks them;
//! - name index key: `0301`, the REC-03c *Français* weights of the name,
//!   `0302`, then `00 00 00` as SCH-01's keys (the spec's `0000…`);
//! - a calculation node is `04` = `01 00`, `05`, `06` (as SCR-01);
//! - every item gets a sub-node with `25` (*Installer si*, given or `1`),
//!   a separator too; `05/00` is the item count; item sub-node numbers
//!   above 127 are refused (the 37-byte link has room for a 1-byte key);
//! - an entry gets a new `D8` and its `FC` metadata, as other catalogues;
//! - menu names are checked as table names (SCH-01 §2.3) among the
//!   custom menus, set names among the custom sets;
//! - the bar: *Outils* goes before the first *Fenêtre* (its place in the
//!   standard bar), else last, and only with `full_access`; *Quitter*
//!   (Ctrl+Q) ends the first menu unless a menu is titled *Fichier*;
//! - a menu's *Installer si* `1` is not stored (removed when set back);
//! - the shortcut's modifier bits of byte 11 are §2.10's expected ones
//!   (Ctrl `01`, Alt `02`, Maj `04`; only Ctrl+Maj = `05` was seen), and
//!   byte 9 is read as a virtual-key code (`4B` = `K`): letters and
//!   digits only;
//! - the sub-menu id at byte 25 is one byte (as seen): ids above 255 are
//!   refused;
//! - deleting a set removes its `01`, `03`, `07` header entries and keeps
//!   `04` (the last id), so the id is not reused.

use std::collections::BTreeMap;

use crate::occurrences::{lp, take_lp};
use crate::scripts::{Calc, ScriptError, read_cut, write_cut};
use crate::stream::{FullKey, Key};
use crate::tables::{
    Author, ENTRIES, HEADER, Items, Meta, NAME, NAME_INDEX, ORDER_INDEX, TableError, check_name,
    collation_key, commit, get, get_text, id_value, items, join, key_number, marker,
    parse_key_number, read_meta, remove_under, set_text, touch,
};
use crate::text::decode_text;
use crate::tree::ItemKey;
use crate::update::Layout;

/// The menu catalogue `41`.
pub const MENUS: u8 = 0x41;
/// The menu set catalogue `40`.
pub const MENU_SETS: u8 = 0x40;
/// The id of the first custom menu.
pub const FIRST_MENU: u32 = 25;
/// Set 1: *[Menus FileMaker standard]*.
pub const STANDARD_SET: u32 = 1;
/// Its name as the dialogs show it.
pub const STANDARD_SET_NAME: &str = "[Menus FileMaker standard]";
/// The standard menus, ids 1–24 (§2.3), French: the application
/// language's names (LOC-02 §2.4, [`crate::applang`]).
pub const STANDARD_MENUS: [&str; 24] = [
    "Format",
    "Scripts",
    "Fenêtre",
    "Ouvrir fichiers récents",
    "Importer des enregistrements",
    "Enregistrer/Envoyer en",
    "Activer le Modèle",
    "Alignement",
    "Gérer",
    "Rechercher et remplacer",
    "Police",
    "Interligne",
    "Partage",
    "Activer la requête",
    "Activer l'enregistrement",
    "Afficher la fenêtre",
    "Corps",
    "Orthographe",
    "Style",
    "Couleur",
    "Recherches enregistrées",
    "Envoyer",
    "Favoris",
    "Hôtes",
];
/// *Copier* (*Edition*): 57634.
pub const COPY: u32 = 0x0000_E122;

/// v1.5 §2.8: the standard command ids (bytes 4–7 of an item), as the
/// standard menu bar shows them (Browse mode, and *Edition*'s Layout-mode
/// items).
pub mod cmd {
    pub const UNDO: u32 = 49320;
    pub const REDO: u32 = 49321;
    pub const CUT: u32 = 57635;
    pub const COPY: u32 = super::COPY;
    pub const PASTE: u32 = 57637;
    pub const CLEAR: u32 = 57632;
    pub const SELECT_ALL: u32 = 57642;
    pub const EXPORT_FIELD: u32 = 50217;
    pub const PREFERENCES: u32 = 49153;
    pub const BROWSE_MODE: u32 = 49155;
    pub const FIND_MODE: u32 = 49158;
    pub const LAYOUT_MODE: u32 = 49156;
    pub const PREVIEW_MODE: u32 = 49157;
    pub const VIEW_FORM: u32 = 50197;
    pub const VIEW_LIST: u32 = 50198;
    pub const VIEW_TABLE: u32 = 50199;
    pub const TOOLBAR: u32 = 49173;
    pub const CUSTOMIZE_TOOLBAR: u32 = 49322;
    pub const FORMATTING_BAR: u32 = 50204;
    pub const RULER: u32 = 50200;
    pub const ACTUAL_SIZE: u32 = 55821;
    pub const ZOOM_IN: u32 = 49254;
    pub const ZOOM_OUT: u32 = 49255;
    pub const FIND_REPLACE: u32 = 49273;
    pub const FIND_AGAIN: u32 = 49274;
    pub const REPLACE_FIND_AGAIN: u32 = 49276;
    pub const FIND_SELECTED: u32 = 49278;
    pub const CHECK_SELECTION: u32 = 49163;
    pub const CHECK_RECORD: u32 = 49164;
    pub const CHECK_ALL: u32 = 49165;
    pub const CORRECT_WORD: u32 = 49162;
    pub const DICTIONARIES: u32 = 49167;
    pub const USER_DICTIONARY: u32 = 49166;
    pub const COPY_STYLE: u32 = 51407;
    pub const PASTE_STYLE: u32 = 51408;
    pub const REVERT_STYLE: u32 = 51409;
    pub const DUPLICATE: u32 = 49182;
}

/// v1.5 §2.8: each known command's default item name (`&` before the
/// access key where known) and shortcut.
pub const STANDARD_COMMANDS: [(u32, &str, &str); 37] = [
    (cmd::UNDO, "Annuler", "Ctrl+Z"),
    (cmd::REDO, "Rétablir", "Ctrl+Y"),
    (cmd::CUT, "Couper", "Ctrl+X"),
    (cmd::COPY, "Copi&er", "Ctrl+C"),
    (cmd::PASTE, "Coller", "Ctrl+V"),
    (cmd::CLEAR, "Effacer", "Suppr"),
    (cmd::SELECT_ALL, "Tout sélectionner", "Ctrl+A"),
    (cmd::EXPORT_FIELD, "Exporter le contenu de la rubrique…", ""),
    (cmd::PREFERENCES, "Réglages…", ""),
    (cmd::BROWSE_MODE, "Mode Utilisation", "Ctrl+B"),
    (cmd::FIND_MODE, "Mode Recherche", "Ctrl+F"),
    (cmd::LAYOUT_MODE, "Mode Modèle", "Ctrl+L"),
    (cmd::PREVIEW_MODE, "Mode Prévisualisation", "Ctrl+U"),
    (cmd::VIEW_FORM, "Afficher sous forme de formulaire", ""),
    (cmd::VIEW_LIST, "Afficher sous forme de liste", ""),
    (cmd::VIEW_TABLE, "Afficher sous forme de tableau", ""),
    (cmd::TOOLBAR, "Barre d'outils", "Ctrl+Alt+S"),
    (
        cmd::CUSTOMIZE_TOOLBAR,
        "Personnaliser la barre d'outils…",
        "",
    ),
    (cmd::FORMATTING_BAR, "Barre de texte", ""),
    (cmd::RULER, "Règle", ""),
    (cmd::ACTUAL_SIZE, "Taille réelle", ""),
    (cmd::ZOOM_IN, "Agrandir", "F3"),
    (cmd::ZOOM_OUT, "Réduire", "Maj+F3"),
    (cmd::FIND_REPLACE, "Rechercher et remplacer…", ""),
    (cmd::FIND_AGAIN, "Rechercher de nouveau", ""),
    (
        cmd::REPLACE_FIND_AGAIN,
        "Remplacer et poursuivre la recherche",
        "",
    ),
    (cmd::FIND_SELECTED, "Rechercher sélection", ""),
    (cmd::CHECK_SELECTION, "Vérifier la sélection…", ""),
    (cmd::CHECK_RECORD, "Vérifier l'enregistrement…", ""),
    (cmd::CHECK_ALL, "Tout vérifier…", ""),
    (cmd::CORRECT_WORD, "Orthographes proposées…", ""),
    (cmd::DICTIONARIES, "Sélectionner des dictionnaires…", ""),
    (cmd::USER_DICTIONARY, "Dictionnaire utilisateur…", ""),
    (cmd::COPY_STYLE, "Copier le style de l'objet", ""),
    (cmd::PASTE_STYLE, "Coller le style de l'objet", ""),
    (cmd::REVERT_STYLE, "Restaurer modif. dans Style", ""),
    (cmd::DUPLICATE, "Dupliquer", ""),
];
/// 🔸 Key `02` of the test menu (*Prévisualisation* unchecked).
pub const OPTIONS_OBSERVED: [u8; 8] = [0, 0, 0, 0, 0, 0, 0, 0x1F];
/// Bytes per item of the table `07`.
pub const ITEM_LEN: usize = 37;

/// v1.4 §2.6: the bits of key `02`'s low 4 bytes.
pub mod opt {
    /// The title is overridden (*Ignorer le titre*).
    pub const TITLE: u32 = 0x01;
    /// 🔸 Set for a menu started empty, clear for one started from a
    /// standard menu: copied as observed, not interpreted.
    pub const STARTED_EMPTY: u32 = 0x06;
    /// *Inclure dans le mode* › *Utilisation*.
    pub const BROWSE: u32 = 0x08;
    /// › *Recherche*.
    pub const FIND: u32 = 0x10;
    /// › *Prévisualisation*.
    pub const PREVIEW: u32 = 0x20;
    pub const MODES: u32 = BROWSE | FIND | PREVIEW;
}

/// Key `02`: the standard menu it was started from (§2.5, 0 = empty) in
/// the high 4 bytes, the [`opt`] bits in the low 4.
pub fn encode_options(base: u32, bits: u32) -> [u8; 8] {
    let mut b = [0; 8];
    b[..4].copy_from_slice(&base.to_be_bytes());
    b[4..].copy_from_slice(&bits.to_be_bytes());
    b
}

/// What a standard menu's item is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StdKind {
    Command,
    Separator,
    Submenu,
}

/// One item of a standard menu: its name (`&` before the access key
/// where known), shortcut, kind and command id (v1.5 §2.8; 0 for a
/// separator or a sub-menu).
pub type StdItem = (&'static str, &'static str, StdKind, u32);

/// A standard menu a custom menu can start from (v1.4 §2.5): its number
/// in key `02`, its name, the title *Ignorer le titre* offers, its items.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StandardBase {
    pub number: u32,
    pub name: &'static str,
    pub title: &'static str,
    pub items: &'static [StdItem],
}

use StdKind::{Command as C, Separator as S, Submenu as U};

/// The standard menus whose number is known (§2.5: *Edition* 3,
/// *Affichage* 4; 🔸 the others). *Edition*'s items are §2.5's then, as
/// APP-01's annex, *Exporter le contenu de la rubrique…* and *Réglages…*
/// (16 in all, as observed). *Affichage*'s are APP-01's annex (Browse
/// mode): 20, as CM12. Command ids: v1.5 §2.8.
pub const STANDARD_BASES: [StandardBase; 2] = [
    StandardBase {
        number: 3,
        name: "Edition",
        title: "\"&Edition\"",
        items: &[
            ("Annuler", "Ctrl+Z", C, cmd::UNDO),
            ("Rétablir", "Ctrl+Y", C, cmd::REDO),
            ("", "", S, 0),
            ("Couper", "Ctrl+X", C, cmd::CUT),
            ("Copi&er", "Ctrl+C", C, cmd::COPY),
            ("Coller", "Ctrl+V", C, cmd::PASTE),
            ("Effacer", "", C, cmd::CLEAR),
            ("", "", S, 0),
            ("Tout sélectionner", "Ctrl+A", C, cmd::SELECT_ALL),
            ("", "", S, 0),
            ("Rechercher et remplacer", "", U, 0),
            ("Orthographe", "", U, 0),
            ("", "", S, 0),
            (
                "Exporter le contenu de la rubrique…",
                "",
                C,
                cmd::EXPORT_FIELD,
            ),
            ("", "", S, 0),
            ("Réglages…", "", C, cmd::PREFERENCES),
        ],
    },
    StandardBase {
        number: 4,
        name: "Affichage",
        // As *Edition*'s: `&` before the first letter.
        title: "\"&Affichage\"",
        items: &[
            ("Mode Utilisation", "Ctrl+B", C, cmd::BROWSE_MODE),
            ("Mode Recherche", "Ctrl+F", C, cmd::FIND_MODE),
            ("Mode Modèle", "Ctrl+L", C, cmd::LAYOUT_MODE),
            ("Mode Prévisualisation", "Ctrl+U", C, cmd::PREVIEW_MODE),
            ("", "", S, 0),
            ("Activer le modèle", "", U, 0),
            ("", "", S, 0),
            ("Afficher sous forme de formulaire", "", C, cmd::VIEW_FORM),
            ("Afficher sous forme de liste", "", C, cmd::VIEW_LIST),
            ("Afficher sous forme de tableau", "", C, cmd::VIEW_TABLE),
            ("", "", S, 0),
            ("Barre d'outils", "Ctrl+Alt+S", C, cmd::TOOLBAR),
            (
                "Personnaliser la barre d'outils…",
                "",
                C,
                cmd::CUSTOMIZE_TOOLBAR,
            ),
            ("Barre de texte", "", C, cmd::FORMATTING_BAR),
            ("", "", S, 0),
            ("Règle", "", C, cmd::RULER),
            ("", "", S, 0),
            ("Taille réelle", "", C, cmd::ACTUAL_SIZE),
            ("Agrandir", "F3", C, cmd::ZOOM_IN),
            ("Réduire", "Maj+F3", C, cmd::ZOOM_OUT),
        ],
    },
];

/// The standard menus *Créer…* lists (§2.1, §2.5), in its order; only
/// those of [`STANDARD_BASES`] can be started from here.
pub const CREATE_LIST: [&str; 7] = [
    "Affichage",
    "Aide",
    "Edition",
    "Enregistrements",
    "Fichier",
    "FileMaker Pro",
    "Insertion",
];

/// The standard menu numbered `number` in key `02`.
pub fn standard_base(number: u32) -> Option<&'static StandardBase> {
    STANDARD_BASES.iter().find(|b| b.number == number)
}

/// Byte 3 of an item taken from a standard menu (§2.5).
pub const FROM_STANDARD: u8 = 0x70;
/// Byte 3 of a sub-menu taken from a standard menu (v1.5 §2.8).
pub const SUBMENU_FROM_STANDARD: u8 = 0x30;

/// Byte 3 of the standard item `s` in a copy (v1.5 §2.8): `30` for a
/// sub-menu, `40` for *Réglages…*, else [`FROM_STANDARD`] (🔸 a
/// separator's byte 3 was not given; kept at `70`).
pub fn standard_byte3(s: &StdItem) -> u8 {
    match s {
        (_, _, StdKind::Submenu, _) => SUBMENU_FROM_STANDARD,
        (_, _, _, cmd::PREFERENCES) => 0x40,
        _ => FROM_STANDARD,
    }
}

const TITLE: u8 = 0x01;
const OPTIONS: u8 = 0x02;
const COMMENT: u8 = 0x03;
const LAST_ID: u8 = 0x04;
const SUBNODES: u8 = 0x05;
const TABLE: u8 = 0x07;
const PRESENT: u8 = 0x07;
const ITEM_NAME: u8 = 0x10;
const INSTALL: u8 = 0x25;
const UID: u8 = 0xD8;

/// A standard command's default item name (`&` before the access key)
/// and shortcut ([`STANDARD_COMMANDS`]).
pub fn command_info(command: u32) -> Option<(&'static str, &'static str)> {
    STANDARD_COMMANDS
        .iter()
        .find(|c| c.0 == command)
        .map(|&(_, n, k)| (n, k))
}

/// The name index key of catalogues `40` and `41` (§2.3).
pub fn name_key(name: &str) -> Key {
    let ck = collation_key(name).0;
    [&[3, 1][..], &ck[..ck.len() - 3], &[3, 2, 0, 0, 0]].concat()
}

// ---------------------------------------------------------------- items

/// One item: its 37 bytes as stored, and its sub-node's calculations.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub bytes: [u8; ITEM_LEN],
    /// `05/<n>/10`: the name, when overridden.
    pub name: Option<Calc>,
    /// `05/<n>/25`: *Installer si*.
    pub install: Option<Calc>,
}

impl Item {
    /// A new item's bytes (§2.3): `sub` is its sub-node number.
    fn build(separator: bool, command: u32, overridden: bool, sub: u32) -> Option<[u8; ITEM_LEN]> {
        let mut b = [0u8; ITEM_LEN];
        b[0] = if separator { 0x80 } else { 0 };
        b[3] = 0x40 | u8::from(overridden);
        b[4..8].copy_from_slice(&command.to_be_bytes());
        b[13] = 1;
        b[19] = 0x40;
        let l = lp(sub).filter(|l| l.len() == 3)?;
        b[20..23].copy_from_slice(&l);
        b[23..25].copy_from_slice(&[2, 1]);
        Some(b)
    }
    pub fn separator(&self) -> bool {
        self.bytes[0] & 0x80 != 0
    }
    pub fn overridden(&self) -> bool {
        self.bytes[3] & 1 != 0
    }
    /// Bytes 4–7; 0 for none.
    pub fn command(&self) -> u32 {
        u32::from_be_bytes([self.bytes[4], self.bytes[5], self.bytes[6], self.bytes[7]])
    }
    /// The sub-node of bytes 19–24.
    pub fn sub_node(&self) -> Option<u32> {
        take_lp(&self.bytes[20..23]).map(|(n, _)| n)
    }
    /// v1.6 §2.10: byte 0 `40`: a sub-menu, byte 25 its menu id.
    pub fn submenu(&self) -> Option<u32> {
        (self.bytes[0] & 0xC0 == 0x40).then_some(u32::from(self.bytes[25]))
    }
    /// v1.6 §2.10: flag `02` of byte 3: the shortcut is overridden, byte 9
    /// the key, byte 11 the modifiers ([`shortcut_text`]).
    pub fn shortcut(&self) -> Option<(u8, u8)> {
        (self.bytes[3] & flag::SHORTCUT != 0).then_some((self.bytes[9], self.bytes[11]))
    }
    /// v1.6 §2.10: flag `08` of byte 3: the action is overridden (🔸 the
    /// step itself is not stored here).
    pub fn action(&self) -> bool {
        self.bytes[3] & flag::ACTION != 0
    }
    /// Taken from a standard menu (byte 3 = [`FROM_STANDARD`], or `30`
    /// for a sub-menu, v1.5 §2.8).
    pub fn from_standard(&self) -> bool {
        self.bytes[3] & SUBMENU_FROM_STANDARD == SUBMENU_FROM_STANDARD
    }
}

impl Menu {
    /// Key `02`'s high 4 bytes: the standard menu it was started from
    /// (§2.5), 0 for an empty menu.
    pub fn base(&self) -> u32 {
        self.options
            .as_deref()
            .and_then(|o| o.get(..4)?.try_into().ok())
            .map_or(0, u32::from_be_bytes)
    }
    /// Key `02`'s low 4 bytes ([`opt`]); every mode when it is absent.
    pub fn bits(&self) -> u32 {
        self.options
            .as_deref()
            .and_then(|o| o.get(4..8)?.try_into().ok())
            .map_or(opt::MODES, u32::from_be_bytes)
    }
    /// Shown in the mode of `bit` ([`opt::BROWSE`], …).
    pub fn in_mode(&self, bit: u32) -> bool {
        self.bits() & bit != 0
    }
    /// The standard item `it` was taken from: the one of its command id
    /// (v1.5 §2.8); for id 0 or an unknown id, the `n`-th of the base
    /// menu, `n` its sub-node.
    pub fn std_item(&self, it: &Item) -> Option<&'static StdItem> {
        let items = standard_base(self.base())?.items;
        let id = it.command();
        if let Some(s) = items.iter().find(|s| id != 0 && s.3 == id) {
            return Some(s);
        }
        let n = it.sub_node().filter(|_| it.from_standard())?;
        items.get(usize::try_from(n).ok()?.checked_sub(1)?)
    }
}

/// v1.6 §2.10: the flags of byte 3 (over `40`).
pub mod flag {
    pub const NAME: u8 = 0x01;
    pub const SHORTCUT: u8 = 0x02;
    pub const ACTION: u8 = 0x08;
}

/// v1.6 §2.10 (🔸 expected bits): the modifiers of byte 11.
pub mod modifier {
    pub const CTRL: u8 = 0x01;
    pub const ALT: u8 = 0x02;
    pub const SHIFT: u8 = 0x04;
}

/// The shortcut of bytes 9 and 11 as the dialogs show it, « Ctrl+Maj+K »;
/// `None` for a key other than a letter or a digit (🔸).
pub fn shortcut_text(key: u8, mods: u8) -> Option<String> {
    if !key.is_ascii_uppercase() && !key.is_ascii_digit() {
        return None;
    }
    let mut s = String::new();
    for (bit, name) in [
        (modifier::CTRL, "Ctrl+"),
        (modifier::ALT, "Alt+"),
        (modifier::SHIFT, "Maj+"),
    ] {
        if mods & bit != 0 {
            s.push_str(name);
        }
    }
    s.push(char::from(key));
    Some(s)
}

/// A new item for [`add_menu_item`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewItem {
    Separator,
    /// v1.6 §2.10: a sub-menu showing menu `id` (byte 0 `40`, byte 25).
    Submenu(u32),
    /// A command (0 = none) and an overriding name calculation.
    Command {
        command: u32,
        name: Option<Calc>,
    },
}

/// One menu `41/05/<id>`, or a standard one (`standard`, nothing stored).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Menu {
    pub id: u32,
    pub standard: bool,
    /// `10`.
    pub name: String,
    /// `03`.
    pub comment: String,
    /// `01`: *Ignorer le titre*.
    pub title: Option<Calc>,
    /// `02`, 8 bytes as stored (🔸).
    pub options: Option<Vec<u8>>,
    /// v1.6 §2.10: `25`, the menu's own *Installer si*.
    pub install: Option<Calc>,
    /// `07` with each item's sub-node.
    pub items: Vec<Item>,
    pub uid: Option<Vec<u8>>,
    pub meta: Meta,
}

/// One set `40/05/<id>`, or the standard set (`standard`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MenuSet {
    pub id: u32,
    pub standard: bool,
    pub name: String,
    pub comment: String,
    /// `07`: the menu ids, in order.
    pub menus: Vec<u32>,
    pub uid: Option<Vec<u8>>,
    pub meta: Meta,
}

fn malformed(w: &'static str) -> ScriptError {
    ScriptError::Malformed(w)
}

fn base(cat: u8) -> Vec<Key> {
    vec![vec![cat]]
}

fn entry(cat: u8, id: u32) -> Result<FullKey, ScriptError> {
    let k = key_number(id).ok_or(TableError::NoId)?;
    Ok(join(&base(cat), &[&[ENTRIES], &k]))
}

/// The ids under `cat/05`.
fn ids(m: &Items, cat: u8) -> Vec<u32> {
    let e = join(&base(cat), &[&[ENTRIES]]);
    let mut out: Vec<u32> = m
        .keys()
        .filter(|k| k.full.len() > e.len() && k.full.starts_with(&e))
        .filter_map(|k| parse_key_number(&k.full[e.len()]))
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

fn calc_at(m: &Items, at: &[Key]) -> Option<Calc> {
    Some(Calc {
        source: get(m, join(at, &[&[0x05]]))?.clone(),
        exec: get(m, join(at, &[&[0x06]])).cloned().unwrap_or_default(),
    })
}

fn put_calc(m: &mut Items, at: &[Key], c: &Calc) {
    remove_under(m, at);
    marker(m, at);
    m.insert(ItemKey::value(join(at, &[&[0x04]])), vec![1, 0]);
    m.insert(ItemKey::value(join(at, &[&[0x05]])), c.source.clone());
    m.insert(ItemKey::value(join(at, &[&[0x06]])), c.exec.clone());
}

/// The table `07`: 2-byte count, 37 bytes each.
fn parse_table(b: &[u8]) -> Option<Vec<[u8; ITEM_LEN]>> {
    let (n, r) = b.split_first_chunk::<2>()?;
    let n = usize::from(u16::from_be_bytes(*n));
    (r.len() == n * ITEM_LEN).then(|| r.as_chunks::<ITEM_LEN>().0.to_vec())
}

fn menu_at(m: &Items, id: u32, e: &[Key]) -> Result<Menu, ScriptError> {
    let text = |k: u8| get_text(m, &join(e, &[&[k]])).unwrap_or_default();
    let table = match read_cut(m, &join(e, &[&[TABLE]]))? {
        Some(b) => parse_table(&b).ok_or(malformed("menu item table"))?,
        None => Vec::new(),
    };
    let items = table
        .into_iter()
        .map(|bytes| {
            let mut it = Item {
                bytes,
                name: None,
                install: None,
            };
            if let Some(k) = it.sub_node().and_then(key_number) {
                let s = join(e, &[&[SUBNODES], &k]);
                it.name = calc_at(m, &join(&s, &[&[ITEM_NAME]]));
                it.install = calc_at(m, &join(&s, &[&[INSTALL]]));
            }
            it
        })
        .collect();
    Ok(Menu {
        id,
        standard: false,
        name: text(NAME),
        comment: text(COMMENT),
        title: calc_at(m, &join(e, &[&[TITLE]])),
        options: get(m, join(e, &[&[OPTIONS]])).cloned(),
        install: calc_at(m, &join(e, &[&[INSTALL]])),
        items,
        uid: get(m, join(e, &[&[UID]])).cloned(),
        meta: read_meta(m, e),
    })
}

fn menus_of(m: &Items) -> Result<BTreeMap<u32, Menu>, ScriptError> {
    let mut out: BTreeMap<u32, Menu> = (1..)
        .zip(crate::applang::current().standard_menus)
        .map(|(id, name)| {
            let menu = Menu {
                id,
                standard: true,
                name: name.to_string(),
                ..Menu::default()
            };
            (id, menu)
        })
        .collect();
    for id in ids(m, MENUS).into_iter().filter(|&id| id >= FIRST_MENU) {
        out.insert(id, menu_at(m, id, &entry(MENUS, id)?)?);
    }
    Ok(out)
}

/// Every menu, the standard ones (1–24) included, by id.
pub fn read_menus(file: &[u8]) -> Result<BTreeMap<u32, Menu>, ScriptError> {
    menus_of(&items(file)?)
}

fn sets_of(m: &Items) -> Result<BTreeMap<u32, MenuSet>, ScriptError> {
    let mut out = BTreeMap::from([(
        STANDARD_SET,
        MenuSet {
            id: STANDARD_SET,
            standard: true,
            name: STANDARD_SET_NAME.to_string(),
            ..MenuSet::default()
        },
    )]);
    for id in ids(m, MENU_SETS)
        .into_iter()
        .filter(|&id| id > STANDARD_SET)
    {
        let e = entry(MENU_SETS, id)?;
        let text = |k: u8| get_text(m, &join(&e, &[&[k]])).unwrap_or_default();
        let menus = match get(m, join(&e, &[&[TABLE]])) {
            Some(b) => parse_set_menus(b).ok_or(malformed("menu set list"))?,
            None => Vec::new(),
        };
        out.insert(
            id,
            MenuSet {
                id,
                standard: false,
                name: text(NAME),
                comment: text(COMMENT),
                menus,
                uid: get(m, join(&e, &[&[UID]])).cloned(),
                meta: read_meta(m, &e),
            },
        );
    }
    Ok(out)
}

/// Every set, the standard set 1 included, by id.
pub fn read_menu_sets(file: &[u8]) -> Result<BTreeMap<u32, MenuSet>, ScriptError> {
    sets_of(&items(file)?)
}

/// `07` of a set: 2-byte count, then each id as `02 01 <id>`.
pub fn encode_set_menus(menus: &[u32]) -> Option<Vec<u8>> {
    let mut out = u16::try_from(menus.len()).ok()?.to_be_bytes().to_vec();
    for &id in menus {
        out.extend(lp(id)?);
    }
    Some(out)
}

fn parse_set_menus(b: &[u8]) -> Option<Vec<u32>> {
    let (n, mut r) = b.split_first_chunk::<2>()?;
    let mut out = Vec::new();
    for _ in 0..u16::from_be_bytes(*n) {
        let (id, rest) = take_lp(r)?;
        out.push(id);
        r = rest;
    }
    r.is_empty().then_some(out)
}

// -------------------------------------------------------------- writers

/// Adds an entry to `cat` (header `01`, `03`, `04`, `07`; entry `10`,
/// `D8`, metadata). The id is one above the last, at least `first`.
fn add(
    m: &mut Items,
    cat: u8,
    first: u32,
    name: &str,
    who: Author<'_>,
) -> Result<(u32, FullKey), ScriptError> {
    let h = join(&base(cat), &[&[HEADER]]);
    let last = get(m, join(&h, &[&[LAST_ID]]))
        .and_then(|v| Some(u32::from_be_bytes(v.as_slice().try_into().ok()?)));
    let id = last
        .into_iter()
        .chain(ids(m, cat))
        .max()
        .map_or(first, |n| n.saturating_add(1).max(first));
    let idv = id_value(id).ok_or(TableError::NoId)?;
    let id4 = id.to_be_bytes();
    marker(m, &h);
    for k in [NAME_INDEX, ORDER_INDEX, PRESENT] {
        marker(m, &join(&h, &[&[k]]));
    }
    m.insert(
        ItemKey::value(join(&h, &[&[NAME_INDEX], &name_key(name)])),
        idv.clone(),
    );
    m.insert(ItemKey::value(join(&h, &[&[ORDER_INDEX], &id4])), idv);
    m.insert(ItemKey::value(join(&h, &[&[PRESENT], &id4])), Vec::new());
    m.insert(ItemKey::value(join(&h, &[&[LAST_ID]])), id4.to_vec());
    touch(m, &h, who).map_err(TableError::from)?;
    let e = entry(cat, id)?;
    marker(m, &e);
    set_text(m, &join(&e, &[&[NAME]]), name).map_err(TableError::from)?;
    m.insert(
        ItemKey::value(join(&e, &[&[UID]])),
        crate::tables::new_uid(),
    );
    touch(m, &e, who).map_err(TableError::from)?;
    Ok((id, e))
}

/// The names taken in `cat` by custom entries.
fn taken(m: &Items, cat: u8, min: u32) -> Vec<String> {
    ids(m, cat)
        .into_iter()
        .filter(|&id| id >= min)
        .filter_map(|id| get_text(m, &join(&entry(cat, id).ok()?, &[&[NAME]])))
        .collect()
}

/// A new menu for [`create_menu`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewMenu<'a> {
    pub name: &'a str,
    pub comment: &'a str,
    /// *Ignorer le titre*: the title calculation.
    pub title: Option<Calc>,
    /// Key `02` (🔸 [`OPTIONS_OBSERVED`] is the only value seen).
    pub options: [u8; 8],
}

/// Creates an empty custom menu (id ≥ 25); returns its id.
pub fn create_menu(
    file: &mut Vec<u8>,
    menu: &NewMenu<'_>,
    who: Author<'_>,
    storage: Layout,
) -> Result<u32, ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    let name = check_name(
        menu.name,
        taken(&m, MENUS, FIRST_MENU).iter().map(String::as_str),
    )
    .map_err(TableError::from)?;
    let (id, e) = add(&mut m, MENUS, FIRST_MENU, &name.name, who)?;
    set_text(&mut m, &join(&e, &[&[COMMENT]]), menu.comment).map_err(TableError::from)?;
    m.insert(
        ItemKey::value(join(&e, &[&[OPTIONS]])),
        menu.options.to_vec(),
    );
    if let Some(t) = &menu.title {
        put_calc(&mut m, &join(&e, &[&[TITLE]]), t);
    }
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(id)
}

/// The constant `1` (CAL-42a number constant; the source form adds `00 20`).
pub fn calc_one() -> Calc {
    let exec = [
        &[0x10, 0x02, 0x00, 0x01, 0x00, 0x10][..],
        &[0, 0, 0, 1],
        &[0; 8],
    ]
    .concat();
    Calc {
        source: [&exec[..], &[0x00, 0x20]].concat(),
        exec,
    }
}

fn menu_items(file: &[u8], menu: u32) -> Result<(Items, Menu, FullKey), ScriptError> {
    let m = items(file)?;
    let e = entry(MENUS, menu)?;
    if menu < FIRST_MENU || !ids(&m, MENUS).contains(&menu) {
        return Err(TableError::NotFound(menu).into());
    }
    let mn = menu_at(&m, menu, &e)?;
    Ok((m, mn, e))
}

fn write_table(m: &mut Items, e: &[Key], items: &[Item]) -> Result<(), ScriptError> {
    let n = u16::try_from(items.len()).map_err(|_| malformed("item count"))?;
    let mut b = n.to_be_bytes().to_vec();
    items.iter().for_each(|i| b.extend_from_slice(&i.bytes));
    write_cut(m, &join(e, &[&[TABLE]]), &b)?;
    let count = id_value(u32::from(n)).ok_or(TableError::NoId)?;
    marker(m, &join(e, &[&[SUBNODES]]));
    m.insert(ItemKey::value(join(e, &[&[SUBNODES], &[0]])), count);
    Ok(())
}

/// Appends an item to custom menu `menu`, with *Installer si* `install`
/// (`None`: the default `1`); returns its position (0-based).
pub fn add_menu_item(
    file: &mut Vec<u8>,
    menu: u32,
    item: &NewItem,
    install: Option<Calc>,
    who: Author<'_>,
    storage: Layout,
) -> Result<usize, ScriptError> {
    let (before, mn, e) = menu_items(file, menu)?;
    let mut m = before.clone();
    let sub = mn
        .items
        .iter()
        .filter_map(Item::sub_node)
        .max()
        .unwrap_or(0)
        + 1;
    let (sep, command, name) = match item {
        NewItem::Separator => (true, 0, None),
        NewItem::Submenu(_) => (false, 0, None),
        NewItem::Command { command, name } => (false, *command, name.clone()),
    };
    let mut bytes =
        Item::build(sep, command, name.is_some(), sub).ok_or(malformed("item number"))?;
    set_submenu(&mut bytes, item)?;
    let s = join(&e, &[&[SUBNODES], &[sub as u8]]);
    marker(&mut m, &s);
    if let Some(n) = &name {
        put_calc(&mut m, &join(&s, &[&[ITEM_NAME]]), n);
    }
    let install = install.unwrap_or_else(calc_one);
    put_calc(&mut m, &join(&s, &[&[INSTALL]]), &install);
    let mut all = mn.items;
    all.push(Item {
        bytes,
        name,
        install: Some(install),
    });
    write_table(&mut m, &e, &all)?;
    touch(&mut m, &e, who).map_err(TableError::from)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(all.len() - 1)
}

/// v1.4 §2.5: a menu started from the standard menu `number`
/// ([`STANDARD_BASES`]): « <name> Copie », the default title, every mode
/// (key `02` = `number` + [`opt::MODES`]), and the standard items, byte 3
/// [`standard_byte3`], the command id (v1.5 §2.8), sub-node `n` for the
/// `n`-th. Each gets *Installer si* `1` (🔸 the calculation FileMaker
/// stores for the first three is not decoded). Returns its id.
pub fn create_menu_from_standard(
    file: &mut Vec<u8>,
    number: u32,
    who: Author<'_>,
    storage: Layout,
) -> Result<u32, ScriptError> {
    let base = standard_base(number).ok_or(malformed("standard menu"))?;
    let name = format!("{} Copie", base.name);
    let new = NewMenu {
        name: &name,
        comment: "",
        title: None,
        options: encode_options(number, opt::MODES),
    };
    let id = create_menu(file, &new, who, storage)?;
    let (before, _, e) = menu_items(file, id)?;
    let mut m = before.clone();
    let mut all = Vec::new();
    for (n, si) in (1u8..).zip(base.items) {
        let mut bytes = Item::build(si.2 == StdKind::Separator, si.3, false, u32::from(n))
            .ok_or(malformed("item number"))?;
        bytes[3] = standard_byte3(si);
        let s = join(&e, &[&[SUBNODES], &[n]]);
        marker(&mut m, &s);
        let install = calc_one();
        put_calc(&mut m, &join(&s, &[&[INSTALL]]), &install);
        all.push(Item {
            bytes,
            name: None,
            install: Some(install),
        });
    }
    write_table(&mut m, &e, &all)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(id)
}

/// *Modifier le menu personnalisé*'s OK on custom menu `id`: its name
/// (the name index follows), comment, title calculation (`None`: the
/// default title) and key `02`.
pub fn update_menu(
    file: &mut Vec<u8>,
    id: u32,
    menu: &NewMenu<'_>,
    who: Author<'_>,
    storage: Layout,
) -> Result<(), ScriptError> {
    let (before, old, e) = menu_items(file, id)?;
    let mut m = before.clone();
    if menu.name != old.name {
        let others: Vec<String> = taken(&m, MENUS, FIRST_MENU)
            .into_iter()
            .filter(|n| *n != old.name)
            .collect();
        let name =
            check_name(menu.name, others.iter().map(String::as_str)).map_err(TableError::from)?;
        let h = join(&base(MENUS), &[&[HEADER], &[NAME_INDEX]]);
        m.remove(&ItemKey::value(join(&h, &[&name_key(&old.name)])));
        let idv = id_value(id).ok_or(TableError::NoId)?;
        m.insert(ItemKey::value(join(&h, &[&name_key(&name.name)])), idv);
        set_text(&mut m, &join(&e, &[&[NAME]]), &name.name).map_err(TableError::from)?;
    }
    set_text(&mut m, &join(&e, &[&[COMMENT]]), menu.comment).map_err(TableError::from)?;
    m.insert(
        ItemKey::value(join(&e, &[&[OPTIONS]])),
        menu.options.to_vec(),
    );
    match &menu.title {
        Some(t) => put_calc(&mut m, &join(&e, &[&[TITLE]]), t),
        None => remove_under(&mut m, &join(&e, &[&[TITLE]])),
    }
    touch(&mut m, &e, who).map_err(TableError::from)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

/// The item editor's OK on the item at `pos` (0-based) of custom menu
/// `menu` (§2.1, §2.3): byte 0 (`80` = separator), bit `01` of byte 3
/// (name overridden; the other bits of byte 3 are kept, so an item copied
/// from a standard menu keeps its `70`), bytes 4–7 (the command), the
/// name calculation `05/<n>/10` (removed when `None`) and *Installer si*
/// `05/<n>/25` (`None`: the constant `1`). The sub-node link stays.
pub fn update_menu_item(
    file: &mut Vec<u8>,
    menu: u32,
    pos: usize,
    item: &NewItem,
    install: Option<Calc>,
    who: Author<'_>,
    storage: Layout,
) -> Result<(), ScriptError> {
    let (before, mut mn, e) = menu_items(file, menu)?;
    let it = mn.items.get_mut(pos).ok_or(malformed("item position"))?;
    let k = it
        .sub_node()
        .and_then(key_number)
        .ok_or(malformed("item number"))?;
    let (sep, command, name) = match item {
        NewItem::Separator => (true, 0, None),
        NewItem::Submenu(_) => (false, 0, None),
        NewItem::Command { command, name } => (false, *command, name.clone()),
    };
    it.bytes[0] = if sep { 0x80 } else { 0 };
    it.bytes[3] = (it.bytes[3] & !1) | u8::from(name.is_some());
    it.bytes[4..8].copy_from_slice(&command.to_be_bytes());
    set_submenu(&mut it.bytes, item)?;
    let mut m = before.clone();
    let s = join(&e, &[&[SUBNODES], &k]);
    marker(&mut m, &s);
    match &name {
        Some(n) => put_calc(&mut m, &join(&s, &[&[ITEM_NAME]]), n),
        None => remove_under(&mut m, &join(&s, &[&[ITEM_NAME]])),
    }
    let install = install.unwrap_or_else(calc_one);
    put_calc(&mut m, &join(&s, &[&[INSTALL]]), &install);
    it.name = name;
    it.install = Some(install);
    write_table(&mut m, &e, &mn.items)?;
    touch(&mut m, &e, who).map_err(TableError::from)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

/// Byte 0 `40` and byte 25 = the menu id for a sub-menu (v1.6 §2.10);
/// byte 25 cleared otherwise when it held a link.
fn set_submenu(b: &mut [u8; ITEM_LEN], item: &NewItem) -> Result<(), ScriptError> {
    match item {
        NewItem::Submenu(id) => {
            b[0] = 0x40;
            b[25] = u8::try_from(*id).map_err(|_| malformed("sub-menu id"))?;
        }
        _ if b[25] != 0 => b[25] = 0,
        _ => {}
    }
    Ok(())
}

/// v1.6 §2.10: the item at `pos` of custom menu `menu` gets its
/// shortcut (flag `02`, byte 9 the key, byte 11 the modifiers; cleared
/// with `None`) and its action flag (`08`, byte 15 = `04`; cleared with
/// `false`). Nothing is written when the bytes do not change.
pub fn set_item_overrides(
    file: &mut Vec<u8>,
    menu: u32,
    pos: usize,
    shortcut: Option<(u8, u8)>,
    action: bool,
    who: Author<'_>,
    storage: Layout,
) -> Result<(), ScriptError> {
    let (before, mut mn, e) = menu_items(file, menu)?;
    let it = mn.items.get_mut(pos).ok_or(malformed("item position"))?;
    let was = it.bytes;
    let b = &mut it.bytes;
    let (key, mods) = shortcut.unwrap_or((0, 0));
    b[3] = (b[3] & !flag::SHORTCUT)
        | if shortcut.is_some() {
            flag::SHORTCUT
        } else {
            0
        };
    b[9] = key;
    b[11] = mods;
    b[3] = (b[3] & !flag::ACTION) | if action { flag::ACTION } else { 0 };
    b[15] = if action { 4 } else { 0 };
    if *b == was {
        return Ok(());
    }
    let mut m = before.clone();
    write_table(&mut m, &e, &mn.items)?;
    touch(&mut m, &e, who).map_err(TableError::from)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

/// v1.6 §2.10: the menu's own *Installer si*, `41/05/<id>/25`; `None`
/// (the default `1`) removes it.
pub fn set_menu_install(
    file: &mut Vec<u8>,
    id: u32,
    install: Option<&Calc>,
    who: Author<'_>,
    storage: Layout,
) -> Result<(), ScriptError> {
    let (before, old, e) = menu_items(file, id)?;
    if old.install.as_ref() == install {
        return Ok(());
    }
    let mut m = before.clone();
    let at = join(&e, &[&[INSTALL]]);
    match install {
        Some(c) => put_calc(&mut m, &at, c),
        None => remove_under(&mut m, &at),
    }
    touch(&mut m, &e, who).map_err(TableError::from)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

/// Removes the item at `pos` (0-based) of custom menu `menu`, with its
/// sub-node.
pub fn remove_menu_item(
    file: &mut Vec<u8>,
    menu: u32,
    pos: usize,
    who: Author<'_>,
    storage: Layout,
) -> Result<(), ScriptError> {
    let (before, mut mn, e) = menu_items(file, menu)?;
    if pos >= mn.items.len() {
        return Err(malformed("item position"));
    }
    let mut m = before.clone();
    let gone = mn.items.remove(pos);
    if let Some(k) = gone.sub_node().and_then(key_number) {
        remove_under(&mut m, &join(&e, &[&[SUBNODES], &k]));
    }
    write_table(&mut m, &e, &mn.items)?;
    touch(&mut m, &e, who).map_err(TableError::from)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

/// Creates set `name` holding `menus` in order (id ≥ 2); returns its id.
pub fn create_menu_set(
    file: &mut Vec<u8>,
    name: &str,
    comment: &str,
    menus: &[u32],
    who: Author<'_>,
    storage: Layout,
) -> Result<u32, ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    let name = check_name(name, taken(&m, MENU_SETS, 2).iter().map(String::as_str))
        .map_err(TableError::from)?;
    let list = encode_set_menus(menus).ok_or(malformed("menu set list"))?;
    let (id, e) = add(&mut m, MENU_SETS, STANDARD_SET + 1, &name.name, who)?;
    set_text(&mut m, &join(&e, &[&[COMMENT]]), comment).map_err(TableError::from)?;
    m.insert(ItemKey::value(join(&e, &[&[TABLE]])), list);
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(id)
}

/// *Modifier le jeu de menus personnalisés*' OK on custom set `id`: its
/// name (the name index follows), comment and `07` (§2.3).
pub fn update_menu_set(
    file: &mut Vec<u8>,
    id: u32,
    name: &str,
    comment: &str,
    menus: &[u32],
    who: Author<'_>,
    storage: Layout,
) -> Result<(), ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    if id <= STANDARD_SET || !ids(&m, MENU_SETS).contains(&id) {
        return Err(TableError::NotFound(id).into());
    }
    let e = entry(MENU_SETS, id)?;
    let old = get_text(&m, &join(&e, &[&[NAME]])).unwrap_or_default();
    if name != old {
        let others: Vec<String> = taken(&m, MENU_SETS, STANDARD_SET + 1)
            .into_iter()
            .filter(|n| *n != old)
            .collect();
        let new = check_name(name, others.iter().map(String::as_str)).map_err(TableError::from)?;
        let h = join(&base(MENU_SETS), &[&[HEADER], &[NAME_INDEX]]);
        m.remove(&ItemKey::value(join(&h, &[&name_key(&old)])));
        let idv = id_value(id).ok_or(TableError::NoId)?;
        m.insert(ItemKey::value(join(&h, &[&name_key(&new.name)])), idv);
        set_text(&mut m, &join(&e, &[&[NAME]]), &new.name).map_err(TableError::from)?;
    }
    set_text(&mut m, &join(&e, &[&[COMMENT]]), comment).map_err(TableError::from)?;
    let list = encode_set_menus(menus).ok_or(malformed("menu set list"))?;
    m.insert(ItemKey::value(join(&e, &[&[TABLE]])), list);
    touch(&mut m, &e, who).map_err(TableError::from)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

/// v1.6 §2.9 *Dupliquer*: a new set « <name> Copie » with set `id`'s
/// comment and menus; returns its id.
pub fn duplicate_menu_set(
    file: &mut Vec<u8>,
    id: u32,
    who: Author<'_>,
    storage: Layout,
) -> Result<u32, ScriptError> {
    let s = read_menu_sets(file)?
        .remove(&id)
        .filter(|s| !s.standard)
        .ok_or(TableError::NotFound(id))?;
    let name = format!("{} Copie", s.name);
    create_menu_set(file, &name, &s.comment, &s.menus, who, storage)
}

/// v1.6 §2.9 *Supprimer*: removes custom set `id` (its entry and its
/// `01`, `03`, `07` header entries). When it is the file's default set,
/// key `40/01/18` goes back to `01 01`; layouts keep their field 3.
pub fn delete_menu_set(
    file: &mut Vec<u8>,
    id: u32,
    who: Author<'_>,
    storage: Layout,
) -> Result<(), ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    if id <= STANDARD_SET || !ids(&m, MENU_SETS).contains(&id) {
        return Err(TableError::NotFound(id).into());
    }
    let idv = id_value(id).ok_or(TableError::NoId)?;
    let id4 = id.to_be_bytes();
    let h = join(&base(MENU_SETS), &[&[HEADER]]);
    let ix = join(&h, &[&[NAME_INDEX]]);
    m.retain(|i, v| !(i.full.len() == ix.len() + 1 && i.full.starts_with(&ix) && *v == idv));
    for k in [ORDER_INDEX, PRESENT] {
        m.remove(&ItemKey::value(join(&h, &[&[k], &id4])));
    }
    remove_under(&mut m, &entry(MENU_SETS, id)?);
    if get(&m, default_set_key()).and_then(|v| crate::tables::parse_id_value(v)) == Some(id) {
        let std = id_value(STANDARD_SET).ok_or(TableError::NoId)?;
        m.insert(ItemKey::value(default_set_key()), std);
    }
    touch(&mut m, &h, who).map_err(TableError::from)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

/// SCH-08 v1.1 §2.4: key `18` of the set catalogue header `40/01`, the
/// file's default set (*Menus par défaut du fichier*) as `01` + its id.
pub const DEFAULT_SET: u8 = 0x18;

fn default_set_key() -> FullKey {
    join(&base(MENU_SETS), &[&[HEADER], &[DEFAULT_SET]])
}

/// The file's default set; the standard set when the key is absent or
/// unreadable (a new file has `01 01`).
pub fn read_default_set(file: &[u8]) -> Result<u32, ScriptError> {
    Ok(get(&items(file)?, default_set_key())
        .and_then(|v| crate::tables::parse_id_value(v))
        .unwrap_or(STANDARD_SET))
}

/// Sets the file's default set (the bottom pop-up of *Gérer les menus
/// personnalisés*, M10): only key `40/01/18` changes.
pub fn write_default_set(file: &mut Vec<u8>, set: u32, storage: Layout) -> Result<(), ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    let v = id_value(set).ok_or(TableError::NoId)?;
    marker(&mut m, &join(&base(MENU_SETS), &[&[HEADER]]));
    m.insert(ItemKey::value(default_set_key()), v);
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

/// The set a layout uses: its field 3, or for 0 (*[Menus par défaut du
/// fichier]*) the file's `default` (§2.4).
pub fn layout_set(field3: u32, default: u32) -> u32 {
    if field3 == 0 { default } else { field3 }
}

// ------------------------------------------------------------ semantics

/// `Get ( CustomMenuSetName )` for set `set` (CAL-32): empty for the
/// standard set, else the set's name (empty when unknown). 0 is the
/// file's default set (SCH-08 v1.1 §2.4).
pub fn custom_menu_set_name(file: &[u8], set: u32) -> Result<String, ScriptError> {
    let set = layout_set(set, read_default_set(file)?);
    if set <= STANDARD_SET {
        return Ok(String::new());
    }
    Ok(read_menu_sets(file)?
        .remove(&set)
        .map(|s| s.name)
        .unwrap_or_default())
}

/// One item of the modelled bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarItem {
    /// The shown name (`&` access marks removed); empty for a separator.
    pub name: String,
    pub separator: bool,
    /// A standard sub-menu (v1.4 §2.5; its items are not modelled).
    pub submenu: bool,
    /// The command's own shortcut.
    pub shortcut: Option<&'static str>,
    /// v1.6 §2.10: the overriding shortcut (key, modifiers), which wins.
    pub keys: Option<(u8, u8)>,
    /// v1.6 §2.10: the action is overridden (🔸 its step is not stored).
    pub action: bool,
    /// The standard command id (v1.5 §2.8); 0 for none.
    pub command: u32,
    /// v1.6 §2.10: the menu a sub-menu item shows (0 for none).
    pub link: u32,
    /// That menu's items when it is a custom menu.
    pub items: Vec<BarItem>,
}

/// One menu of the modelled bar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarMenu {
    /// The menu id; 0 for the added *Outils*.
    pub id: u32,
    pub title: String,
    /// Custom menus only; a standard menu's items are not modelled.
    pub items: Vec<BarItem>,
}

/// The value of a constant calculation (CAL-42a: a text constant, or a
/// whole number of one limb); `None` otherwise. Usable as [`menu_bar`]'s
/// evaluator when no engine is at hand.
pub fn constant_value(c: &Calc) -> Option<String> {
    match c.exec.as_slice() {
        [0x13, _, t @ .., 0] => decode_text(t).ok(),
        [0x10, 0x02, 0x00, 0x01, 0x00, 0x10, a, b, c, d, rest @ ..]
            if rest.len() == 8 && rest.iter().all(|&x| x == 0) =>
        {
            Some(u32::from_be_bytes([*a, *b, *c, *d]).to_string())
        }
        _ => None,
    }
}

type Eval<'a> = &'a dyn Fn(&Calc) -> Option<String>;

fn strip(s: &str) -> String {
    s.replace('&', "")
}

/// Installed when the result is a non-zero number; no calculation installs.
fn installed(eval: Eval<'_>, c: &Option<Calc>) -> bool {
    c.as_ref().is_none_or(|c| {
        eval(c)
            .and_then(|v| v.trim().replace(',', ".").parse::<f64>().ok())
            .is_some_and(|n| n != 0.0)
    })
}

/// A menu's title: its title calculation, else its standard menu's name
/// (§2.5), else its own name.
fn title_of(mn: &Menu, eval: Eval<'_>) -> String {
    strip(&mn.title.as_ref().and_then(eval).unwrap_or_else(|| {
        standard_base(mn.base()).map_or_else(|| mn.name.clone(), |b| b.name.to_string())
    }))
}

/// Where a menu stops opening its sub-menus.
const MAX_BAR_ITEMS: usize = 10_000;

/// The installed items of `mn`; a custom sub-menu's own items down to
/// `depth` levels (a menu holding itself stops there) while fewer than
/// [`MAX_BAR_ITEMS`] are out (`count`): damaged menus that hold each other
/// many times would never end.
fn bar_items(
    menus: &BTreeMap<u32, Menu>,
    mn: &Menu,
    eval: Eval<'_>,
    depth: u8,
    count: &mut usize,
) -> Vec<BarItem> {
    *count += mn.items.len();
    mn.items
        .iter()
        .filter(|i| installed(eval, &i.install))
        .map(|i| {
            let std = mn.std_item(i);
            let info = command_info(i.command()).or(std
                .map(|&(n, k, _, _)| (n, k))
                .filter(|(_, k)| !k.is_empty()));
            let link = i.submenu().unwrap_or(0);
            let target = menus.get(&link).filter(|_| link != 0);
            let name = match (&i.name, info, std) {
                _ if i.separator() => String::new(),
                _ if link != 0 => {
                    target.map_or_else(|| "<inconnu>".to_string(), |t| title_of(t, eval))
                }
                (Some(c), _, _) => eval(c).unwrap_or_default(),
                (None, Some((n, _)), _) | (None, None, Some(&(n, _, _, _))) => n.to_string(),
                (None, None, None) => "<inconnu>".to_string(),
            };
            let items = match target {
                Some(t) if !t.standard && depth > 0 && *count < MAX_BAR_ITEMS => {
                    bar_items(menus, t, eval, depth - 1, count)
                }
                _ => Vec::new(),
            };
            BarItem {
                name: strip(&name),
                separator: i.separator(),
                submenu: std.is_some_and(|s| s.2 == StdKind::Submenu),
                shortcut: info.map(|(_, s)| s).filter(|_| !i.separator()),
                keys: i.shortcut().filter(|_| !i.separator()),
                action: i.action(),
                command: if i.separator() { 0 } else { i.command() },
                link,
                items,
            }
        })
        .collect()
}

/// The menu bar of set `set` (§2.2, §4) in the mode of `mode`
/// ([`opt::BROWSE`], [`opt::FIND`] or [`opt::PREVIEW`]): its menus in
/// order, a custom menu only when it is included in that mode (v1.4
/// §2.6) and its own *Installer si* (v1.6 §2.10) gives true, each item's
/// *Installer si* evaluated by `eval` (installed when the result is a
/// non-zero number; no calculation installs), then *Outils* (with
/// `full_access`) and *Quitter*. A menu without a title calculation shows
/// its standard menu's name (§2.5), else its own. The standard set gives
/// an empty list (not modelled).
pub fn menu_bar(
    menus: &BTreeMap<u32, Menu>,
    set: &MenuSet,
    mode: u32,
    full_access: bool,
    eval: &dyn Fn(&Calc) -> Option<String>,
) -> Vec<BarMenu> {
    if set.standard {
        return Vec::new();
    }
    let mut bar: Vec<BarMenu> = set
        .menus
        .iter()
        .filter_map(|id| menus.get(id))
        .filter(|mn| mn.standard || (mn.in_mode(mode) && installed(eval, &mn.install)))
        .map(|mn| BarMenu {
            id: mn.id,
            title: title_of(mn, eval),
            items: bar_items(menus, mn, eval, 8, &mut 0),
        })
        .collect();
    if full_access {
        let at = bar.iter().position(|b| b.id == 3).unwrap_or(bar.len());
        let tools = BarMenu {
            id: 0,
            title: "Outils".to_string(),
            items: Vec::new(),
        };
        bar.insert(at, tools);
    }
    if !bar.iter().any(|b| b.title == "Fichier")
        && let Some(first) = bar.first_mut()
    {
        first.items.push(BarItem {
            name: "Quitter".to_string(),
            separator: false,
            submenu: false,
            shortcut: Some("Ctrl+Q"),
            keys: None,
            action: false,
            command: 0,
            link: 0,
            items: Vec::new(),
        });
    }
    bar
}

// ------------------------------------------------- Install Menu Set

/// v1.4 §2.7: the step *Installer jeu de menus* (142).
///
/// Stored (v1.5 §2.7): the set's reference at bytes 6–8 (`02 01 <id>`,
/// `02 01 00` with no set), bytes 22–25 zero, flags `0008` with bit
/// [`crate::scripts::USE_AS_FILE_DEFAULT`] for `UseAsFileDefault`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallMenuSet {
    pub enabled: bool,
    /// `DisableStepCollapsed`.
    pub collapsed: bool,
    /// `UseAsFileDefault`.
    pub file_default: bool,
    /// The set id; 0 for a new step.
    pub set: u32,
    /// Its name, written in the XML (empty for a new step).
    pub name: String,
}

impl Default for InstallMenuSet {
    fn default() -> Self {
        Self {
            enabled: true,
            collapsed: false,
            file_default: false,
            set: 0,
            name: String::new(),
        }
    }
}

impl InstallMenuSet {
    /// The clipboard XML (§2.7).
    pub fn to_xml(&self) -> String {
        let tf = |b: bool| if b { "True" } else { "False" };
        format!(
            "<Step enable=\"{}\" id=\"142\" name=\"Installer jeu de menus\">\
             <UseAsFileDefault state=\"{}\"/><DisableStepCollapsed state=\"{}\"/>\
             <CustomMenuSet id=\"{}\" name=\"{}\"/></Step>",
            tf(self.enabled),
            tf(self.file_default),
            tf(self.collapsed),
            self.set,
            crate::textio::xml_escape(&self.name)
        )
    }

    /// A pasted step (alone or in a snippet); `None` for another step.
    pub fn from_xml(xml: &str) -> Option<Self> {
        let root = crate::xmlimport::parse(xml).ok()?;
        let st = std::iter::once(&root)
            .chain(root.all("Step"))
            .find(|e| e.name == "Step" && e.attr("id") == Some("142"))?;
        let child = |n: &'static str| st.all(n).next();
        let on = |n: &'static str| child(n).and_then(|e| e.attr("state")) == Some("True");
        let set = child("CustomMenuSet");
        Some(Self {
            enabled: st.attr("enable") != Some("False"),
            collapsed: on("DisableStepCollapsed"),
            file_default: on("UseAsFileDefault"),
            set: set.and_then(|e| e.attr("id")?.parse().ok()).unwrap_or(0),
            name: set
                .and_then(|e| e.attr("name"))
                .unwrap_or_default()
                .to_string(),
        })
    }

    /// The stored step.
    pub fn to_step(&self) -> crate::scripts::Step {
        let base = crate::scripts::install_menu_set();
        let flag = if self.file_default {
            crate::scripts::USE_AS_FILE_DEFAULT
        } else {
            0
        };
        crate::scripts::Step {
            enabled: self.enabled,
            reference: Some(crate::scripts::ObjRef::Object(self.set)),
            flags: base.flags | flag,
            ..base
        }
    }

    /// A stored step, the name taken from `sets`; `None` for another step.
    pub fn from_step(s: &crate::scripts::Step, sets: &BTreeMap<u32, MenuSet>) -> Option<Self> {
        if s.code != crate::scripts::INSTALL_MENU_SET {
            return None;
        }
        let set = match s.reference {
            Some(crate::scripts::ObjRef::Object(n)) => n,
            _ => 0,
        };
        Some(Self {
            enabled: s.enabled,
            collapsed: false,
            file_default: s.flags & crate::scripts::USE_AS_FILE_DEFAULT != 0,
            set,
            name: sets.get(&set).map(|x| x.name.clone()).unwrap_or_default(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn item_bytes() {
        let b = Item::build(false, COPY, false, 3).unwrap_or([0; ITEM_LEN]);
        let it = Item {
            bytes: b,
            name: None,
            install: None,
        };
        assert_eq!(&b[19..25], &[0x40, 2, 1, 3, 2, 1]);
        assert_eq!(
            (it.command(), it.sub_node(), it.overridden()),
            (COPY, Some(3), false)
        );
        assert!(Item::build(true, 0, false, 128).is_none());
    }

    /// Menus that hold each other sixty times: 60^8 items if each opened.
    #[test]
    fn menus_that_multiply() {
        let to = |id: u8| {
            let mut bytes = [0u8; ITEM_LEN];
            (bytes[0], bytes[25]) = (0x40, id);
            Item {
                bytes,
                name: None,
                install: None,
            }
        };
        let menu = |id: u8, other: u8| Menu {
            id: id.into(),
            items: vec![to(other); 60],
            ..Default::default()
        };
        let menus = BTreeMap::from([(1, menu(1, 2)), (2, menu(2, 1))]);
        let set = MenuSet {
            menus: vec![1],
            ..Default::default()
        };
        let bar = menu_bar(&menus, &set, opt::BROWSE, false, &constant_value);
        assert_eq!(bar[0].items[0].items.len(), 60);
        assert_eq!(bar[0].items.len(), 61, "with Quitter");
    }
}
