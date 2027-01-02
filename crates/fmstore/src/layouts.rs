//! LAY-01 v1.5 (layouts, parts, themes) and LAY-02 v1.9 (layout
//! objects): the catalog `04` and the theme catalog `06`.
//!
//! - [`Block`]: the tagged-field blocks (tag byte = number × 8 + kind;
//!   varint, 8-byte LE float, length + bytes), exact both ways.
//! - [`read_layouts`] / [`read_layout_header`] / [`read_layout_tree`] /
//!   [`read_layout_list`] / [`layout_number`]: entries, header, display
//!   tree, and the `LayoutNames` / `LayoutIDs` / `Get ( LayoutNumber )`
//!   list (separators counted, folders not).
//! - [`create_layout`] (form / list / table default parts),
//!   [`create_layout_separator`], [`create_layout_folder`], [`set_parts`].
//! - [`read_objects`]: LAY-02's object block `07`, part lists, `05`
//!   texts, the field index `01` and tab order `15`, as [`Object`]s whose
//!   record [`Block`] keeps every unknown field; [`add_object`] with the
//!   record builders [`field_record`], [`text_record`], [`shape_record`],
//!   [`button_record`], [`portal_record`].
//! - [`read_themes`]: `06/05/<id>` names (read only); LAY-04 is
//!   [`crate::themes`].
//!
//! Choices, each 🔸 or silent in the spec:
//! - v1.3: the tag is a varint (field 16 of kind 2 = `82 01`); field
//!   numbers above 255 are refused (none seen); a varint that is not in
//!   its shortest form is refused (it would not re-encode identically);
//! - kinds: a layout entry has a parts node `03`, a separator is `-`
//!   without one;
//! - layout names are not checked for uniqueness (a taken name index key
//!   is kept, as for scripts); an empty name is refused;
//! - new property block: `10 <occurrence> 18 00` (fields 2 and 3); a
//!   separator or folder carries the occurrence of the newest layout;
//!   header `07/<id>/30` = `00000000`, entry `0B` = `01 01`; `F1` not
//!   written;
//! - default parts: form body height 658 (L5's body, the « 110–658 » of
//!   §2.3 read as a height); table (v1.3, `L4`): navigation 110, header
//!   110, body 504, footer 22, bottom navigation 22; a new part
//!   block holds fields 1–5 only;
//! - the sub-summary sort field (part field 6) is `08 <n>` then
//!   `00 <occurrence> <field>` (SCR-15's criterion form), as in the
//!   sample;
//! - the object block is stored whole up to 1 000 bytes, else as STO-04
//!   slices (`07/00` = 4-byte length, 1 000-byte pieces, v1.2);
//! - a new object (v1.9 §2.10, [`edit_objects`]): its id is one above
//!   `05/00` and every record (🔸 or [`NewObject::id`] when above them);
//!   a top-level object's stacking entry goes after the last field-1 entry
//!   (LAY-01 v1.5: an object inside a portal or container has none) and
//!   its record at the end; it joins the part given, or ([`Place::Auto`])
//!   the part whose span holds its top (the last part below them all), and
//!   the last part grows to its bottom (Y07; 🔸 also when only its bottom
//!   is below); a field object and (v1.11, X16) a button bar join the end
//!   of the tab order (2-byte position from 1, value
//!   `00 02 01 <id> 00000000 01`; no `05/<id>/07`), 🔸 a web viewer and a
//!   slide control too; a field joins the field index; `0D` = `000C` for
//!   a text, for a field (v1.11) the 213-byte block given in §2.10;
//!   `D9` is not written;
//!   a portal its `01/<occ>/00` entry (`09`); the record's style
//!   subfields other than 5.3 are not written;
//! - v1.10 `0A`: an entry for each field, button (kind 10, v1.11: not a
//!   button bar's segment), button bar, tab control and web viewer outside
//!   a portal ([`in_spatial_index`]; 🔸 the starter files leave some out,
//!   the rule is not settled); the key's top and left are whole points
//!   (🔸 rounded, clamped to 0–65 535) of the object's absolute position
//!   (X12: a container's offset added); an add, a move (the object and
//!   what it holds) and a delete keep it; an entry of another kind is
//!   removed when its object moves; the third word is id − 1 and wraps
//!   above 65 536 (🔸);
//! - v1.9 moves: the part lists follow the top (Y06); when the moved
//!   object or one it holds is in the tab order, the order becomes the
//!   objects with a hand-set position (`05/<id>/07`, v1.10) in their `07`
//!   order, then the others by (top, left) (v1.11, X15–X17); `07` is not
//!   rewritten; a resize alone changes field 4 only;
//! - v1.9 deletes: what field 6 holds goes too (panels, segments, a
//!   portal's first object; 🔸 a portal's other objects are the caller's);
//!   ids left in another record's field 6 are removed; empty field-index
//!   nodes are removed (🔸); the tab order `15` closes up, the other
//!   objects' `07` values are kept, gaps included (v1.11, X17);
//! - v1.9 §2.4: a styled text whose header's last word has bit `01` is
//!   read whatever its other bits (🔸 words 6 and 7); written with 5, a
//!   node text without runs with 4 (« where a plain text node has 4 »);
//! - a button's 16.3 is read as a step: 16.3.1 code, 16.3.2 parameter
//!   (🔸 « a small number »: Go to Record [First] had 1), 16.3.3 flags,
//!   16.3.4 = the reference (record bytes 6–15) + 4 zeros; any other form
//!   leaves [`Object::step`] empty (the record keeps it);
//! - the button's calculation is the SCR-01 part form
//!   `11/0000/05/{04,05,06}` (O07's path); the portal filter is
//!   `25/{04,05,06}` directly (§2.6's wording);
//! - v1.2: a new layout gets theme 1 (`0B` = `01 01`) and width 1024.0
//!   (property field 8, also on separators and folders); LAY-04 v1.5
//!   §2.10: a new layout takes the file's default theme (`06/01` key
//!   `18`), else the lowest of `06`, which gets BaseCraft's own theme
//!   when empty ([`crate::themes`]); a new object's field 5 is
//!   `{1: {1: {1: 1, 2: 1, 3: [613 = 0]}}, 3: class}`; [`set_layout_width`] changes the entry's
//!   property block only, not header `07/<id>/02` (🔸).
//!
//! LAY-02 v1.3 §2.8: tab / slide controls and panels, popover buttons and
//! popovers, button bars (segments are buttons), web viewers. Field 6 of a
//! container lists its children ([`Object::children`]), whose bounds are
//! relative ([`LayoutObjects::parent`], [`LayoutObjects::absolute_bounds`]);
//! [`Object::tab`], [`Object::web_options`], [`Object::label`] (`02`),
//! [`Object::address`] (`0000/05`); the kind fields are kept whole in the
//! record. [`add_tab_control`], [`add_slide_control`], [`add_popover`],
//! [`add_button_bar`], [`add_web_viewer`], [`Place::Container`]. Choices
//! (🔸): new §2.8 records have LAY-04's style classes; children join the
//! stacking order but no part list (as a portal's object) and keep
//! [`OBJ_FLAGS`]; slide panels fill their control as tab panels do;
//! segments span the bar's height; a popover is in layout coordinates;
//! `02` and `0000/05` are read as one-byte / two-byte keys as written.
//!
//! LAY-02 v1.4 §2.9: [`Object::name`] (`05/<id>/10`, XOR-5A) and
//! [`set_object_name`] (a tab or slide control names its front panel);
//! the popover button's 17.3 is its popover, added before it
//! ([`LayoutObjects::popover_of`], [`LayoutObjects::button_of`]); the tab
//! control's 13.5 is its default front tab ([`LayoutObjects::front_panel`],
//! [`LayoutObjects::is_front`], [`set_default_tab`]).
//!
//! LAY-05 v1.0 (« Masquer objet quand », conditional formatting):
//! [`Object::hide`] (`05/<id>/8D`), [`Object::conditions`] (`05/<id>/8A`)
//! with their [`Effects`]; [`set_object_hide`], [`set_conditions`].
//! v1.1: a colour (property field 5) is a nested block of four 32-bit LE
//! floats (kind 5, fields 1–4: red, green, blue, alpha); the block is
//! 1 = mask, 2 = { 1 = { 1 = { 1 = 1, 2 = 1, 3 = { 1 = 7, 65, 67, 70,
//! 504, 505 } }, 1 = { 1 = 4, 2 = 1, 3 = { 1 = 514 } } }, 3 = 0 }, 3 =
//! operator; [`Condition::second`] is key `06`. Choices (🔸):
//! - [`Effects::style`] applies bold / italic on 2, strikethrough (504) /
//!   underline (505) on 1, the text colour when mask bit 2 is set and
//!   (v1.2 §2.5) the fill (7) when bit 4 is; the icon (514) is read but
//!   never applied (🔸 its bit), and a new block writes it as observed
//!   (`0,0,0,0`), the fill white when unused; field 3 of field 2 is
//!   always 0;
//! - v1.2: mask bit 1 is the condition's on/off checkbox
//!   ([`Effects::is_on`]); a new block is on;
//! - [`set_conditions`] rewrites `8A` whole (unknown keys of the old
//!   condition nodes are not kept); no condition writes no `8A`.
//!
//! LAY-06 v1.0 (anchors, tab order): field 3's high bits
//! ([`ANCHOR_LEFT`] …) through [`set_anchors`] and [`Object::bounds_in`];
//! [`set_object_hide`] / [`set_conditions`] keep [`HAS_HIDE`] /
//! [`HAS_CONDITIONS`] in step with `8D` / `8A`; the tab order is key `15`
//! and each object's `05/<id>/07` ([`Object::tab_rank`]), written together
//! by [`set_tab_order`] (LAY-02 v1.10: `07` is a hand-set position;
//! [`add_object`] writes `15` only; key `15` is read first, the ranks only
//! without it). Choices (🔸): [`display_area`]'s frame (16 ×
//! 143 points, a 17-point scroll bar when the layout is taller) fits the
//! three measured windows; growth is never negative. v1.2 §2.5: no anchor
//! on top nor bottom moves the object down by half the vertical growth.
//!
//! LAY-07 v1.0 (views): [`Views`] from key `F1` (8 bytes, big-endian in
//! [`LayoutEntry::f1`]): byte 7 the default view (`08` Form, `0A` List,
//! `4A` Table), byte 8 bits `02` / `04` / `08` Form / List / Table not
//! allowed. [`set_layout_views`] writes the entry's `F1` and the catalogue
//! copy `04/01/07/<id>/F1` together. Choices (🔸): bytes 1–6 and byte 8's
//! other bits (`21`) are kept as found (the entry's copy, else the
//! catalogue's); without either copy they are the usual ones
//! ([`F1_USUAL`]); byte 7 decodes by bit (`40` Table, else `02`
//! List, else Form), so an absent `F1` is Form with every view allowed.

use std::collections::{BTreeMap, BTreeSet};

use crate::scripts::{
    self, Calc, F0_END, F0_FOLDER, F0_HIDDEN, FieldRef, ScriptError, SortEntry, Step, add_to,
    flags, place_in, sort_of,
};
use crate::stream::{FullKey, Key};
use crate::tables::{
    Author, ENTRIES, HEADER, Items, Meta, NAME, TableError, commit, get, get_text, id_value, items,
    join, key_number, marker, new_uid, parse_id_value, parse_key_number, read_cat, read_meta,
    remove_under, set_text, touch, under,
};
use crate::themes::ObjectStyle;
use crate::tree::{ItemKey, ItemKind};
use crate::update::Layout as Storage;

/// The layout catalog `04`.
pub const LAYOUTS: u8 = 0x04;
/// The most rows a portal is drawn with: a damaged count would draw for
/// ever.
pub const MAX_PORTAL_ROWS: f64 = 10_000.0;
/// The theme catalog `06`.
pub const THEMES: u8 = 0x06;

const PROPS: u8 = 0x02;
const PARTS: u8 = 0x03;
const OBJECTS: u8 = 0x07;
const PER_OBJECT: u8 = 0x05;
const FIELD_INDEX: u8 = 0x01;
const TAB_ORDER: u8 = 0x15;
const NAMES: u8 = 0x07;
const UID: u8 = 0xD8;
const TEXT: u8 = 0x01;
const THEME: u8 = 0x0B;
const SORT: u8 = 0x0A;
const FILTER: u8 = 0x25;
const STEP_CALC: u8 = 0x11;
const LABEL: u8 = 0x02;
/// LAY-03 §2.7: a field object's data format.
const FORMAT: u8 = 0x0D;
/// LAY-05 §2.4: « Masquer objet quand » and conditional formatting.
const HIDE: u8 = 0x8D;
/// APP-13 v1.3.1 §2.6.1: any object's accessibility title and help, same
/// keys as [`PLACEHOLDER`].
const ACC_TITLE: u8 = 0x04;
const ACC_HELP: u8 = 0x05;
/// v1.13 §2.11: a field's placeholder text.
const PLACEHOLDER: u8 = 0x06;
/// v1.19 §2.11: a field's *Défini par calcul* entry calculation (Browse
/// mode), same keys as [`PLACEHOLDER`].
const ENTRY_CALC: u8 = 0x92;
/// LAY-09 v1.11 §2.1.4: a text object's layout calculations
/// (`<<ƒ:formula>>`), `90/00/05` for the first.
const TEXT_CALCS: u8 = 0x90;
const CONDITIONS: u8 = 0x8A;
/// LAY-06 §2.3: an object's tab-order position (2 bytes) in its node.
const TAB_RANK: u8 = 0x07;
/// LAY-02 v1.4 §2.9: an object's name (*Nom*), XOR-5A text.
const OBJECT_NAME: u8 = 0x10;
/// LAY-02 v1.10 §2.10: the index of tab-stop objects by position.
const SPATIAL: u8 = 0x0A;
/// LAY-02 v1.9 §2.1: the object-name index.
const NAME_INDEX: u8 = 0x08;
/// [`TableView`].
const TABLE: u8 = 0x0D;
/// A column of a [`TableView`] that does not show (field 3): it keeps its
/// bounds, and the next one starts where it does.
pub const HIDDEN_COLUMN: u64 = 0x1000;
/// A column of a [`TableView`] whose field is not on the form (field 3).
pub const ADDED_COLUMN: u64 = 0x2000;
/// Field 3 of every column, and the bit of the one that adds one, « + ».
const COLUMN_FLAGS: u64 = 0x3000_0080;
const PLUS_COLUMN: u64 = 0x0400_0000;

/// Part types (LAY-01 §2.3, field 1).
pub const PART_TITLE_HEADER: u64 = 0;
pub const PART_HEADER: u64 = 1;
pub const PART_LEADING_SUMMARY: u64 = 2;
/// PRN-01 v1.2 §2.5: a sub-summary printed above its records.
pub const PART_SUB_SUMMARY_ABOVE: u64 = 3;
pub const PART_BODY: u64 = 4;
pub const PART_SUB_SUMMARY_BELOW: u64 = 5;
/// PRN-01 v1.2 §2.5: the trailing grand summary (*Récapitulatif de pied
/// de page*).
pub const PART_TRAILING_SUMMARY: u64 = 6;
pub const PART_FOOTER: u64 = 7;
pub const PART_TITLE_FOOTER: u64 = 8;
pub const PART_TOP_NAVIGATION: u64 = 12;
pub const PART_BOTTOM_NAVIGATION: u64 = 13;

/// Object kinds (LAY-02 §2.2, field 1).
pub const OBJ_FIELD: u64 = 1;
pub const OBJ_TEXT: u64 = 2;
pub const OBJ_LINE: u64 = 4;
pub const OBJ_RECTANGLE: u64 = 5;
/// LAY-14 §2.3: a group (field 6 = its members, bounds relative).
pub const OBJ_GROUP: u64 = 8;
pub const OBJ_PORTAL: u64 = 9;
pub const OBJ_BUTTON: u64 = 10;
/// LAY-02 v1.3 §2.8 kinds. A button-bar segment is a button (10).
pub const OBJ_TAB_CONTROL: u64 = 11;
pub const OBJ_TAB_PANEL: u64 = 12;
pub const OBJ_WEB_VIEWER: u64 = 13;
pub const OBJ_POPOVER_BUTTON: u64 = 14;
pub const OBJ_POPOVER: u64 = 15;
pub const OBJ_SLIDE_CONTROL: u64 = 16;
pub const OBJ_SLIDE_PANEL: u64 = 17;
pub const OBJ_BUTTON_BAR: u64 = 18;
pub const OBJ_SEGMENT: u64 = OBJ_BUTTON;
/// §2.8: field 3 bit of a popover button and of a segment (🔸 « is a
/// button »).
pub const IS_BUTTON: u64 = 0x0000_0008;
/// §2.8: web viewer 11.1, `WEBV` read big-endian, and 11.3 with the
/// default options (🔸 the bit of each option).
pub const WEBV: u64 = 0x5745_4256;
pub const WEB_DEFAULT_OPTIONS: u64 = 0x800D;
/// Field 3 of an object on the layout.
pub const OBJ_FLAGS: u64 = 0x3040_0000;
/// Field 3's extra bit for an object inside a portal.
pub const IN_PORTAL: u64 = 0x0002_0000;
/// LAY-06 v1.7 §2.5 (V24), LAY-02 v1.8: field 3 bit of the objects that
/// were selected in layout mode when the layout was saved (not tied to
/// rotation, local styles or containers). Part of [`OBJ_FLAGS`], as
/// FileMaker leaves a new object selected; writers outside layout mode
/// keep it as read, paste drops it.
pub const SELECTED_AT_SAVE: u64 = 0x0040_0000;
/// LAY-06 §2.3: the anchors, field 3's four high bits (default left +
/// top).
pub const ANCHOR_LEFT: u64 = 0x1000_0000;
pub const ANCHOR_TOP: u64 = 0x2000_0000;
pub const ANCHOR_RIGHT: u64 = 0x4000_0000;
pub const ANCHOR_BOTTOM: u64 = 0x8000_0000;
pub const ANCHORS: u64 = 0xF000_0000;
/// LAY-06 v1.3 §2.5: the bits of clipboard layout XML's `flags` copied
/// into field 3 as they are: 1, 4 … `00010000`, `00200000`, `01000000` …
/// `08000000`. The others below the anchors (2, `00020000` … `00100000`,
/// `00400000`, `00800000`) are dropped.
pub const XML_FLAGS_COPIED: u64 = 0x0F21_FFFD;

/// LAY-06 v1.3 §2.5: field 3 from clipboard layout XML's `flags`: the
/// left and top anchor bits inverted (set = no anchor), right and bottom
/// as they are, [`XML_FLAGS_COPIED`] copied, the rest dropped. The same
/// mapping gives the XML `flags` of a stored word (the kept bits).
pub fn flags_from_xml(xml: u64) -> u64 {
    (!xml & (ANCHOR_LEFT | ANCHOR_TOP)) | (xml & (ANCHOR_RIGHT | ANCHOR_BOTTOM | XML_FLAGS_COPIED))
}
/// PRN-01 v1.2 §2.5: field 3's « Masquer à l'impression » and « Glisser
/// vers la gauche » bits.
pub const OBJ_HIDE_WHEN_PRINTING: u64 = 0x0000_0200;
pub const OBJ_SLIDE_LEFT: u64 = 0x0000_0020;
/// The other options of an object that slides on paper: up, with the part's
/// lower edge, and past the objects right above it only.
pub const OBJ_SLIDE_UP: u64 = 0x0000_0010;
pub const OBJ_RESIZE_PART: u64 = 0x0000_0040;
pub const OBJ_SLIDE_DIRECTLY_ABOVE: u64 = 0x0000_8000;
/// LAY-06 v1.6 §2.5: field 51 of a field object, its label's id.
pub const OBJ_LABEL_KEY: u8 = 51;
/// PRN-01 v1.2 §2.5 / v1.3 §2.6: a part's field 2 bits: « Saut de page
/// avant chaque occurrence » (1), « Saut de page après *n* occurrence(s) »
/// (2, *n* in field 3), « N° de page initial après chaque occurrence »
/// (4), « Autoriser le chevauchement sur deux pages » (64) and « Ne pas
/// placer le reste sur la page suivante » (256, stored with 64), and
/// [`PART_RESIZED`]. The other bits are kept as read (🔸 the body's 1024).
pub const PART_PAGE_BREAK_BEFORE: u64 = 1;
pub const PART_PAGE_BREAK_AFTER: u64 = 2;
pub const PART_RESTART_PAGE_NUMBERS: u64 = 4;
pub const PART_ALLOW_BREAK: u64 = 64;
pub const PART_DISCARD_REMAINDER: u64 = 256;
/// Set while an object of the part has « Also resize enclosing part »
/// ([`OBJ_RESIZE_PART`]): FileMaker Pro 26 prints a part without it as tall
/// as it is (docs/SLIDING.md).
pub const PART_RESIZED: u64 = 128;
/// LAY-06 §2.3: field 3 bits set with a hide condition (`8D`) and with
/// conditional formatting (`8A`).
pub const HAS_HIDE: u64 = 0x0000_0004;
pub const HAS_CONDITIONS: u64 = 0x0000_0001;
/// LAY-05 v1.3 §2.6 / LAY-06 v1.2 §2.5: « Appliquer en mode Recherche »
/// on the object's hide condition (M04: `30000004` without, `30000104`
/// with it).
pub const HIDE_IN_FIND: u64 = 0x0000_0100;

/// LAY-02 v1.13 §2.11: the bits of a field object's 8.1 (the clipboard's
/// `FieldObj flags`), one per Inspector › *Données* option. A field placed
/// with the defaults has [`FO_DEFAULT`] (*Tabulation* only).
pub const FO_SELECT_ALL: u64 = 0x2;
/// *En mode Utilisation* / *En mode Recherche*: *Visualisable uniquement*.
pub const FO_BROWSE_VIEW: u64 = 0x4;
pub const FO_FIND_VIEW: u64 = 0x10;
/// *Passer à l'objet suivant avec* › *Tabulation*, *Retour*, *Entrée*.
pub const FO_NEXT_TAB: u64 = 0x20;
pub const FO_NEXT_RETURN: u64 = 0x40;
pub const FO_NEXT_ENTER: u64 = 0x80;
/// *Afficher la barre de défilement vertical* (with style [`STYLE_FIELD_SCROLL`]).
pub const FO_SCROLL_BAR: u64 = 0x100;
/// *Ne pas appliquer la vérification orthographique visuelle*.
pub const FO_NO_SPELL: u64 = 0x2000;
/// Set when *Inclure la rubrique dans la recherche rapide* is off.
pub const FO_NO_QUICK_FIND: u64 = 0x8000;
/// v1.15 §2.11.1 (correction of v1.13): the field object has a
/// placeholder (any `<PlaceholderText>`).
pub const FO_HAS_PLACEHOLDER: u64 = 0x2_0000;
/// v1.15 §2.11.1: the placeholder is not shown in Find mode (XML
/// `findMode="False"`).
pub const FO_PLACEHOLDER_NO_FIND: u64 = 0x1_0000;
/// *Sélectionnable uniquement*, in Browse and in Find mode.
pub const FO_BROWSE_SELECT: u64 = 0x100_0000;
pub const FO_FIND_SELECT: u64 = 0x200_0000;
/// v1.19 §2.11: *Défini par calcul* in Browse mode (both bits; X47:
/// 8.1 = `0x1000024` with *Tabulation*).
pub const FO_BROWSE_CALC: u64 = FO_BROWSE_SELECT | FO_BROWSE_VIEW;
pub const FO_DEFAULT: u64 = FO_NEXT_TAB;
/// §2.11: 5.3 of a field without and with the vertical scroll bar.
pub const STYLE_FIELD: u64 = 61;
pub const STYLE_FIELD_SCROLL: u64 = 68;

/// v1.15 §2.11.1: `flags` with the two placeholder bits as the
/// `<PlaceholderText>` element gives them, whatever they were: none
/// (`None`), shown in Find mode (`Some(true)`), not shown (`Some(false)`).
pub fn with_placeholder(flags: u64, find: Option<bool>) -> u64 {
    let bits = match find {
        None => 0,
        Some(true) => FO_HAS_PLACEHOLDER,
        Some(false) => FO_HAS_PLACEHOLDER | FO_PLACEHOLDER_NO_FIND,
    };
    flags & !(FO_HAS_PLACEHOLDER | FO_PLACEHOLDER_NO_FIND) | bits
}

/// v1.15 §2.11.1 (X43): 5.3 of a field with control style `display`;
/// only the edit box takes [`STYLE_FIELD_SCROLL`] with [`FO_SCROLL_BAR`].
pub fn field_style(display: u64, flags: u64) -> u64 {
    match display {
        DISPLAY_POPUP => 63,
        DISPLAY_CHECKBOX => 64,
        DISPLAY_RADIO => 65,
        DISPLAY_EDIT if flags & FO_SCROLL_BAR != 0 => STYLE_FIELD_SCROLL,
        _ => STYLE_FIELD,
    }
}

/// §2.11 *Comportement d'entrée de rubrique*, per mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FieldEntry {
    /// *Modifiable* (default).
    Editable,
    /// *Sélectionnable uniquement*.
    Selectable,
    /// *Visualisable uniquement*.
    ViewOnly,
    /// *Défini par calcul*: v1.19, the calculation at `05/<id>/92`; v1.21:
    /// in Find mode too, as an entry condition.
    Calculated,
}

impl FieldEntry {
    /// In list order.
    pub const ALL: [FieldEntry; 4] = [
        Self::Editable,
        Self::Selectable,
        Self::ViewOnly,
        Self::Calculated,
    ];

    /// The (select, view) bits of Browse or Find mode.
    fn bits(find: bool) -> (u64, u64) {
        if find {
            (FO_FIND_SELECT, FO_FIND_VIEW)
        } else {
            (FO_BROWSE_SELECT, FO_BROWSE_VIEW)
        }
    }

    /// The choice stored in 8.1 `flags` for Browse (`find` false) or Find.
    pub fn of(flags: u64, find: bool) -> Self {
        let (s, v) = Self::bits(find);
        match (flags & s != 0, flags & v != 0) {
            (false, false) => Self::Editable,
            (true, false) => Self::Selectable,
            (false, true) => Self::ViewOnly,
            (true, true) => Self::Calculated,
        }
    }

    /// `flags` with this choice for Browse (`find` false) or Find.
    pub fn store(self, flags: u64, find: bool) -> u64 {
        let (s, v) = Self::bits(find);
        let set = match self {
            Self::Editable => 0,
            Self::Selectable => s,
            Self::ViewOnly => v,
            Self::Calculated => s | v,
        };
        flags & !(s | v) | set
    }

    /// LAY-02 v1.21 §2.11: *Défini par calcul* in Browse or Find mode,
    /// which keeps the one `CanEntryCalc` (`92`).
    pub fn calculated(flags: u64) -> bool {
        [false, true]
            .iter()
            .any(|&f| Self::of(flags, f) == Self::Calculated)
    }

    /// The Inspector's French label.
    pub fn label(self) -> &'static str {
        match self {
            Self::Editable => "Modifiable",
            Self::Selectable => "Sélectionnable uniquement",
            Self::ViewOnly => "Visualisable uniquement",
            Self::Calculated => "Défini par calcul",
        }
    }
}

/// §2.11 *Définir une méthode de saisie*: 8.4 (XML `inputMode`) and the
/// French label, in list order.
pub const INPUT_METHODS: [(u64, &str); 8] = [
    (0, "Automatique"),
    (128, "Synchroniser avec la langue de la rubrique"),
    (130, "Latin"),
    (131, "Hiragana"),
    (132, "Katakana pleine largeur"),
    (133, "Alphanumérique pleine largeur"),
    (134, "Katakana demi-largeur"),
    (135, "Alphanumérique demi-largeur"),
];

/// §2.11 *Type de clavier tactile*: 8.7 (XML `keyboardType`) and the
/// French label, in list order.
pub const KEYBOARDS: [(u64, &str); 8] = [
    (1, "Type de données par défaut"),
    (2, "ASCII"),
    (3, "URL"),
    (4, "E-mail"),
    (5, "Pavé 10 touches"),
    (6, "Pavé numérique"),
    (7, "Nombre et ponctuation"),
    (8, "Téléphone"),
];
/// LAY-06 (🔸 measured on one window): the display area is the window
/// less 8 points left and right, 135 above (CAL-21's origin) and 8 below,
/// less a 17-point vertical scroll bar when the layout is taller.
pub const FRAME_WIDTH: f64 = 16.0;
pub const FRAME_HEIGHT: f64 = 143.0;
pub const SCROLL_BAR: f64 = 17.0;
/// Control styles (8.5, LAY-02 v1.1). 5 is 🔸 (greyed edit box).
pub const DISPLAY_EDIT: u64 = 0;
pub const DISPLAY_DROPDOWN: u64 = 1;
pub const DISPLAY_POPUP: u64 = 2;
pub const DISPLAY_CHECKBOX: u64 = 3;
pub const DISPLAY_RADIO: u64 = 4;
pub const DISPLAY_CALENDAR: u64 = 6;
/// 15.3: « Filtrer les enregistrements de la table externe » is on.
pub const PORTAL_FILTER_ON: u64 = 0x80;
/// 15.3: « Barre de défilement vertical » (v1.6).
pub const PORTAL_SCROLL_BAR: u64 = 0x01;
/// Layout width of a new layout (v1.2, property field 8).
pub const DEFAULT_WIDTH: f64 = 1024.0;

// ---------------------------------------------------------------- blocks

/// One field value of a [`Block`].
#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    /// Kind 0.
    Int(u64),
    /// Kind 1 (bit-exact through `from_le_bytes` / `to_le_bytes`).
    Float(f64),
    /// Kind 2: text, raw bytes or a nested block ([`Block::block`]).
    Bytes(Vec<u8>),
    /// Kind 5: a 4-byte little-endian float (LAY-05 v1.1 colours).
    F32(f32),
}

/// A tagged block: its fields in stored order, repeats included.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Block(pub Vec<(u8, Value)>);

fn varint(r: &mut &[u8]) -> Option<u64> {
    let mut n = 0u64;
    for i in 0..10 {
        let (&b, rest) = r.split_first()?;
        *r = rest;
        n |= u64::from(b & 0x7F).checked_shl(7 * i)?;
        if b & 0x80 == 0 {
            // Shortest form only: a last byte of 0 after others is padding.
            return (b != 0 || i == 0).then_some(n);
        }
    }
    None
}

fn put_varint(out: &mut Vec<u8>, mut n: u64) {
    while n >= 0x80 {
        out.push(n as u8 | 0x80);
        n >>= 7;
    }
    out.push(n as u8);
}

impl Block {
    /// The fields of `b`; `None` if `b` is not exactly a block.
    pub fn decode(mut b: &[u8]) -> Option<Self> {
        let mut out = vec![];
        while !b.is_empty() {
            let tag = varint(&mut b)?;
            let v = match tag & 7 {
                0 => Value::Int(varint(&mut b)?),
                1 => {
                    let (f, rest) = b.split_first_chunk::<8>()?;
                    b = rest;
                    Value::Float(f64::from_le_bytes(*f))
                }
                2 => {
                    let n = usize::try_from(varint(&mut b)?).ok()?;
                    let (v, rest) = b.split_at_checked(n)?;
                    b = rest;
                    Value::Bytes(v.to_vec())
                }
                5 => {
                    let (f, rest) = b.split_first_chunk::<4>()?;
                    b = rest;
                    Value::F32(f32::from_le_bytes(*f))
                }
                _ => return None,
            };
            out.push((u8::try_from(tag >> 3).ok()?, v));
        }
        Some(Self(out))
    }

    /// The stored bytes; each tag is a varint (v1.3).
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![];
        for (n, v) in &self.0 {
            let tag = u64::from(*n) << 3;
            match v {
                Value::Int(i) => {
                    put_varint(&mut out, tag);
                    put_varint(&mut out, *i);
                }
                Value::Float(f) => {
                    put_varint(&mut out, tag | 1);
                    out.extend_from_slice(&f.to_le_bytes());
                }
                Value::Bytes(b) => {
                    put_varint(&mut out, tag | 2);
                    put_varint(&mut out, b.len() as u64);
                    out.extend_from_slice(b);
                }
                Value::F32(f) => {
                    put_varint(&mut out, tag | 5);
                    out.extend_from_slice(&f.to_le_bytes());
                }
            }
        }
        out
    }

    /// Every value of field `n`, in order.
    pub fn all(&self, n: u8) -> impl Iterator<Item = &Value> {
        self.0.iter().filter(move |f| f.0 == n).map(|f| &f.1)
    }

    pub fn get(&self, n: u8) -> Option<&Value> {
        self.all(n).next()
    }

    pub fn int(&self, n: u8) -> Option<u64> {
        match self.get(n)? {
            Value::Int(i) => Some(*i),
            _ => None,
        }
    }

    /// Field `n` as a float, of kind 1 or 5.
    pub fn float(&self, n: u8) -> Option<f64> {
        match self.get(n)? {
            Value::Float(f) => Some(*f),
            Value::F32(f) => Some(f64::from(*f)),
            _ => None,
        }
    }

    pub fn bytes(&self, n: u8) -> Option<&[u8]> {
        match self.get(n)? {
            Value::Bytes(b) => Some(b),
            _ => None,
        }
    }

    /// Field `n` decoded as a nested block.
    pub fn block(&self, n: u8) -> Option<Block> {
        Block::decode(self.bytes(n)?)
    }

    /// Replaces the first field `n`, or inserts it before the first field
    /// numbered above `n`.
    pub fn set(&mut self, n: u8, v: Value) {
        if let Some(f) = self.0.iter_mut().find(|f| f.0 == n) {
            f.1 = v;
        } else {
            let at = self.0.iter().position(|f| f.0 > n).unwrap_or(self.0.len());
            self.0.insert(at, (n, v));
        }
    }
}

fn ints(fields: &[(u8, u64)]) -> Block {
    Block(fields.iter().map(|&(n, v)| (n, Value::Int(v))).collect())
}

fn nested(b: &Block) -> Value {
    Value::Bytes(b.encode())
}

// ---------------------------------------------------------------- catalog

/// What an entry of `04` is (§2.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Layout,
    Folder,
    FolderEnd,
    Separator,
}

impl Kind {
    fn script_kind(self) -> scripts::Kind {
        match self {
            Kind::Layout => scripts::Kind::Script,
            Kind::Folder => scripts::Kind::Folder,
            Kind::FolderEnd => scripts::Kind::FolderEnd,
            Kind::Separator => scripts::Kind::Separator,
        }
    }
}

/// One part `03/<n>` (§2.3).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    /// `02`.
    pub block: Block,
    /// `07`: its object ids (LAY-02 §2.1).
    pub objects: Vec<u32>,
}

impl Part {
    /// A part of type `kind` at `top`, `height` points high: fields 1–5.
    pub fn new(kind: u64, top: f64, height: f64) -> Self {
        let mut block = ints(&[(1, kind), (2, 0), (3, 0)]);
        block.0.push((4, Value::Float(top)));
        block.0.push((5, Value::Float(height)));
        Self {
            block,
            objects: vec![],
        }
    }

    /// Field 1, the part type.
    pub fn kind(&self) -> Option<u64> {
        self.block.int(1)
    }

    pub fn top(&self) -> Option<f64> {
        self.block.float(4)
    }

    pub fn height(&self) -> Option<f64> {
        self.block.float(5)
    }

    /// Field 2, the options word (PRN-01 v1.2 §2.5), 0 when absent.
    pub fn options(&self) -> u64 {
        self.block.int(2).unwrap_or(0)
    }

    /// « Saut de page avant chaque occurrence ».
    pub fn page_break_before(&self) -> bool {
        self.options() & PART_PAGE_BREAK_BEFORE != 0
    }

    /// Sets field 2 to `options`.
    pub fn with_options(mut self, options: u64) -> Self {
        self.block.set(2, Value::Int(options));
        self
    }

    /// Field 3, the *n* of « Saut de page après *n* occurrence(s) »
    /// (PRN-01 v1.3 §2.6), 0 when absent.
    pub fn every(&self) -> u64 {
        self.block.int(3).unwrap_or(0)
    }

    /// Sets field 3 to `n`.
    pub fn with_every(mut self, n: u64) -> Self {
        self.block.set(3, Value::Int(n));
        self
    }

    /// Field 6 of a sub-summary: its sort field.
    pub fn sort_field(&self) -> Option<FieldRef> {
        let b = self.block.bytes(6)?;
        let (&[0x08, n], r) = b.split_first_chunk::<2>()? else {
            return None;
        };
        let (&0, r) = r.split_first()? else {
            return None;
        };
        if usize::from(n) != r.len() + 1 {
            return None;
        }
        let (o, f) = r.split_at_checked(usize::from(*r.first()?) + 1)?;
        Some(FieldRef {
            occurrence: parse_id_value(o)?,
            field: parse_id_value(f)?,
        })
    }

    /// Sets field 6 to `f` (a sub-summary's sort field).
    pub fn with_sort_field(mut self, f: FieldRef) -> Option<Self> {
        let k = [vec![0], id_value(f.occurrence)?, id_value(f.field)?].concat();
        let v = [vec![0x08, u8::try_from(k.len()).ok()?], k].concat();
        self.block.set(6, Value::Bytes(v));
        Some(self)
    }
}

/// One entry `04/05/<id>`.
#[derive(Debug, Clone, PartialEq)]
pub struct LayoutEntry {
    pub id: u32,
    /// `10`.
    pub name: String,
    /// `F0`, 0 when absent.
    pub f0: u64,
    /// `F1`, 0 when absent.
    pub f1: u64,
    /// `02`, the property block, raw.
    pub props: Option<Vec<u8>>,
    /// `03/1…n`, top to bottom; `None` when there is no parts node.
    pub parts: Option<Vec<Part>>,
    /// `0B` (v1.2): the theme's id in the catalog `06`.
    pub theme: Option<u32>,
    pub uid: Option<Vec<u8>>,
    pub meta: Meta,
}

impl LayoutEntry {
    pub fn kind(&self) -> Kind {
        if self.f0 & F0_FOLDER != 0 {
            Kind::Folder
        } else if self.f0 & F0_END != 0 {
            Kind::FolderEnd
        } else if self.name == "-" && self.parts.is_none() {
            Kind::Separator
        } else {
            Kind::Layout
        }
    }

    /// « Afficher dans les menus de modèle ».
    pub fn in_menu(&self) -> bool {
        self.f0 & F0_HIDDEN == 0
    }

    /// Field 2 of the property block: the table occurrence.
    pub fn occurrence(&self) -> Option<u32> {
        occurrence_of(self.props.as_deref()?)
    }

    /// SCH-08 §2.3: field 3 of the property block, the menu set id
    /// (0 = *[Menus par défaut du fichier]*, 🔸).
    pub fn menu_set(&self) -> u32 {
        Block::decode(self.props.as_deref().unwrap_or_default())
            .and_then(|b| u32::try_from(b.int(3)?).ok())
            .unwrap_or(0)
    }

    /// Field 8 of the property block (v1.2): the width in points.
    pub fn width(&self) -> Option<f64> {
        Block::decode(self.props.as_deref()?)?.float(8)
    }

    /// The bottom of the last part.
    pub fn height(&self) -> Option<f64> {
        let p = self.parts.as_ref()?.last()?;
        Some(p.top()? + p.height()?)
    }
}

fn occurrence_of(props: &[u8]) -> Option<u32> {
    u32::try_from(Block::decode(props)?.int(2)?).ok()
}

/// A header summary `04/01/07/<id>`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Summary {
    pub name: String,
    /// `02`, raw.
    pub props: Option<Vec<u8>>,
    pub f0: u64,
    pub f1: u64,
}

/// The header `04/01` (§2.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LayoutHeader {
    /// `00`.
    pub last_id: Option<u32>,
    /// `04`.
    pub count: u32,
    /// `01`: name collation key → id.
    pub by_name: BTreeMap<Key, u32>,
    /// `03`: display position (from 1) → id.
    pub order: BTreeMap<u32, u32>,
    /// `07/<id>`.
    pub summaries: BTreeMap<u32, Summary>,
    /// `20` (🔸 `04`).
    pub flag: Option<Vec<u8>>,
    pub uid: Option<Vec<u8>>,
    pub meta: Meta,
}

/// The display tree of `04/01/03`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeNode {
    Layout(u32),
    Separator(u32),
    Folder {
        id: u32,
        /// The folder end's id; `None` when the order has none.
        end: Option<u32>,
        children: Vec<TreeNode>,
    },
}

fn base() -> Vec<Key> {
    vec![vec![LAYOUTS]]
}

pub(crate) fn entry_path(id: u32) -> Result<FullKey, ScriptError> {
    let key = key_number(id).ok_or(TableError::NoId)?;
    Ok(join(&base(), &[&[ENTRIES], &key]))
}

pub(crate) fn knum(n: u32) -> Result<Key, ScriptError> {
    Ok(key_number(n).ok_or(TableError::NoId)?)
}

fn idv(n: u32) -> Result<Vec<u8>, ScriptError> {
    Ok(id_value(n).ok_or(TableError::NoId)?)
}

fn malformed(what: &'static str) -> ScriptError {
    ScriptError::Malformed(what)
}

fn header_of(m: &Items) -> LayoutHeader {
    let c = read_cat(m, &base());
    let n = join(&base(), &[&[HEADER], &[NAMES]]);
    let mut summaries = BTreeMap::new();
    for k in m.keys() {
        if k.full.len() == n.len() + 2 && k.full.starts_with(&n) && k.full[n.len() + 1] == [NAME] {
            let at = &k.full[..=n.len()];
            if let (Some(id), Some(name)) = (parse_key_number(&at[n.len()]), get_text(m, &k.full)) {
                let s = Summary {
                    name,
                    props: get(m, join(at, &[&[PROPS]])).cloned(),
                    f0: flags(m, at, 0xF0),
                    f1: flags(m, at, 0xF1),
                };
                summaries.insert(id, s);
            }
        }
    }
    LayoutHeader {
        last_id: c.last_id,
        count: c.count,
        by_name: c.names,
        order: c.order,
        summaries,
        flag: get(m, join(&base(), &[&[HEADER], &[0x20]])).cloned(),
        uid: c.uid,
        meta: c.meta,
    }
}

/// `n` length-prefixed ids after a 4-byte count (part object lists).
fn parse_id_list(v: &[u8]) -> Option<Vec<u32>> {
    let (n, mut r) = v.split_first_chunk::<4>()?;
    let mut out = vec![];
    for _ in 0..u32::from_be_bytes(*n) {
        let (&len, rest) = r.split_first()?;
        let (id, rest) = rest.split_at_checked(usize::from(len))?;
        out.push(parse_id_value(id)?);
        r = rest;
    }
    r.is_empty().then_some(out)
}

fn encode_id_list(ids: &[u32]) -> Result<Vec<u8>, ScriptError> {
    let n = u32::try_from(ids.len()).map_err(|_| malformed("object list"))?;
    let mut out = n.to_be_bytes().to_vec();
    for &id in ids {
        let v = idv(id)?;
        out.push(v.len() as u8);
        out.extend(v);
    }
    Ok(out)
}

fn parts_of(m: &Items, e: &[Key]) -> Result<Option<Vec<Part>>, ScriptError> {
    let p = join(e, &[&[PARTS]]);
    if crate::tables::under(m, &p).next().is_none() {
        return Ok(None);
    }
    let n = get(m, join(&p, &[&[0]]))
        .and_then(|v| parse_id_value(v))
        .unwrap_or(0);
    let mut out = vec![];
    for i in 1..=n {
        let at = join(&p, &[&knum(i)?]);
        let block = match get(m, join(&at, &[&[PROPS]])) {
            Some(v) => Block::decode(v).ok_or(malformed("part block"))?,
            None => Block::default(),
        };
        let objects = match object_bytes(m, &at)? {
            Some(v) => parse_id_list(&v).ok_or(malformed("part object list"))?,
            None => vec![],
        };
        out.push(Part { block, objects });
    }
    Ok(Some(out))
}

fn layouts_of(m: &Items) -> Result<BTreeMap<u32, LayoutEntry>, ScriptError> {
    let mut out = BTreeMap::new();
    for e in read_cat(m, &base()).entries.into_values() {
        let at = entry_path(e.id)?;
        let l = LayoutEntry {
            id: e.id,
            name: e.name,
            f0: flags(m, &at, 0xF0),
            f1: flags(m, &at, 0xF1),
            props: get(m, join(&at, &[&[PROPS]])).cloned(),
            parts: parts_of(m, &at)?,
            theme: get(m, join(&at, &[&[THEME]])).and_then(|v| parse_id_value(v)),
            uid: e.uid,
            meta: read_meta(m, &at),
        };
        out.insert(e.id, l);
    }
    Ok(out)
}

/// The header of the catalog `04`.
pub fn read_layout_header(file: &[u8]) -> Result<LayoutHeader, ScriptError> {
    Ok(header_of(&crate::tables::items_under(file, &base())?))
}

/// Every entry of `04` (layouts, folders, folder ends, separators), by id.
pub fn read_layouts(file: &[u8]) -> Result<BTreeMap<u32, LayoutEntry>, ScriptError> {
    layouts_of(&crate::tables::items_under(file, &base())?)
}

/// `0D`: a layout's Table View, a layout of its own. Its header is the
/// column headings, its body a row; each column is a field object as wide as
/// the column ([`HIDDEN_COLUMN`], [`ADDED_COLUMN`]). The object without a
/// field is the column that adds one.
#[derive(Debug, Clone, PartialEq)]
pub struct TableView {
    pub parts: Vec<Part>,
    pub objects: LayoutObjects,
}

/// The whole catalog `04` from one reading: its header, every entry, each
/// entry's objects (LAY-02; empty for an entry without `07`) and the
/// layout and object triggers (SCR-04).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutCatalog {
    pub header: LayoutHeader,
    pub entries: BTreeMap<u32, LayoutEntry>,
    pub objects: BTreeMap<u32, LayoutObjects>,
    pub tables: BTreeMap<u32, TableView>,
    pub triggers: crate::triggers::Triggers,
}

/// [`read_layout_header`], [`read_layouts`], [`read_objects`] of every
/// entry and [`crate::triggers::read_triggers`], reading the catalog once.
pub fn read_layout_catalog(file: &[u8]) -> Result<LayoutCatalog, ScriptError> {
    let m = crate::tables::items_under(file, &base())?;
    let entries = layouts_of(&m)?;
    let objects = entries
        .keys()
        .map(|&id| Ok((id, objects_of(&m, &entry_path(id)?)?)))
        .collect::<Result<_, ScriptError>>()?;
    // A damaged one does not stop the file.
    let table = |id: u32| {
        let at = join(&entry_path(id).ok()?, &[&[TABLE]]);
        let (parts, objects) = (parts_of(&m, &at).ok()??, objects_of(&m, &at).ok()?);
        Some((id, TableView { parts, objects }))
    };
    let tables = entries.keys().filter_map(|&id| table(id)).collect();
    Ok(LayoutCatalog {
        header: header_of(&m),
        entries,
        objects,
        tables,
        triggers: crate::triggers::triggers_in(&m),
    })
}

/// The display tree: `04/01/03` in position order, folders opened by
/// `F0` & 1 and closed by `F0` & 2.
pub fn read_layout_tree(file: &[u8]) -> Result<Vec<TreeNode>, ScriptError> {
    let m = crate::tables::items_under(file, &base())?;
    let all = layouts_of(&m)?;
    let mut stack: Vec<(u32, Vec<TreeNode>)> = vec![(0, vec![])];
    let close = |stack: &mut Vec<(u32, Vec<TreeNode>)>, end| {
        if stack.len() > 1
            && let Some((id, children)) = stack.pop()
            && let Some(top) = stack.last_mut()
        {
            top.1.push(TreeNode::Folder { id, end, children });
        }
    };
    for id in header_of(&m).order.into_values() {
        let Some(e) = all.get(&id) else { continue };
        let node = match e.kind() {
            Kind::Folder => {
                stack.push((id, vec![]));
                continue;
            }
            Kind::FolderEnd => {
                close(&mut stack, Some(id));
                continue;
            }
            Kind::Separator => TreeNode::Separator(id),
            Kind::Layout => TreeNode::Layout(id),
        };
        if let Some(top) = stack.last_mut() {
            top.1.push(node);
        }
    }
    while stack.len() > 1 {
        close(&mut stack, None);
    }
    Ok(stack.pop().map(|s| s.1).unwrap_or_default())
}

fn list_of(m: &Items) -> Result<Vec<(u32, String)>, ScriptError> {
    let all = layouts_of(m)?;
    Ok(header_of(m)
        .order
        .into_values()
        .filter_map(|id| all.get(&id))
        .filter(|e| matches!(e.kind(), Kind::Layout | Kind::Separator))
        .map(|e| (e.id, e.name.clone()))
        .collect())
}

/// §2.4: layouts and separators in display order, folders and their ends
/// left out. Position + 1 is `Get ( LayoutNumber )`; the length is
/// `Get ( LayoutCount )`; the names `LayoutNames` (`-` included), the ids
/// `LayoutIDs`.
pub fn read_layout_list(file: &[u8]) -> Result<Vec<(u32, String)>, ScriptError> {
    list_of(&crate::tables::items_under(file, &base())?)
}

/// `Get ( LayoutNumber )` of layout `id`.
pub fn layout_number(file: &[u8], id: u32) -> Result<Option<u32>, ScriptError> {
    Ok(read_layout_list(file)?
        .iter()
        .position(|l| l.0 == id)
        .and_then(|i| u32::try_from(i + 1).ok()))
}

/// The themes `06/05/<id>` by id: their internal names (v1.1 §5).
pub fn read_themes(file: &[u8]) -> Result<BTreeMap<u32, String>, ScriptError> {
    let at = [vec![THEMES]];
    let c = read_cat(&crate::tables::items_under(file, &at)?, &at);
    Ok(c.entries.into_iter().map(|(id, e)| (id, e.name)).collect())
}

// ---------------------------------------------------------------- writing

/// The kinds of *Nouveau modèle/rapport* (« Ordinateur »).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewKind {
    Form,
    List,
    Table,
}

/// The default parts of `kind` (§2.3; module notes for the heights).
pub fn default_parts(kind: NewKind) -> Vec<Part> {
    let spans: &[(u64, f64)] = match kind {
        NewKind::Form => &[(PART_TOP_NAVIGATION, 110.0), (PART_BODY, 658.0)],
        NewKind::List => &[
            (PART_TOP_NAVIGATION, 110.0),
            (PART_BODY, 48.0),
            (PART_FOOTER, 22.0),
        ],
        NewKind::Table => &[
            (PART_TOP_NAVIGATION, 110.0),
            (PART_HEADER, 110.0),
            (PART_BODY, 504.0),
            (PART_FOOTER, 22.0),
            (PART_BOTTOM_NAVIGATION, 22.0),
        ],
    };
    let mut top = 0.0;
    spans
        .iter()
        .map(|&(k, h)| {
            let p = Part::new(k, top, h);
            top += h;
            p
        })
        .collect()
}

fn write_parts(m: &mut Items, e: &[Key], parts: &[Part]) -> Result<(), ScriptError> {
    let p = join(e, &[&[PARTS]]);
    remove_under(m, &p);
    marker(m, &p);
    let n = u32::try_from(parts.len()).map_err(|_| malformed("parts"))?;
    m.insert(ItemKey::value(join(&p, &[&[0]])), idv(n)?);
    for (i, part) in (1u32..).zip(parts) {
        let at = join(&p, &[&knum(i)?]);
        marker(m, &at);
        m.insert(ItemKey::value(join(&at, &[&[PROPS]])), part.block.encode());
        write_object_bytes(m, &at, &encode_id_list(&part.objects)?)?;
    }
    Ok(())
}

fn put_props(m: &mut Items, e: &[Key], summary: &[Key], props: Vec<u8>) {
    m.insert(ItemKey::value(join(e, &[&[PROPS]])), props.clone());
    m.insert(ItemKey::value(join(summary, &[&[PROPS]])), props);
    m.insert(ItemKey::value(join(summary, &[&[0x30]])), vec![0; 4]);
}

fn props_for(occurrence: u32) -> Vec<u8> {
    let mut b = ints(&[(2, u64::from(occurrence)), (3, 0)]);
    b.0.push((8, Value::Float(DEFAULT_WIDTH)));
    b.encode()
}

/// The occurrence of the newest layout (a separator's or folder's `02`).
fn last_occurrence(m: &Items) -> Result<Option<u32>, ScriptError> {
    Ok(layouts_of(m)?
        .values()
        .rev()
        .filter(|l| l.kind() == Kind::Layout)
        .find_map(LayoutEntry::occurrence))
}

fn place(m: &mut Items, new: &[u32], parent: Option<u32>) -> Result<(), ScriptError> {
    let all = layouts_of(m)?;
    place_in(m, &base(), new, parent, |id| {
        all.get(&id).map(|l| l.kind().script_kind())
    })
}

/// Adds an entry with `F0` and (for a layout) its occurrence.
fn add(
    m: &mut Items,
    name: &str,
    f0: u64,
    occurrence: Option<u32>,
    who: Author<'_>,
) -> Result<(u32, FullKey), ScriptError> {
    let (id, e, summary) = add_to(m, &base(), name, f0, 0, who)?;
    if let Some(o) = occurrence {
        put_props(m, &e, &summary, props_for(o));
    }
    Ok((id, e))
}

/// Creates layout `name` on table occurrence `occurrence` with the default
/// parts of `kind`, at the end of folder `parent` or of the list.
#[allow(clippy::too_many_arguments)]
pub fn create_layout(
    file: &mut Vec<u8>,
    name: &str,
    occurrence: u32,
    kind: NewKind,
    in_menu: bool,
    parent: Option<u32>,
    who: Author<'_>,
    storage: Storage,
) -> Result<u32, ScriptError> {
    if name.is_empty() {
        return Err(TableError::Name(crate::tables::NameError::Empty).into());
    }
    let before = items(file)?;
    let mut m = before.clone();
    let f0 = if in_menu { 0 } else { F0_HIDDEN };
    let (id, e) = add(&mut m, name, f0, Some(occurrence), who)?;
    let theme = crate::themes::layout_theme_in(&mut m, who)?;
    m.insert(ItemKey::value(join(&e, &[&[THEME]])), idv(theme)?);
    write_parts(&mut m, &e, &default_parts(kind))?;
    place(&mut m, &[id], parent)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(id)
}

/// Creates a separator `-` at the end of folder `parent` or of the list.
pub fn create_layout_separator(
    file: &mut Vec<u8>,
    parent: Option<u32>,
    who: Author<'_>,
    storage: Storage,
) -> Result<u32, ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    let occ = last_occurrence(&m)?;
    let (id, _) = add(&mut m, "-", 0, occ, who)?;
    place(&mut m, &[id], parent)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(id)
}

/// Creates a folder and its end `--`; returns (folder id, end id).
pub fn create_layout_folder(
    file: &mut Vec<u8>,
    name: &str,
    parent: Option<u32>,
    who: Author<'_>,
    storage: Storage,
) -> Result<(u32, u32), ScriptError> {
    if name.is_empty() {
        return Err(TableError::Name(crate::tables::NameError::Empty).into());
    }
    let before = items(file)?;
    let mut m = before.clone();
    let occ = last_occurrence(&m)?;
    let (id, _) = add(&mut m, name, F0_FOLDER, occ, who)?;
    let (end, _) = add(&mut m, "--", F0_END, occ, who)?;
    place(&mut m, &[id, end], parent)?;
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok((id, end))
}

fn layout_items(file: &[u8], id: u32) -> Result<(Items, FullKey), ScriptError> {
    let m = items(file)?;
    layouts_of(&m)?
        .get(&id)
        .filter(|l| l.kind() == Kind::Layout)
        .ok_or(TableError::NotFound(id))?;
    Ok((m, entry_path(id)?))
}

/// Replaces the parts of layout `id` (blocks and object lists as given).
pub fn set_parts(
    file: &mut Vec<u8>,
    id: u32,
    parts: &[Part],
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, id, who, storage, |m, e| write_parts(m, e, parts))
}

/// Applies `f` to layout `id`'s entry, touching it when something changed.
pub(crate) fn edit_layout(
    file: &mut Vec<u8>,
    id: u32,
    who: Author<'_>,
    storage: Storage,
    f: impl FnOnce(&mut Items, &[Key]) -> Result<(), ScriptError>,
) -> Result<(), ScriptError> {
    let (before, e) = layout_items(file, id)?;
    let mut m = before.clone();
    f(&mut m, &e)?;
    if m != before {
        touch(&mut m, &e, who)?;
    }
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

/// Sets the width (property field 8, v1.2) of layout `id`; the other
/// property fields are kept.
pub fn set_layout_width(
    file: &mut Vec<u8>,
    id: u32,
    width: f64,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, id, who, storage, |m, e| {
        let at = ItemKey::value(join(e, &[&[PROPS]]));
        let mut b = match m.get(&at) {
            Some(v) => Block::decode(v).ok_or(malformed("property block"))?,
            None => Block::default(),
        };
        b.set(8, Value::Float(width));
        m.insert(at, b.encode());
        Ok(())
    })
}

/// A column of a [`TableView`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TableColumn {
    /// Its field; the occurrence's last 12 bits count.
    pub field: FieldRef,
    /// Within [`COLUMN_WIDTHS`].
    pub width: f64,
    pub hidden: bool,
}

/// The widths a column can have.
pub const COLUMN_WIDTHS: std::ops::RangeInclusive<f64> = 1.0..=10_000.0;

/// What tells a column's field from the others'.
fn short(f: FieldRef) -> (u32, u32) {
    (f.occurrence & 0xFFF, f.field)
}

/// The columns of layout `id`'s [`TableView`], left to right, the hidden
/// ones too: none without a table. `None`: it is not in the form
/// [`set_table_columns`] writes.
pub fn table_columns(file: &[u8], id: u32) -> Result<Option<Vec<TableColumn>>, ScriptError> {
    let at = join(&entry_path(id)?, &[&[TABLE]]);
    let m = crate::tables::items_under(file, &at)?;
    Ok(known_columns(&m, &at))
}

/// Gives layout `id`'s [`TableView`] the `columns`, left to right, and
/// leaves the rest of it as it is; all of it when it is not in the form
/// [`table_columns`] knows. A column it lacks is made as FileMaker Pro 26.0.1
/// makes one, like its field on the form, and one that `columns` lacks goes.
/// A layout without a table gets one, its headings and rows `heights` high.
pub fn set_table_columns(
    file: &mut Vec<u8>,
    id: u32,
    columns: &[TableColumn],
    heights: (f64, f64),
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    // (Not `edit_layout`, which reads all the records too.)
    let before = crate::tables::items_under(file, &base())?;
    let e = entry_path(id)?;
    let at = join(&e, &[&[TABLE]]);
    if known_columns(&before, &at).is_none() {
        return Ok(());
    }
    let mut m = before.clone();
    fit_columns(&mut m, &e, columns, heights)?;
    lay_columns(&mut m, &at, columns)?;
    if m != before {
        touch(&mut m, &e, who)?;
    }
    commit(file, &before, &m, storage).map_err(TableError::from)?;
    Ok(())
}

/// The columns of the table at `at` when [`lay_columns`] writes them as
/// they are there: not when it has lines, as with a summary's part, nor
/// without its « + », nor with lists of another kind.
fn known_columns(m: &Items, at: &[Key]) -> Option<Vec<TableColumn>> {
    if crate::tables::under(m, at).next().is_none() {
        return Some(vec![]);
    }
    let lists = [FIELD_INDEX, PARTS, PER_OBJECT, OBJECTS, SPATIAL, TAB_ORDER];
    // (FileMaker's tables have an empty `08`, the names, too.)
    let known = |k: &ItemKey| {
        let list = k.full.get(at.len()).filter(|_| k.kind == ItemKind::Value);
        list.is_none_or(|k| lists.iter().any(|x| k[..] == [*x]))
    };
    if !crate::tables::under(m, at).all(|(k, _)| known(k)) {
        return None;
    }
    let objs = objects_of(m, at).ok()?;
    let columns = objs.stacking.iter().map(|&id| {
        let o = objs.get(id)?;
        let b = o.bounds?;
        let column = TableColumn {
            field: o.field?.field,
            width: b.right - b.left,
            hidden: o.flags & HIDDEN_COLUMN != 0,
        };
        COLUMN_WIDTHS.contains(&column.width).then_some(column)
    });
    let mut columns: Vec<_> = columns.collect::<Option<_>>()?;
    columns.pop().filter(|plus| plus.field.field == 0)?;
    let node = |m: &Items| -> Items {
        let all = crate::tables::under(m, at);
        all.map(|(k, v)| (k.clone(), v.clone())).collect()
    };
    let before = node(m);
    let mut again = before.clone();
    lay_columns(&mut again, at, &columns).ok()?;
    (node(&again) == before).then_some(columns)
}

/// Lays `columns` out from left to right in the table at `at`, with its
/// « + » after them. A hidden one keeps its width, the next one starts where
/// it does, and it is in the stacking order only.
fn lay_columns(m: &mut Items, at: &[Key], columns: &[TableColumn]) -> Result<(), ScriptError> {
    let none = || malformed("table columns");
    let LayoutObjects {
        mut block, objects, ..
    } = objects_of(m, at)?;
    let records = block.0.iter().enumerate().filter(|f| f.1.0 == 2);
    let places: BTreeMap<(u32, u32), (usize, &Object)> = (records.map(|f| f.0).zip(&objects))
        .filter_map(|(i, o)| Some((short(o.field?.field), (i, o))))
        .collect();
    // The « + » has no field: 0.
    let b = places.get(&(0, 0)).and_then(|p| p.1.bounds);
    let b = b.ok_or_else(none)?;
    let plus = TableColumn {
        field: FieldRef {
            occurrence: 0,
            field: 0,
        },
        width: b.right - b.left,
        hidden: false,
    };
    remove_under(m, &join(at, &[&[SPATIAL]]));
    // (An occurrence's marker stays when its last column goes, as FileMaker
    // leaves it.)
    let index = join(at, &[&[FIELD_INDEX]]);
    m.retain(|k, _| !k.full.starts_with(&index) || k.full.len() < index.len() + 2);
    let (mut left, mut order, mut shown) = (0.0, vec![], vec![]);
    for (i, c) in (1..).zip(columns.iter().chain([&plus])) {
        let (slot, o) = places.get(&short(c.field)).ok_or_else(none)?;
        let field = o.field.ok_or_else(none)?.field;
        let (_, Value::Bytes(record)) = &mut block.0[*slot] else {
            return Err(none());
        };
        let mut r = Block::decode(record).ok_or_else(none)?;
        let mut b = r.block(4).ok_or_else(none)?;
        b.set(2, Value::Float(left));
        b.set(4, Value::Float(left + c.width));
        r.set(4, nested(&b));
        let hidden = if c.hidden { HIDDEN_COLUMN } else { 0 };
        r.set(3, Value::Int(o.flags & !HIDDEN_COLUMN | hidden));
        *record = r.encode();
        order.push(Value::Int(o.id.into()));
        if c.hidden {
            continue;
        }
        let (to, f) = (knum(field.occurrence)?, knum(field.field)?);
        let index = join(at, &[&[FIELD_INDEX], &to, &f, &knum(o.id)?]);
        insert_empty(m, index, vec![]);
        // Here by its place in the stacking order, not by its id.
        let key = spatial_key(bounds_of(&b).ok_or_else(none)?, i);
        insert_empty(m, join(at, &[&[SPATIAL], &key]), index_ref(o.id)?);
        shown.push(o.id);
        left += c.width;
    }
    let stacking = block.0.iter_mut().filter(|f| f.0 == 1);
    stacking.zip(order).for_each(|(f, id)| f.1 = id);
    write_object_bytes(m, at, &block.encode())?;
    let parts = parts_of(m, at)?.unwrap_or_default();
    let body = parts.iter().position(|p| p.kind() == Some(PART_BODY));
    write_part_list(m, at, body.ok_or_else(none)?, &shown)?;
    remove_under(m, &join(at, &[&[TAB_ORDER]]));
    for (pos, id) in (1..).zip(shown) {
        put_tab_entry(m, at, pos, id, false)?;
    }
    Ok(())
}

/// Makes the objects the table of the layout at `e` lacks for `columns`,
/// the table itself too, its headings and rows `heights` high, and drops
/// the others; [`lay_columns`] then lays them out.
fn fit_columns(
    m: &mut Items,
    e: &[Key],
    columns: &[TableColumn],
    (head, row): (f64, f64),
) -> Result<(), ScriptError> {
    let at = &join(e, &[&[TABLE]]);
    let form = objects_of(m, e)?;
    let own = get(m, join(e, &[&[PROPS]])).and_then(|v| occurrence_of(v));
    let LayoutObjects {
        mut block,
        objects,
        last_id,
        ..
    } = objects_of(m, at)?;
    let is = |o: &Object, f| o.field.is_some_and(|x| short(x.field) == f);
    // Those with another field, or no field but the « + »'s, go.
    let kept = |o: &&Object| is(o, (0, 0)) || columns.iter().any(|c| is(o, short(c.field)));
    let gone: BTreeSet<_> = objects.iter().filter(|o| !kept(o)).map(|o| o.id).collect();
    let is_gone = |id| u32::try_from(id).is_ok_and(|id| gone.contains(&id));
    block.0.retain(|f| match f {
        (1, Value::Int(id)) => !is_gone(*id),
        (2, Value::Bytes(r)) => !Block::decode(r).and_then(|r| r.int(2)).is_some_and(is_gone),
        _ => true,
    });
    for id in &gone {
        remove_under(m, &join(at, &[&[PER_OBJECT], &knum(*id)?]));
    }

    let mut new: Vec<(Block, Option<Vec<u8>>)> = vec![];
    let plus = objects.iter().find(|o| is(o, (0, 0)));
    let bounds = plus.and_then(|o| o.bounds).unwrap_or(Bounds {
        top: head,
        left: 0.0,
        bottom: head + row,
        right: 16.0,
    });
    // Nothing is entered in the « + » (`entry` 0).
    let record = |field, entry| {
        let mut r = field_record(bounds, field, DISPLAY_EDIT, None);
        if let Some(mut f) = r.block(8) {
            f.set(1, Value::Int(entry));
            f.set(4, Value::Int(0));
            r.set(8, nested(&f));
        }
        r
    };
    let lacks = |c: &(usize, &TableColumn)| !objects.iter().any(|o| is(o, short(c.1.field)));
    for (i, c) in columns.iter().enumerate().filter(lacks) {
        let (to, field) = short(c.field);
        // Of a field on the form twice, the one in front.
        let on_form = form.objects.iter();
        let on_form = on_form.filter(|o| o.kind == OBJ_FIELD && is(o, (to, field)));
        let like = on_form.max_by_key(|o| form.stacking.iter().position(|id| *id == o.id));
        let field = FieldRef {
            occurrence: own.unwrap_or(0) & !0xFFF | to,
            field,
        };
        let mut r = record(field, 32);
        let added = if like.is_none() { ADDED_COLUMN } else { 0 };
        r.set(3, Value::Int(COLUMN_FLAGS | added));
        if let Some(mut f) = like.and_then(|o| o.record.block(8)) {
            // All its repetitions.
            f.set(3, Value::Int(u64::MAX));
            r.set(8, nested(&f));
        }
        let style = like.and_then(|o| ObjectStyle::of(&o.record));
        r.set(5, nested(&column_style(style, i == 0).encode()));
        new.push((r, like.and_then(|o| o.format.clone())));
    }
    if plus.is_none() {
        empty_table(m, at, (head, row))?;
        // The layout has both heights too. Without them FileMaker Pro 26.0.1
        // draws rows as high as the headings and a row together.
        let props = ItemKey::value(join(e, &[&[PROPS]]));
        if let Some(mut b) = m.get(&props).and_then(|v| Block::decode(v)) {
            b.set(13, Value::Float(row));
            b.set(14, Value::Float(head));
            m.insert(props, b.encode());
        }
        let none = FieldRef {
            occurrence: 0,
            field: 0,
        };
        let mut r = record(none, 0);
        r.set(3, Value::Int(COLUMN_FLAGS | PLUS_COLUMN));
        let mut style = column_style(None, false);
        style.local.extend(plain_fill(0.671));
        r.set(5, nested(&style.encode()));
        new.push((r, None));
    }

    let ids = objects.iter().map(|o| o.id).chain(last_id);
    let mut last = ids.max().unwrap_or(0);
    for (mut r, format) in new {
        last += 1;
        r.set(2, Value::Int(last.into()));
        let order = block.0.iter().position(|f| f.0 != 1);
        let order = order.unwrap_or(block.0.len());
        block.0.insert(order, (1, Value::Int(last.into())));
        block.0.push((2, nested(&r)));
        let format = format.or_else(|| new_format(OBJ_FIELD)).unwrap_or_default();
        insert_empty(
            m,
            join(at, &[&[PER_OBJECT], &knum(last)?, &[FORMAT]]),
            format,
        );
    }
    insert_empty(m, join(at, &[&[PER_OBJECT], &[0]]), idv(last)?);
    write_object_bytes(m, at, &block.encode())
}

/// A table without columns nor « + » at `at`.
fn empty_table(m: &mut Items, at: &[Key], (head, row): (f64, f64)) -> Result<(), ScriptError> {
    let class = |n| nested(&ints(&[(3, n)]));
    let white = ObjectStyle {
        class: Some(32),
        local: plain_fill(1.0).into(),
        states: BTreeMap::new(),
        custom: None,
        name: None,
    };
    let mut parts = [
        Part::new(PART_HEADER, 0.0, head),
        Part::new(PART_BODY, head, row).with_options(512),
    ];
    parts[0]
        .block
        .0
        .extend([(10, nested(&white.encode())), (11, class(32))]);
    parts[1].block.0.extend([(10, class(34)), (11, class(35))]);
    marker(m, at);
    write_parts(m, at, &parts)?;
    marker(m, &join(at, &[&[NAME_INDEX]]));
    Ok(())
}

/// A plain grey fill, 0 black to 1 white, without a picture or a shadow.
fn plain_fill(grey: f64) -> [(u64, Prop); 3] {
    let none = |n: u64, field: u8| {
        let block = Block(vec![(1, Value::Int(n)), (field, nested(&ints(&[(1, 0)])))]);
        (n, Prop::Other(block.encode()))
    };
    let fill = Prop::Color([grey, grey, grey, 1.0]);
    [none(1, 18), (PROP_FILL, fill), none(36, 12)]
}

/// A column's style: its field's `own` on the form, with the table's square
/// corners and its grey lines, at the right of a cell and below it, and
/// also at the left of the `first` column's.
fn column_style(own: Option<ObjectStyle>, first: bool) -> ObjectStyle {
    use crate::themes::{self as th, PART_REPEAT_BORDER, PART_SELF, PROP_BORDER_COLOR as COLOR};
    let mut s = own.unwrap_or_else(|| ObjectStyle::default_for(STYLE_FIELD));
    let grey = |v: f64| Prop::Color([v, v, v, 1.0]);
    let line = |side: u64, v: f64| {
        let width = th::PROP_BORDER_WIDTH + side;
        let point = crate::xmlcopy::css_length(width, "1pt").map(|w| (width, w));
        let line = [
            (COLOR + side, grey(v)),
            (th::PROP_BORDER_LINE + side, Prop::Int(5)),
        ];
        line.into_iter().chain(point)
    };
    let zero = Block(vec![
        (1, Value::Float(0.0)),
        (2, Value::Int(6)),
        (3, Value::Int(0)),
    ]);
    let zero = nested(&Block(vec![(1, nested(&zero)), (2, nested(&zero))]));
    for side in 0..4 {
        let corner = th::PROP_RADIUS + side;
        let square = Block(vec![(1, Value::Int(corner)), (13, zero.clone())]);
        s.local.insert(corner, Prop::Other(square.encode()));
        if side == 0 || side == 3 && !first {
            s.local.insert(th::PROP_BORDER_LINE + side, Prop::Int(1));
        } else {
            s.local.extend(line(side, 0.5));
        }
    }
    let focus = [(COLOR + 1, grey(0.5)), (COLOR + 2, grey(0.5))];
    let below = line(2, 0.75).collect::<Vec<_>>();
    for (at, props) in [
        ((PART_SELF, th::STATE_FOCUS), focus.into()),
        ((PART_REPEAT_BORDER, th::STATE_NORMAL), below),
    ] {
        s.states.entry(at).or_default().extend(props);
    }
    s
}

/// Sets `fields` of layout `id`'s property block (`02`) in the entry,
/// keeping the others (LAY-11 v1.1 §2.4: 8, 10, 11, 12).
pub fn set_layout_props(
    file: &mut Vec<u8>,
    id: u32,
    fields: Vec<(u8, Value)>,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, id, who, storage, |m, e| {
        let at = ItemKey::value(join(e, &[&[PROPS]]));
        let mut b = match m.get(&at) {
            Some(v) => Block::decode(v).ok_or(malformed("property block"))?,
            None => Block::default(),
        };
        for (n, v) in fields {
            b.set(n, v);
        }
        m.insert(at, b.encode());
        Ok(())
    })
}

/// SCH-08 §2.3: sets field 3 of layout `id`'s property block, the menu
/// set id (0 = the file default), in the entry and in its catalogue
/// summary `04/01/07/<id>`; the other fields are kept.
pub fn set_layout_menu_set(
    file: &mut Vec<u8>,
    id: u32,
    set: u32,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    let summary = join(&base(), &[&[HEADER], &[NAMES], &knum(id)?]);
    edit_layout(file, id, who, storage, |m, e| {
        for at in [e.to_vec(), summary] {
            let k = ItemKey::value(join(&at, &[&[PROPS]]));
            let mut b = match m.get(&k) {
                Some(v) => Block::decode(v).ok_or(malformed("property block"))?,
                None => Block::default(),
            };
            b.set(3, Value::Int(u64::from(set)));
            m.insert(k, b.encode());
        }
        Ok(())
    })
}

/// Sets the theme (`0B`, v1.2) of layout `id` to theme `theme` of `06`.
pub fn set_layout_theme(
    file: &mut Vec<u8>,
    id: u32,
    theme: u32,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, id, who, storage, |m, e| {
        m.insert(ItemKey::value(join(e, &[&[THEME]])), idv(theme)?);
        Ok(())
    })
}

/// LAY-07 §2.5: a layout's views (key `F1`). Views are 0 Form, 1 List,
/// 2 Table, as `Get ( LayoutViewState )`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Views {
    pub default: u8,
    /// Form, List, Table.
    pub allowed: [bool; 3],
}

/// `F1` byte 7 by view.
const VIEW_BYTES: [u8; 3] = [0x08, 0x0A, 0x4A];
/// `F1` byte 8: Form, List, Table not allowed.
const VIEW_FORBIDDEN: [u8; 3] = [0x02, 0x04, 0x08];
/// The `F1` FileMaker Pro 26.0.1 goes by when the file stores none, as in
/// a layout made by BaseCraft: the fields delineated on the current row
/// only, and Table view with its headings. It writes them with its own
/// first change; when only another one is stored, it takes these as off.
pub const F1_USUAL: u64 = 0x0000_000F_00F3_0801;

impl Views {
    /// Decodes `F1` (0 when absent: Form, all allowed).
    pub fn decode(f1: u64) -> Self {
        let [.., d, b] = f1.to_be_bytes();
        let default = if d & 0x40 != 0 {
            2
        } else if d & 0x02 != 0 {
            1
        } else {
            0
        };
        Self {
            default,
            allowed: VIEW_FORBIDDEN.map(|bit| b & bit == 0),
        }
    }

    /// `base` with bytes 7–8 set for these views; bytes 1–6 and byte 8's
    /// other bits are kept.
    pub fn encode(self, base: u64) -> u64 {
        let mut b = base.to_be_bytes();
        // Only the view bits (`4A`) change: FND-07's Quick Find off (`80`)
        // and LAY-11's columns (`04`) and direction (`01`) are kept.
        b[6] = VIEW_BYTES[usize::from(self.default.min(2))] | (b[6] & !0x4A);
        b[7] &= !0x0E;
        for (bit, ok) in VIEW_FORBIDDEN.iter().zip(self.allowed) {
            if !ok {
                b[7] |= bit;
            }
        }
        u64::from_be_bytes(b)
    }

    /// Whether `view` (0–2) is allowed.
    pub fn allows(self, view: u8) -> bool {
        self.allowed
            .get(usize::from(view))
            .copied()
            .unwrap_or(false)
    }
}

impl LayoutEntry {
    /// LAY-07: the views of key `F1`.
    pub fn views(&self) -> Views {
        Views::decode(self.f1)
    }
}

/// Sets the views of layout `id` (LAY-07 §2.5): `F1` of the entry and of
/// its catalogue summary `04/01/07/<id>`, kept equal.
pub fn set_layout_views(
    file: &mut Vec<u8>,
    id: u32,
    views: Views,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_f1(file, id, who, storage, |old| views.encode(old))
}

/// Rewrites layout `id`'s `F1` as `f(old)`, in the entry and in its
/// catalogue summary `04/01/07/<id>` together. `old` is the entry's copy,
/// else the summary's, else (absent or 0) [`F1_USUAL`]. Shared by LAY-07's views,
/// FND-07's Quick Find bit and LAY-11's print bits, which are independent.
pub(crate) fn edit_f1(
    file: &mut Vec<u8>,
    id: u32,
    who: Author<'_>,
    storage: Storage,
    f: impl FnOnce(u64) -> u64,
) -> Result<(), ScriptError> {
    let summary = join(&base(), &[&[HEADER], &[NAMES], &knum(id)?]);
    edit_layout(file, id, who, storage, |m, e| {
        let stored = |at: &[Key]| {
            get(m, join(at, &[&[0xF1]]))
                .filter(|v| v.len() == 8)
                .cloned()
        };
        let old = stored(e)
            .or_else(|| stored(&summary))
            .and_then(|v| Some(u64::from_be_bytes(v.try_into().ok()?)))
            .filter(|v| *v != 0)
            .unwrap_or(F1_USUAL);
        let v = f(old).to_be_bytes().to_vec();
        m.insert(ItemKey::value(join(e, &[&[0xF1]])), v.clone());
        m.insert(ItemKey::value(join(&summary, &[&[0xF1]])), v);
        Ok(())
    })
}

// ---------------------------------------------------------------- objects

/// Bounds in points from the layout's top-left corner (field 4).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub top: f64,
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
}

/// LAY-06 v1.7 §2.5: *Organiser › Rotation* adds 270° (a quarter turn
/// clockwise; angles are counter-clockwise, in tenths of a degree).
pub const ROTATE_STEP: u64 = 2700;

impl Bounds {
    /// The same centre, width and height swapped.
    fn swapped(self) -> Bounds {
        let (cy, cx) = (
            (self.top + self.bottom) / 2.0,
            (self.left + self.right) / 2.0,
        );
        let (hw, hh) = (
            (self.bottom - self.top) / 2.0,
            (self.right - self.left) / 2.0,
        );
        Bounds {
            top: cy - hh,
            left: cx - hw,
            bottom: cy + hh,
            right: cx + hw,
        }
    }

    /// LAY-06 v1.8 §2.5 (V20, V26, V28): the bounds after a quarter turn
    /// about their centre: `top = t + (H − W) / 2`, `left = l + (W − H) / 2`,
    /// a half point rounded up (604.5 → 605, −20.5 → −20), width and
    /// height swapped; a rectangle starting above or left of the layout is
    /// moved to 0 on that side, size kept (🔸 right and bottom edges not
    /// measured). With `W − H` odd the centre drifts by +½ point a turn.
    pub fn quarter_turn(self) -> Bounds {
        let (w, h) = (self.right - self.left, self.bottom - self.top);
        let up = |x: f64| (x + 0.5).floor().max(0.0);
        let (top, left) = (up(self.top + (h - w) / 2.0), up(self.left + (w - h) / 2.0));
        Bounds {
            top,
            left,
            bottom: top + w,
            right: left + h,
        }
    }

    /// LAY-06 v1.7 §2.5: the rectangle an object rotated by `tenths` is
    /// drawn in before it is turned about the centre: the stored (rotated)
    /// bounds with width and height swapped for 90° and 270°.
    pub fn unrotated(self, tenths: u64) -> Bounds {
        match clockwise_quarters(tenths) {
            Some(1 | 3) => self.swapped(),
            _ => self,
        }
    }
}

/// LAY-06 v1.7 §2.5: the clockwise quarter turns (0–3) that draw a
/// counter-clockwise rotation of `tenths` (2700 → 1, 900 → 3); `None`
/// when it is not a multiple of 90°.
pub fn clockwise_quarters(tenths: u64) -> Option<u8> {
    let t = tenths % 3600;
    t.is_multiple_of(900).then(|| ((3600 - t) / 900 % 4) as u8)
}

/// The repetitions a field object shows, as field 8.3 says (LAY-D10 R15,
/// signed): how many, and whether they are side by side. The number as
/// written stays in the object, to be saved.
pub fn shown_repetitions(raw: u64) -> (u16, bool) {
    // A negative number of 32 bits, or of 64.
    let n = raw as u32 as i32;
    let count = u16::try_from(n.unsigned_abs().max(1)).unwrap_or(u16::MAX);
    (count, n < 0)
}

/// A field object's field 8 (§2.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldObject {
    /// 8.1.
    pub flags: Option<u64>,
    /// 8.2.1, 8.2.2.
    pub field: FieldRef,
    /// 8.2.3: the first repetition shown.
    pub repetition: u64,
    /// 8.3: repetitions shown.
    pub repetitions: Option<u64>,
    /// 8.5: [`DISPLAY_EDIT`], [`DISPLAY_POPUP`], …
    pub display: Option<u64>,
    /// 8.6: the value list's id in `21`, whatever the control style.
    pub value_list: Option<u32>,
    /// v1.13 §2.11 8.4: the input method ([`INPUT_METHODS`]).
    pub input_method: Option<u64>,
    /// v1.13 §2.11 8.7: the touch keyboard ([`KEYBOARDS`]).
    pub keyboard: Option<u64>,
}

/// A portal's field 15 and field 6 (§2.6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Portal {
    /// 15.2.
    pub occurrence: u32,
    /// 15.3: [`PORTAL_FILTER_ON`]; `0x18` with a sort (🔸).
    pub flags: u64,
    /// 15.5.
    pub first_row: Option<u64>,
    /// 15.6.
    pub rows: Option<f64>,
    /// Field 6: the first object inside.
    pub first_object: Option<u32>,
}

/// One object: the typed view of its record, which is kept whole.
#[derive(Debug, Clone, PartialEq)]
pub struct Object {
    /// Field 1: [`OBJ_FIELD`], [`OBJ_TEXT`], …
    pub kind: u64,
    /// Field 2.
    pub id: u32,
    /// Field 3.
    pub flags: u64,
    pub bounds: Option<Bounds>,
    /// 5.3.
    pub style: Option<u64>,
    /// `05/<id>/01`.
    pub text: Option<String>,
    pub field: Option<FieldObject>,
    pub portal: Option<Portal>,
    /// A button's step (16.3).
    pub step: Option<Step>,
    /// `05/<id>/11/<part>`: the button step's calculation (a script
    /// parameter in part 0, Go to Layout's name or number in part 5).
    pub step_calc: Option<Calc>,
    /// `05/<id>/0A`: a portal's sort.
    pub sort: Option<Vec<SortEntry>>,
    /// `05/<id>/25`: a portal's filter, kept when the filter is off.
    pub filter: Option<Calc>,
    /// 9.1 of a rectangle (5) or line (4).
    pub shape: Option<u64>,
    /// `05/<id>/0D`: the data format as stored (LAY-03 §2.7, 179 bytes),
    /// read through [`decode_format`].
    pub format: Option<Vec<u8>>,
    /// LAY-05 `05/<id>/8D`: « Masquer objet quand ».
    pub hide: Option<Calc>,
    /// APP-13 v1.3.1 §2.6.1 `05/<id>/04`, `/05`: the accessibility title
    /// and help.
    pub acc_title: Option<Calc>,
    pub acc_help: Option<Calc>,
    /// v1.13 §2.11 `05/<id>/06` of a field: its placeholder text.
    pub placeholder: Option<Calc>,
    /// v1.19 §2.11 `05/<id>/92` of a field: its *Défini par calcul*
    /// entry calculation.
    pub entry_calc: Option<Calc>,
    /// LAY-09 v1.11 §2.1.4 `05/<id>/90/<i>/05` of a text object: its
    /// layout calculations, one per `<<ƒ:…>>` in its text, in order.
    pub text_calcs: Vec<Calc>,
    /// LAY-05 `05/<id>/8A`: conditional formatting, in list order.
    pub conditions: Vec<Condition>,
    /// LAY-06 `05/<id>/07`: the tab-order position, from 1.
    pub tab_rank: Option<u16>,
    /// §2.8 field 6 of a tab control, slide control or button bar (not a
    /// portal, see [`Portal::first_object`]): its panels or segments, whose
    /// bounds are relative to it.
    pub children: Vec<u32>,
    /// §2.8 14.2, 14.3 of a tab panel: the tab's x offset and width.
    pub tab: Option<(u64, u64)>,
    /// §2.8 11.3 of a web viewer (11.1 = [`WEBV`]): the options word.
    pub web_options: Option<u64>,
    /// §2.8 `05/<id>/02`: a tab panel's label, a popover's title.
    pub label: Option<Calc>,
    /// §2.8 `05/<id>/0000/05`: a web viewer's address.
    pub address: Option<Calc>,
    /// v1.4 §2.9 `05/<id>/10`: the object's name; a tab or slide control
    /// has none.
    pub name: Option<String>,
    /// v1.9 §2.4: `05/<id>/01` when it is a styled node ([`Object::text`]
    /// is its text).
    pub styled: Option<StyledText>,
    /// The record as stored.
    pub record: Block,
}

impl Portal {
    pub fn filter_on(&self) -> bool {
        self.flags & PORTAL_FILTER_ON != 0
    }
}

impl Object {
    /// An object of `kind` at `bounds` with nothing else set and no
    /// flags: a drawing input for [`crate::render::render_layout`].
    pub fn new(kind: u64, id: u32, bounds: Bounds) -> Self {
        Self {
            kind,
            id,
            flags: 0,
            bounds: Some(bounds),
            style: None,
            text: None,
            field: None,
            portal: None,
            step: None,
            step_calc: None,
            sort: None,
            filter: None,
            shape: None,
            format: None,
            hide: None,
            acc_title: None,
            acc_help: None,
            placeholder: None,
            entry_calc: None,
            text_calcs: vec![],
            conditions: vec![],
            tab_rank: None,
            children: vec![],
            tab: None,
            web_options: None,
            label: None,
            address: None,
            name: None,
            styled: None,
            record: Block::default(),
        }
    }

    pub fn in_portal(&self) -> bool {
        self.flags & IN_PORTAL != 0
    }

    /// « Masquer à l'impression » (PRN-01 v1.2 §2.5).
    pub fn hidden_when_printing(&self) -> bool {
        self.flags & OBJ_HIDE_WHEN_PRINTING != 0
    }

    /// « Glisser vers la gauche » (PRN-01 v1.2 §2.5).
    pub fn slides_left(&self) -> bool {
        self.flags & OBJ_SLIDE_LEFT != 0
    }

    /// LAY-06 v1.6 §2.5 (V21): field 51, the id of the object's
    /// label text object (clipboard `LabelKey`); `None` without a label.
    pub fn label_key(&self) -> Option<u32> {
        self.record
            .int(OBJ_LABEL_KEY)
            .and_then(|k| u32::try_from(k).ok())
    }

    /// LAY-06 v1.6 §2.5 (V22): the rotation in tenths of a degree, state
    /// entry 613 of the style field (clipboard `rotation`); 0 without it.
    /// The bounds stored are already the rotated rectangle.
    pub fn rotation(&self) -> u64 {
        crate::themes::ObjectStyle::of(&self.record).map_or(0, |s| s.rotation())
    }

    /// LAY-06 §2.1, v1.1 §2.4: the bounds in a display area of `area`
    /// (width, height) for a layout of `layout` (width, height). A right or
    /// bottom anchor moves its edge by the area's growth over the layout,
    /// never negative: an area smaller than the layout leaves every object
    /// at its layout position. With the opposite anchor the object
    /// stretches, else it moves. Without left nor right the object moves by
    /// half the growth (centred, v1.1); likewise without top nor bottom
    /// (v1.2 §2.5).
    pub fn bounds_in(&self, layout: (f64, f64), area: (f64, f64)) -> Option<Bounds> {
        let mut b = self.bounds?;
        let (dx, dy) = ((area.0 - layout.0).max(0.0), (area.1 - layout.1).max(0.0));
        let f = self.flags;
        if f & ANCHOR_RIGHT != 0 {
            b.right += dx;
            if f & ANCHOR_LEFT == 0 {
                b.left += dx;
            }
        } else if f & ANCHOR_LEFT == 0 {
            b.left += dx / 2.0;
            b.right += dx / 2.0;
        }
        if f & ANCHOR_BOTTOM != 0 {
            b.bottom += dy;
            if f & ANCHOR_TOP == 0 {
                b.top += dy;
            }
        } else if f & ANCHOR_TOP == 0 {
            b.top += dy / 2.0;
            b.bottom += dy / 2.0;
        }
        Some(b)
    }
}

/// LAY-06 (module constants, 🔸): the display area of a window of
/// `window` (width, height) showing a layout of `layout` (width, height).
pub fn display_area(window: (f64, f64), layout: (f64, f64)) -> (f64, f64) {
    let h = window.1 - FRAME_HEIGHT;
    let bar = if layout.1 > h { SCROLL_BAR } else { 0.0 };
    (window.0 - FRAME_WIDTH - bar, h)
}

/// A field index entry `01/<occurrence>/<field>/<object>` (§2.1); a
/// portal is field 0, value `09`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexEntry {
    pub occurrence: u32,
    pub field: u32,
    pub object: u32,
    pub value: Vec<u8>,
}

/// What LAY-02 reads of one layout.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutObjects {
    /// `07`, reassembled from its pieces.
    pub block: Block,
    /// Field 1: ids back to front.
    pub stacking: Vec<u32>,
    /// Field 2, in stored order.
    pub objects: Vec<Object>,
    /// `05/00`.
    pub last_id: Option<u32>,
    pub field_index: Vec<IndexEntry>,
    /// `15`, in position order.
    pub tab_order: Vec<u32>,
}

impl LayoutObjects {
    pub fn get(&self, id: u32) -> Option<&Object> {
        self.objects.iter().find(|o| o.id == id)
    }

    /// §2.8: the container listing `id` in its field 6 (a tab or slide
    /// control, a button bar, or a panel holding objects).
    pub fn parent(&self, id: u32) -> Option<u32> {
        self.objects
            .iter()
            .find(|o| o.children.contains(&id))
            .map(|o| o.id)
    }

    /// §2.8: `id`'s bounds from the layout's corner, its own (relative)
    /// bounds offset by each container's top-left.
    pub fn absolute_bounds(&self, id: u32) -> Option<Bounds> {
        let mut b = self.get(id)?.bounds?;
        let mut at = id;
        // At most one step per object: a cyclic field 6 gives `None`.
        for _ in 0..self.objects.len() {
            let Some(p) = self.parent(at) else {
                return Some(b);
            };
            let pb = self.get(p)?.bounds?;
            b.top += pb.top;
            b.bottom += pb.top;
            b.left += pb.left;
            b.right += pb.left;
            at = p;
        }
        None
    }

    /// v1.4 §2.9: the popover of popover button `button`, 17.3.
    pub fn popover_of(&self, button: u32) -> Option<u32> {
        let b = self.get(button).filter(|b| b.kind == OBJ_POPOVER_BUTTON)?;
        let p = u32::try_from(b.record.block(17)?.int(3)?).ok()?;
        self.get(p).filter(|p| p.kind == OBJ_POPOVER).map(|p| p.id)
    }

    /// v1.4 §2.9: the popover button whose 17.3 is `popover`.
    pub fn button_of(&self, popover: u32) -> Option<u32> {
        self.objects
            .iter()
            .find(|b| self.popover_of(b.id) == Some(popover))
            .map(|b| b.id)
    }

    /// v1.4 §2.9: the front panel of a tab control (13.5 when it is one of
    /// its panels, else the first 🔸) or of a slide control (the first).
    pub fn front_panel(&self, control: u32) -> Option<u32> {
        let c = self.get(control)?;
        let first = c.children.first().copied();
        match c.kind {
            OBJ_TAB_CONTROL => c
                .record
                .block(13)
                .and_then(|t| u32::try_from(t.int(5)?).ok())
                .filter(|d| c.children.contains(d))
                .or(first),
            OBJ_SLIDE_CONTROL => first,
            _ => None,
        }
    }

    /// v1.4 §2.9 `isFrontTabPanel` / `isFrontPanel`: `id` is its control's
    /// front panel.
    pub fn is_front(&self, id: u32) -> bool {
        self.parent(id)
            .and_then(|c| self.front_panel(c))
            .is_some_and(|f| f == id)
    }
}

fn bounds_of(b: &Block) -> Option<Bounds> {
    Some(Bounds {
        top: b.float(1)?,
        left: b.float(2)?,
        bottom: b.float(3)?,
        right: b.float(4)?,
    })
}

/// 16.3 as an SCR-01 step (module notes): 16.3.4 is the reference
/// (record bytes 6–15) and four zero bytes.
fn step_of(b: &Block) -> Option<Step> {
    let code = u16::try_from(b.int(1)?).ok()?;
    let param = u16::try_from(b.int(2).unwrap_or(0)).ok()?;
    let flags = u16::try_from(b.int(3).unwrap_or(0)).ok()?;
    let mid = b.bytes(4).unwrap_or(&[0; 14]);
    if mid.len() != 14 || mid[10..] != [0; 4] {
        return None;
    }
    let mut r = vec![0x02, 0x01, 0x00, 0x00, 0x00, 0x00];
    r.extend_from_slice(&mid[..10]);
    r.extend_from_slice(&[0, 0, 0, 0]);
    r.extend_from_slice(&code.to_be_bytes());
    r.extend_from_slice(&param.to_be_bytes());
    r.extend_from_slice(&[0, 0]);
    r.extend_from_slice(&flags.to_be_bytes());
    scripts::decode_steps(&r).ok()?.pop()
}

fn object_of(rec: &[u8], m: &Items, e: &[Key]) -> Result<Object, ScriptError> {
    let bad = || malformed("object record");
    let r = Block::decode(rec).ok_or_else(bad)?;
    let id = r
        .int(2)
        .and_then(|i| u32::try_from(i).ok())
        .ok_or_else(bad)?;
    let field = r.block(8).and_then(|f| {
        let rf = f.block(2)?;
        Some(FieldObject {
            // v1.15 §2.11.1: absent, 8.1, 8.4, 8.7 read as 32, 0, 1.
            flags: f.int(1).or(Some(FO_DEFAULT)),
            field: FieldRef {
                occurrence: u32::try_from(rf.int(1)?).ok()?,
                field: u32::try_from(rf.int(2)?).ok()?,
            },
            repetition: rf.int(3).unwrap_or(1),
            repetitions: f.int(3),
            display: f.int(5),
            value_list: f.int(6).and_then(|v| u32::try_from(v).ok()),
            input_method: f.int(4).or(Some(0)),
            keyboard: f.int(7).or(Some(1)),
        })
    });
    let portal = r.block(15).and_then(|p| {
        Some(Portal {
            occurrence: u32::try_from(p.int(2)?).ok()?,
            flags: p.int(3).unwrap_or(0),
            first_row: p.int(5),
            rows: p.float(6).map(|n| n.min(MAX_PORTAL_ROWS)),
            first_object: r.int(6).and_then(|i| u32::try_from(i).ok()),
        })
    });
    let on = join(e, &[&[PER_OBJECT], &knum(id)?]);
    let styled = styled_at(m, &join(&on, &[&[TEXT]]));
    let text =
        get_text(m, &join(&on, &[&[TEXT]])).or_else(|| styled.as_ref().map(|s| s.text.clone()));
    Ok(Object {
        kind: r.int(1).unwrap_or(0),
        id,
        flags: r.int(3).unwrap_or(0),
        bounds: r.block(4).as_ref().and_then(bounds_of),
        style: r.block(5).and_then(|s| s.int(3)),
        text,
        field,
        portal,
        step: r.block(16).and_then(|b| step_of(&b.block(3)?)),
        // The first step part holding one (as `button_record` writes it).
        step_calc: {
            let sc = join(&on, &[&[STEP_CALC]]);
            under(m, &sc).find_map(|(k, _)| {
                (k.full.get(sc.len() + 1)? == &[0x05]).then_some(())?;
                calc_at(m, &k.full[..sc.len() + 2])
            })
        },
        sort: get(m, join(&on, &[&[SORT]])).and_then(|v| sort_of(v)),
        filter: calc_at(m, &join(&on, &[&[FILTER]])),
        shape: r.block(9).and_then(|s| s.int(1)),
        format: get(m, join(&on, &[&[FORMAT]])).cloned(),
        hide: calc_at(m, &join(&on, &[&[HIDE]])),
        acc_title: calc_at(m, &join(&on, &[&[ACC_TITLE]])),
        acc_help: calc_at(m, &join(&on, &[&[ACC_HELP]])),
        placeholder: calc_at(m, &join(&on, &[&[PLACEHOLDER]]))
            .filter(|_| r.int(1) == Some(OBJ_FIELD)),
        entry_calc: calc_at(m, &join(&on, &[&[ENTRY_CALC]]))
            .filter(|_| r.int(1) == Some(OBJ_FIELD)),
        // ponytail: 🔸 only `00` is observed; a second calculation is
        // taken to be `01`. One missing before another keeps its rank.
        text_calcs: {
            let all = match crate::tables::under(m, &join(&on, &[&[TEXT_CALCS]])).next() {
                Some(_) => 0u8..=0x7F,
                None => std::ops::RangeInclusive::new(1, 0),
            };
            let mut v: Vec<Calc> = all
                .map(|i| calc_at(m, &join(&on, &[&[TEXT_CALCS], &[i], &[0x05]])))
                .map(Option::unwrap_or_default)
                .collect();
            while v.pop_if(|c| c.source.is_empty()).is_some() {}
            v
        },
        conditions: conditions_of(m, &join(&on, &[&[CONDITIONS]])),
        tab_rank: get(m, join(&on, &[&[TAB_RANK]])).and_then(|v| match **v {
            [a, b] => Some(u16::from_be_bytes([a, b])),
            _ => None,
        }),
        children: match r.int(1) {
            Some(OBJ_PORTAL) => vec![],
            _ => r
                .all(6)
                .filter_map(|v| match v {
                    Value::Int(i) => u32::try_from(*i).ok(),
                    _ => None,
                })
                .collect(),
        },
        tab: r.block(14).and_then(|t| Some((t.int(2)?, t.int(3)?))),
        web_options: r
            .block(11)
            .filter(|w| w.int(1) == Some(WEBV))
            .and_then(|w| w.int(3)),
        label: calc_at(m, &join(&on, &[&[LABEL]])),
        // CHT-01: a chart (11.1 = `CHRT`) keeps its title in `0000`.
        address: match r.block(11).and_then(|w| w.int(1)) {
            Some(crate::charts::CHRT) => None,
            _ => calc_at(m, &join(&on, &[&[0, 0], &[0x05]])),
        },
        name: get_text(m, &join(&on, &[&[OBJECT_NAME]])),
        styled,
        record: r,
    })
}

/// A CAL-42a calculation node: `05` source, `06` executable, either cut
/// when it is long (STO-03b §2.7).
fn calc_at(m: &Items, at: &[Key]) -> Option<Calc> {
    // Most objects have none: one look-up, not one a key.
    crate::tables::under(m, at).next()?;
    let form = |k: u8| scripts::read_cut(m, &join(at, &[&[k]])).ok().flatten();
    Some(Calc {
        source: form(0x05)?,
        exec: form(0x06).unwrap_or_default(),
    })
}

/// Writes `calc` at node `at`: `04` = `01 00`, `05`, `06` (as SCR-01),
/// cut over 1 000 bytes (STO-03b §2.7).
fn put_calc(m: &mut Items, at: &[Key], calc: &Calc) -> Result<(), ScriptError> {
    insert_empty(m, join(at, &[&[0x04]]), vec![0x01, 0x00]);
    scripts::write_cut(m, &join(at, &[&[0x05]]), &calc.source)?;
    scripts::write_cut(m, &join(at, &[&[0x06]]), &calc.exec)
}

/// The executable form `file` holds beside a calculation's source form
/// `source`, wherever that is: a writer that cannot derive it keeps
/// FileMaker's.
pub fn stored_exec(file: &[u8], source: &[u8]) -> Result<Option<Vec<u8>>, ScriptError> {
    let m = items(file)?;
    Ok(m.keys()
        .filter(|k| k.full.last().is_some_and(|x| *x == [0x05]))
        .filter_map(|k| calc_at(&m, &k.full[..k.full.len() - 1]))
        .find(|c| c.source == source && !c.exec.is_empty())
        .map(|c| c.exec))
}

/// The object block of the layout at `e`, or the object list of the part
/// there.
fn object_bytes(m: &Items, e: &[Key]) -> Result<Option<Vec<u8>>, ScriptError> {
    scripts::read_cut(m, &join(e, &[&[OBJECTS]]))
}

pub(crate) fn write_object_bytes(m: &mut Items, e: &[Key], b: &[u8]) -> Result<(), ScriptError> {
    scripts::write_cut(m, &join(e, &[&[OBJECTS]]), b)
}

pub(crate) fn objects_of(m: &Items, e: &[Key]) -> Result<LayoutObjects, ScriptError> {
    let block = match object_bytes(m, e)? {
        Some(b) => Block::decode(&b).ok_or(malformed("object block"))?,
        None => Block::default(),
    };
    let stacking = block
        .all(1)
        .map(|v| match v {
            Value::Int(i) => u32::try_from(*i).map_err(|_| malformed("stacking order")),
            _ => Err(malformed("stacking order")),
        })
        .collect::<Result<_, _>>()?;
    let objects: Vec<Object> = block
        .all(2)
        .map(|v| match v {
            Value::Bytes(r) => object_of(r, m, e),
            _ => Err(malformed("object record")),
        })
        .collect::<Result<_, _>>()?;
    let fi = join(e, &[&[FIELD_INDEX]]);
    let field_index = crate::tables::under(m, &fi)
        .filter(|(k, _)| {
            k.kind == ItemKind::Value && k.full.len() == fi.len() + 3 && k.full.starts_with(&fi)
        })
        .filter_map(|(k, v)| {
            let n = |i: usize| parse_key_number(&k.full[fi.len() + i]);
            Some(IndexEntry {
                occurrence: n(0)?,
                field: n(1)?,
                object: n(2)?,
                value: v.clone(),
            })
        })
        .collect();
    let t = join(e, &[&[TAB_ORDER]]);
    let mut tab_order: Vec<u32> = crate::tables::under(m, &t)
        .filter(|(k, _)| {
            k.kind == ItemKind::Value && k.full.len() == t.len() + 1 && k.full.starts_with(&t)
        })
        .filter_map(|(_, v)| {
            let (&[0, len], r) = v.split_first_chunk::<2>()? else {
                return None;
            };
            parse_id_value(r.get(..usize::from(len))?)
        })
        .collect();
    // Key 15 first; without it, the objects' own ranks (`07`).
    if tab_order.is_empty() {
        let mut ranked: Vec<(u16, u32)> = objects
            .iter()
            .filter_map(|o: &Object| Some((o.tab_rank?, o.id)))
            .collect();
        ranked.sort_unstable();
        tab_order = ranked.into_iter().map(|r| r.1).collect();
    }
    Ok(LayoutObjects {
        block,
        stacking,
        objects,
        last_id: get(m, join(e, &[&[PER_OBJECT], &[0]])).and_then(|v| parse_id_value(v)),
        field_index,
        tab_order,
    })
}

/// LAY-03 v1.2 §2.8: the length of a key `0D` value (older objects: 179).
pub const FORMAT_LEN: usize = 213;

const NEGATIVES: [cal01::display::Negative; 8] = {
    use cal01::display::Negative::*;
    [
        Minus, Trailing, Parens, Angle, Cr, Triangle, Absolute6, Absolute7,
    ]
};
const DATES: [cal01::display::DateFormat; 10] = {
    use cal01::display::DateFormat::*;
    [
        AsEntered,
        Custom,
        Short2,
        AbbrevMonth,
        LongMonth,
        AbbrevWeekday,
        LongWeekday,
        Short4,
        SystemShort,
        SystemLong,
    ]
};
const LEADS: [cal01::display::Lead; 3] = {
    use cal01::display::Lead::*;
    [None, Zero, Space]
};

/// §2.8.2: bytes 2–3 for a number format.
fn number_flags(n: &cal01::display::NumberFormat) -> u16 {
    use cal01::display::{Notation, NumberStyle as N};
    let mut f = match n.style {
        N::AsEntered => 0x0001,
        N::General => 0x0100,
        N::Boolean => 0x0020,
        N::Decimal => 0,
        N::Currency => 0x0204,
        N::Percent => 0x0014,
        N::Scientific => 0x8104,
    };
    f |= match n.notation {
        Notation::None => 0,
        Notation::After => 0x0004,
        Notation::SignSymbol => 0x0804,
        Notation::SymbolSign => 0x0C04,
    };
    for (on, bit) in [
        (n.thousands, 0x0002),
        (n.decimals.is_some(), 0x0008),
        (n.negative_color, 0x1000),
        (n.hide_zero, 0x2000),
        (n.system_separators, 0x4000),
    ] {
        if on {
            f |= bit;
        }
    }
    f
}

/// §2.8.6, §2.9.4: bytes 150–151 for a time format (`0290` and `0490`
/// the system formats).
fn time_flags(t: &cal01::display::TimeFormat) -> u16 {
    use cal01::display::TimeStyle as T;
    let parts = match t.style {
        T::AsEntered => 0x0F,
        T::Hms => 0x07,
        T::Hm => 0x03,
        T::Ms => 0x06,
        T::H => 0x01,
        T::M => 0x02,
        T::S => 0x04,
        T::SystemShort => 0x0200,
        T::SystemLong => 0x0400,
    };
    0x80 | parts | if t.twelve_hour { 0 } else { 0x10 }
}

/// LAY-03 v1.2 §2.8: the data format of a key `0D` value (213 bytes;
/// older 179-byte values are read with the same map, the missing bytes as
/// zero); `None` when shorter than byte 151. Choices (🔸):
/// - number type, first match: `8000` scientific, `0020` Booléen, `0010`
///   with `0004` Pourcentage, `0200` with `0004` Devise, `0100` Général,
///   `0001` Tel que saisi, else Décimal (§2.9.2: Devise and Pourcentage
///   without `0004` show a plain number);
/// - byte 5 above 7, byte 60 above 9 and leading characters above 2 read
///   as `-1234`, as entered and none;
/// - byte 150 `04` reads as « Heure système longue »; otherwise byte 151
///   with neither `08` nor an hours/minutes/seconds bit as « courte »;
///   `01 04` alone as `hhmmss`.
pub fn decode_format(v: &[u8]) -> Option<cal01::display::FieldFormat> {
    use cal01::display::{
        DateOptions, FieldFormat, Notation, NumberFormat, NumberStyle as N, TimeFormat,
        TimeStyle as T,
    };
    v.get(151)?;
    let at = |i: usize| v.get(i).copied().unwrap_or(0);
    let unit = |i: usize| u16::from_be_bytes([at(i), at(i + 1)]);
    let ch = |i: usize| char::from_u32(u32::from(unit(i))).unwrap_or('\0');
    let text = |i: usize, n: usize| {
        let units: Vec<u16> = (0..n / 2)
            .map(|k| unit(i + 2 * k))
            .take_while(|u| *u != 0)
            .collect();
        String::from_utf16_lossy(&units)
    };
    let lead = |i: usize| LEADS.get(usize::from(at(i))).copied().unwrap_or_default();
    let f = unit(2);
    let has = |bit: u16| f & bit != 0;
    let style = if has(0x8000) {
        N::Scientific
    } else if has(0x0020) {
        N::Boolean
    } else if has(0x0010) && has(0x0004) {
        N::Percent
    } else if has(0x0200) && has(0x0004) {
        N::Currency
    } else if has(0x0100) {
        N::General
    } else if has(0x0001) {
        N::AsEntered
    } else {
        N::Decimal
    };
    let notation = match (has(0x0004), f & 0x0C00) {
        (false, _) => Notation::None,
        (true, 0x0C00) => Notation::SymbolSign,
        (true, 0x0800) => Notation::SignSymbol,
        (true, _) => Notation::After,
    };
    let t = at(151);
    let time_style = if at(150) == 0x04 {
        T::SystemLong
    } else if t & 0x08 != 0 {
        T::AsEntered
    } else {
        match t & 0x07 {
            7 | 5 => T::Hms,
            3 => T::Hm,
            6 => T::Ms,
            1 => T::H,
            2 => T::M,
            4 => T::S,
            _ => T::SystemShort,
        }
    };
    Some(FieldFormat {
        number: NumberFormat {
            style,
            decimals: has(0x0008).then(|| u32::from(at(27))),
            hide_zero: has(0x2000),
            thousands: has(0x0002),
            system_separators: has(0x4000),
            thousands_sep: ch(18),
            decimal_sep: ch(20),
            negative: NEGATIVES
                .get(usize::from(at(5)))
                .copied()
                .unwrap_or_default(),
            notation,
            symbol: text(6, 12),
            negative_color: has(0x1000),
            color: [at(22), at(23), at(24), at(25)],
            true_label: text(28, 16),
            false_label: text(44, 16),
        },
        date: DATES.get(usize::from(at(60))).copied().unwrap_or_default(),
        date_opts: DateOptions {
            day_lead: lead(63),
            month_lead: lead(62),
            separator: ch(64),
            elements: [at(66), at(67), at(68), at(69)],
            separators: std::array::from_fn(|k| text(70 + 16 * k, 16)),
        },
        time: TimeFormat {
            style: time_style,
            twelve_hour: t & 0x10 == 0,
            am: text(158, 16),
            pm: text(174, 16),
            hour_lead: lead(153),
            minsec_lead: lead(154),
            separator: if early_separator(v) { ':' } else { ch(156) },
        },
    })
}

/// Whether key `0D` value `v` holds the time separator `:` one byte early,
/// as BaseCraft wrote it up to 0.1.4: `00 3A` at 155–156, over the `3A`
/// FileMaker had put at 157 or a zero.
fn early_separator(v: &[u8]) -> bool {
    matches!(v.get(155..158), Some([0, 0x3A, 0 | 0x3A]))
}

/// LAY-03 v1.2 §2.8: the key `0D` value of `f`. `base` (the value as
/// read) is returned unchanged when it decodes to `f`; otherwise its
/// unidentified bytes (🔸) are kept and it grows to [`FORMAT_LEN`]. A new
/// value starts `00 0C` with zeros elsewhere (2 decimals at byte 27).
/// Bytes 2–3 and 150–151 keep their stored bits when they decode to the
/// same settings.
pub fn encode_format(f: &cal01::display::FieldFormat, base: Option<&[u8]>) -> Vec<u8> {
    let old = base.and_then(decode_format);
    let mut b = match (base, &old) {
        (Some(b), Some(o)) if o == f && !early_separator(b) => return b.to_vec(),
        (Some(b), Some(_)) => b.to_vec(),
        _ => {
            let mut b = vec![0; FORMAT_LEN];
            b[1] = 0x0C;
            b[27] = 2;
            b
        }
    };
    if b.len() < FORMAT_LEN {
        b.resize(FORMAT_LEN, 0);
    }
    let put_unit =
        |b: &mut Vec<u8>, i: usize, u: u16| b[i..i + 2].copy_from_slice(&u.to_be_bytes());
    let put_ch = |b: &mut Vec<u8>, i: usize, c: char| {
        put_unit(b, i, u16::try_from(u32::from(c)).unwrap_or(0));
    };
    let put_text = |b: &mut Vec<u8>, i: usize, n: usize, s: &str| {
        b[i..i + n].fill(0);
        for (k, u) in s.encode_utf16().take(n / 2).enumerate() {
            put_unit(b, i + 2 * k, u);
        }
    };
    let n = &f.number;
    if old
        .as_ref()
        .is_none_or(|o| number_flags(&o.number) != number_flags(n))
    {
        put_unit(&mut b, 2, number_flags(n));
    }
    b[5] = NEGATIVES.iter().position(|x| *x == n.negative).unwrap_or(0) as u8;
    put_text(&mut b, 6, 12, &n.symbol);
    put_ch(&mut b, 18, n.thousands_sep);
    put_ch(&mut b, 20, n.decimal_sep);
    b[22..26].copy_from_slice(&n.color);
    if let Some(d) = n.decimals {
        b[27] = u8::try_from(d).unwrap_or(u8::MAX);
    }
    put_text(&mut b, 28, 16, &n.true_label);
    put_text(&mut b, 44, 16, &n.false_label);
    let d = &f.date_opts;
    let lead = |l| LEADS.iter().position(|x| *x == l).unwrap_or(0) as u8;
    b[60] = DATES.iter().position(|x| *x == f.date).unwrap_or(0) as u8;
    b[62] = lead(d.month_lead);
    b[63] = lead(d.day_lead);
    put_ch(&mut b, 64, d.separator);
    b[66..70].copy_from_slice(&d.elements);
    for (k, s) in d.separators.iter().enumerate() {
        put_text(&mut b, 70 + 16 * k, 16, s);
    }
    let t = &f.time;
    if old
        .as_ref()
        .is_none_or(|o| time_flags(&o.time) != time_flags(t))
    {
        put_unit(&mut b, 150, time_flags(t));
    }
    b[153] = lead(t.hour_lead);
    b[154] = lead(t.minsec_lead);
    put_ch(&mut b, 156, t.separator);
    put_text(&mut b, 158, 16, &t.am);
    put_text(&mut b, 174, 16, &t.pm);
    b
}

// ---------------------------------------------------------------- LAY-05

/// One conditional-formatting condition (§2.4).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Condition {
    /// `01`: a value condition's (first) value as stored (a date as
    /// month/day/year), or an « x jours » operator's day count; empty for
    /// a formula.
    pub text: String,
    /// `06` (v1.1): the second value of « est comprise entre » (operator
    /// 1), in the same form; empty otherwise.
    pub second: String,
    /// `05`: the formula, or a value condition's operand (`Date(1;1;2021)`).
    /// `None` when absent, as in conditions pasted as clipboard XML
    /// (v1.3 §2.6): such a condition applies nothing.
    pub calc: Option<Calc>,
    /// `0D` as stored, read through [`Effects::decode`].
    pub effects: Vec<u8>,
}

/// A property value of an effects block.
#[derive(Debug, Clone, PartialEq)]
pub enum Prop {
    /// Field 3.
    Int(u64),
    /// Field 5: red, green, blue, alpha, 0 to 1 (four 32-bit floats).
    Color([f64; 4]),
    /// In an object's style only: a property of another form (a length, a
    /// shadow), its whole block kept as stored.
    Other(Vec<u8>),
}

/// Property numbers (§2.4).
pub const PROP_FILL: u64 = 7;
pub const PROP_BOLD: u64 = 65;
pub const PROP_ITALIC: u64 = 67;
pub const PROP_TEXT_COLOR: u64 = 70;
/// v1.1: *Barré*, 1 = on, 0 = off.
pub const PROP_STRIKE: u64 = 504;
/// v1.1: *Souligné*, 1 = on, 0 = off.
pub const PROP_UNDERLINE: u64 = 505;
pub const PROP_ICON_COLOR: u64 = 514;
/// Mask bits (v1.2 §2.5): the condition is on (its checkbox ticked), the
/// text colour is applied, the fill colour is applied.
pub const MASK_ON: u64 = 1;
pub const MASK_TEXT_COLOR: u64 = 2;
pub const MASK_FILL: u64 = 4;
/// Value operators (§2.2) beyond 3–16: two values (1, 2, keys `01` and
/// `06`) and « x jours » (17–20, days in `01`); stored as their number
/// (v1.1, v1.2 §2.5: `18 02`, `18 12` … `18 14`).
pub const OP_BETWEEN: u64 = 1;
pub const OP_NOT_BETWEEN: u64 = 2;
pub const OP_MORE_DAYS_AFTER: u64 = 17;
pub const OP_MORE_DAYS_BEFORE: u64 = 18;
pub const OP_LESS_DAYS_AFTER: u64 = 19;
pub const OP_LESS_DAYS_BEFORE: u64 = 20;

/// The typed view of an effects block `0D`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Effects {
    /// Field 1.
    pub mask: u64,
    /// Every property, in stored order (both groups).
    pub props: Vec<(u64, Prop)>,
    /// Field 3: the value operator from 1 (§2.2), 0 for a formula.
    pub operator: u64,
}

/// What a true condition sets; `None` keeps the object's own style.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CondStyle {
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub text_color: Option<[f64; 4]>,
    /// v1.2: the fill colour (property 7 under mask bit 4).
    pub fill: Option<[f64; 4]>,
    pub strike: Option<bool>,
    pub underline: Option<bool>,
}

impl CondStyle {
    /// `later` over `self`: each property it sets wins (§2.3).
    pub fn then(self, later: CondStyle) -> CondStyle {
        CondStyle {
            bold: later.bold.or(self.bold),
            italic: later.italic.or(self.italic),
            text_color: later.text_color.or(self.text_color),
            fill: later.fill.or(self.fill),
            strike: later.strike.or(self.strike),
            underline: later.underline.or(self.underline),
        }
    }
}

pub(crate) fn prop_of(b: &Block) -> Option<(u64, Prop)> {
    let n = b.int(1)?;
    if let Some(v) = b.int(3) {
        return Some((n, Prop::Int(v)));
    }
    let c = b.block(5)?;
    Some((
        n,
        Prop::Color([c.float(1)?, c.float(2)?, c.float(3)?, c.float(4)?]),
    ))
}

pub(crate) fn prop_block(n: u64, p: Prop) -> Value {
    let mut b = ints(&[(1, n)]);
    match p {
        Prop::Other(v) => return Value::Bytes(v),
        Prop::Int(v) => b.0.push((3, Value::Int(v))),
        Prop::Color(c) => {
            let c = Block(
                (1..=4)
                    .zip(c)
                    .map(|(i, f)| (i, Value::F32(f as f32)))
                    .collect(),
            );
            b.0.push((5, nested(&c)));
        }
    }
    nested(&b)
}

impl Effects {
    /// `None` when `v` is not a tagged block. v1.1 layout: 1 mask,
    /// 2 = { 1 = { 1 = group, 1 = group }, 3 }, 3 operator; a group is
    /// { 1, 2, 3 = { 1 = property … } }.
    pub fn decode(v: &[u8]) -> Option<Self> {
        let b = Block::decode(v)?;
        let groups = b.block(2).and_then(|g| g.block(1)).unwrap_or_default();
        let mut props = vec![];
        for g in groups.all(1) {
            let Value::Bytes(g) = g else { continue };
            let list = Block::decode(g)
                .and_then(|g| g.block(3))
                .unwrap_or_default();
            for p in list.all(1) {
                if let Value::Bytes(p) = p
                    && let Some(p) = Block::decode(p).as_ref().and_then(prop_of)
                {
                    props.push(p);
                }
            }
        }
        Some(Self {
            mask: b.int(1).unwrap_or(0),
            props,
            operator: b.int(3).unwrap_or(0),
        })
    }

    /// A new block for `style` and `operator` (module notes).
    pub fn new(style: &CondStyle, operator: u64) -> Self {
        let on = |b: Option<bool>| Prop::Int(if b == Some(true) { 2 } else { 1 });
        let flag = |b: Option<bool>| Prop::Int(u64::from(b == Some(true)));
        let bit = |on: bool, b: u64| if on { b } else { 0 };
        Self {
            mask: MASK_ON
                | bit(style.text_color.is_some(), MASK_TEXT_COLOR)
                | bit(style.fill.is_some(), MASK_FILL),
            props: vec![
                (PROP_FILL, Prop::Color(style.fill.unwrap_or([1.0; 4]))),
                (PROP_BOLD, on(style.bold)),
                (PROP_ITALIC, on(style.italic)),
                (
                    PROP_TEXT_COLOR,
                    Prop::Color(style.text_color.unwrap_or([0.0, 0.0, 0.0, 1.0])),
                ),
                (PROP_STRIKE, flag(style.strike)),
                (PROP_UNDERLINE, flag(style.underline)),
                (PROP_ICON_COLOR, Prop::Color([0.0; 4])),
            ],
            operator,
        }
    }

    /// The block's bytes (v1.1): group `1 = 1, 2 = 1` with every property
    /// but 514, group `1 = 4, 2 = 1` with 514, then `18 00` and the
    /// operator.
    pub fn encode(&self) -> Vec<u8> {
        let group = |kind: u64, icon: bool| {
            let list = Block(
                self.props
                    .iter()
                    .filter(|p| (p.0 == PROP_ICON_COLOR) == icon)
                    .map(|(n, p)| (1, prop_block(*n, p.clone())))
                    .collect(),
            );
            let mut g = ints(&[(1, kind), (2, 1)]);
            g.0.push((3, nested(&list)));
            g
        };
        let groups = Block(vec![
            (1, nested(&group(1, false))),
            (1, nested(&group(4, true))),
        ]);
        let two = Block(vec![(1, nested(&groups)), (3, Value::Int(0))]);
        Block(vec![
            (1, Value::Int(self.mask)),
            (2, nested(&two)),
            (3, Value::Int(self.operator)),
        ])
        .encode()
    }

    pub fn prop(&self, n: u64) -> Option<Prop> {
        self.props.iter().find(|p| p.0 == n).map(|p| p.1.clone())
    }

    /// v1.2 §2.5: the condition's checkbox is ticked (mask bit 1). A
    /// condition that is off applies nothing.
    pub fn is_on(&self) -> bool {
        self.mask & MASK_ON != 0
    }

    /// What this condition sets when true (module notes): bold and
    /// italic at 2, strikethrough and underline at 1, the text colour
    /// under mask bit 2, the fill under bit 4 (v1.2).
    pub fn style(&self) -> CondStyle {
        let is = |n, v| (self.prop(n) == Some(Prop::Int(v))).then_some(true);
        let color = |n, bit| match self.prop(n) {
            Some(Prop::Color(c)) if self.mask & bit != 0 => Some(c),
            _ => None,
        };
        CondStyle {
            bold: is(PROP_BOLD, 2),
            italic: is(PROP_ITALIC, 2),
            text_color: color(PROP_TEXT_COLOR, MASK_TEXT_COLOR),
            fill: color(PROP_FILL, MASK_FILL),
            strike: is(PROP_STRIKE, 1),
            underline: is(PROP_UNDERLINE, 1),
        }
    }
}

fn conditions_of(m: &Items, at: &[Key]) -> Vec<Condition> {
    let n = get(m, join(at, &[&[0x04]])).map_or(0, |v| match **v {
        [a, b] => u16::from_be_bytes([a, b]),
        _ => 0,
    });
    (0..n)
        .map(|i| {
            let c = join(at, &[&i.to_be_bytes()]);
            Condition {
                text: get_text(m, &join(&c, &[&[TEXT]])).unwrap_or_default(),
                second: get_text(m, &join(&c, &[&[0x06]])).unwrap_or_default(),
                calc: calc_at(m, &join(&c, &[&[0x05]])),
                effects: get(m, join(&c, &[&[FORMAT]])).cloned().unwrap_or_default(),
            }
        })
        .collect()
}

fn object_node(m: &Items, e: &[Key], object: u32) -> Result<FullKey, ScriptError> {
    objects_of(m, e)?
        .get(object)
        .ok_or(TableError::NotFound(object))?;
    Ok(join(e, &[&[PER_OBJECT], &knum(object)?]))
}

/// Sets (or with `None` removes) the hide calculation of `object` on
/// layout `layout` (§2.4, `8D`).
pub fn set_object_hide(
    file: &mut Vec<u8>,
    layout: u32,
    object: u32,
    hide: Option<&Calc>,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, layout, who, storage, |m, e| {
        let at = join(&object_node(m, e, object)?, &[&[HIDE]]);
        remove_under(m, &at);
        if let Some(c) = hide {
            put_calc(m, &at, c)?;
        }
        let bit = if hide.is_some() { HAS_HIDE } else { 0 };
        set_flag_bits(m, e, object, HAS_HIDE, bit)
    })
}

/// v1.4 §2.9: names `object` (*Nom*, key `10`), or with `None` or `""`
/// removes its name. A tab or slide control has no name: its front panel
/// ([`LayoutObjects::front_panel`]) is named instead, as the inspector
/// does. Returns the id named.
pub fn set_object_name(
    file: &mut Vec<u8>,
    layout: u32,
    object: u32,
    name: Option<&str>,
    who: Author<'_>,
    storage: Storage,
) -> Result<u32, ScriptError> {
    let mut named = object;
    edit_layout(file, layout, who, storage, |m, e| {
        let objs = objects_of(m, e)?;
        let o = objs.get(object).ok_or(TableError::NotFound(object))?;
        if matches!(o.kind, OBJ_TAB_CONTROL | OBJ_SLIDE_CONTROL) {
            named = objs
                .front_panel(object)
                .ok_or(TableError::NotFound(object))?;
        }
        let at = join(&object_node(m, e, named)?, &[&[OBJECT_NAME]]);
        if let Some(old) = objs.get(named).and_then(|o| o.name.as_deref()) {
            name_entry(m, e, old, named, false)?;
        }
        let name = name.unwrap_or("");
        set_text(m, &at, name)?;
        // v1.9 §2.1: the object-name index.
        name_entry(m, e, name, named, true)
    })?;
    Ok(named)
}

/// v1.4 §2.9: makes `panel` the default front tab of tab control
/// `control` (13.5 = its id).
pub fn set_default_tab(
    file: &mut Vec<u8>,
    layout: u32,
    control: u32,
    panel: u32,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, layout, who, storage, |m, e| {
        let mut objs = objects_of(m, e)?;
        let ok = objs
            .get(control)
            .is_some_and(|c| c.kind == OBJ_TAB_CONTROL && c.children.contains(&panel));
        if !ok {
            return Err(TableError::NotFound(panel).into());
        }
        let slot = record_slot(&mut objs.block, control).ok_or(TableError::NotFound(control))?;
        let mut r = Block::decode(slot).ok_or(malformed("object record"))?;
        let mut t = r.block(13).unwrap_or_default();
        t.set(5, Value::Int(u64::from(panel)));
        r.set(13, nested(&t));
        *slot = r.encode();
        write_object_bytes(m, e, &objs.block.encode())
    })
}

/// Replaces the conditional formatting of `object` on layout `layout`
/// (§2.4, `8A`; module notes).
pub fn set_conditions(
    file: &mut Vec<u8>,
    layout: u32,
    object: u32,
    conditions: &[Condition],
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, layout, who, storage, |m, e| {
        let at = join(&object_node(m, e, object)?, &[&[CONDITIONS]]);
        remove_under(m, &at);
        let bit = if conditions.is_empty() {
            0
        } else {
            HAS_CONDITIONS
        };
        set_flag_bits(m, e, object, HAS_CONDITIONS, bit)?;
        if conditions.is_empty() {
            return Ok(());
        }
        let n = u16::try_from(conditions.len()).map_err(|_| malformed("conditions"))?;
        insert_empty(m, join(&at, &[&[0x04]]), n.to_be_bytes().to_vec());
        for (i, c) in (0u16..).zip(conditions) {
            let ci = join(&at, &[&i.to_be_bytes()]);
            let text = join(&ci, &[&[TEXT]]);
            insert_empty(m, text.clone(), vec![]);
            if !c.text.is_empty() {
                set_text(m, &text, &c.text)?;
            }
            if let Some(calc) = &c.calc {
                put_calc(m, &join(&ci, &[&[0x05]]), calc)?;
            }
            let second = join(&ci, &[&[0x06]]);
            m.insert(ItemKey::value(second.clone()), vec![]);
            if !c.second.is_empty() {
                set_text(m, &second, &c.second)?;
            }
            m.insert(ItemKey::value(join(&ci, &[&[FORMAT]])), c.effects.clone());
        }
        Ok(())
    })
}

// ---------------------------------------------------------------- LAY-06

/// The record of object `id` in an object block.
pub(crate) fn record_slot(block: &mut Block, id: u32) -> Option<&mut Vec<u8>> {
    block
        .0
        .iter_mut()
        .filter_map(|f| match f {
            (2, Value::Bytes(r)) => Some(r),
            _ => None,
        })
        .find(|r| Block::decode(r).and_then(|x| x.int(2)) == Some(u64::from(id)))
}

/// Sets the `mask` bits of `object`'s field 3 to `bits`.
fn set_flag_bits(
    m: &mut Items,
    e: &[Key],
    object: u32,
    mask: u64,
    bits: u64,
) -> Result<(), ScriptError> {
    let mut objs = objects_of(m, e)?;
    let slot = record_slot(&mut objs.block, object).ok_or(TableError::NotFound(object))?;
    let mut r = Block::decode(slot).ok_or(malformed("object record"))?;
    let f = r.int(3).unwrap_or(OBJ_FLAGS);
    if f & mask == bits {
        return Ok(());
    }
    r.set(3, Value::Int(f & !mask | bits));
    *slot = r.encode();
    write_object_bytes(m, e, &objs.block.encode())
}

/// LAY-06 v1.7 §2.5: field 51 of object `field` = `label`, the id of its label text object.
pub(crate) fn set_label_key(
    file: &mut Vec<u8>,
    layout: u32,
    field: u32,
    label: u32,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_record(file, layout, field, who, storage, |r| {
        r.set(OBJ_LABEL_KEY, Value::Int(u64::from(label)));
    })
}

/// Changes the record of object `id` of layout `layout` with `f`.
fn edit_record(
    file: &mut Vec<u8>,
    layout: u32,
    id: u32,
    who: Author<'_>,
    storage: Storage,
    f: impl FnOnce(&mut Block),
) -> Result<(), ScriptError> {
    edit_layout(file, layout, who, storage, |m, e| {
        let mut objs = objects_of(m, e)?;
        let slot = record_slot(&mut objs.block, id).ok_or(TableError::NotFound(id))?;
        let mut r = Block::decode(slot).ok_or(malformed("object record"))?;
        f(&mut r);
        *slot = r.encode();
        write_object_bytes(m, e, &objs.block.encode())
    })
}

/// Tab-order position `pos` (from 1) = `object` (§2.3): `15/<pos>` =
/// `00 02 01 <id> 00000000 01`, and when `rank` (a hand-set position,
/// LAY-02 v1.10) `05/<id>/07` = `pos`.
fn put_tab_entry(
    m: &mut Items,
    e: &[Key],
    pos: u16,
    object: u32,
    rank: bool,
) -> Result<(), ScriptError> {
    let at = join(e, &[&[TAB_ORDER], &pos.to_be_bytes()]);
    insert_empty(m, at, index_ref(object)?);
    if rank {
        let at = join(e, &[&[PER_OBJECT], &knum(object)?, &[TAB_RANK]]);
        insert_empty(m, at, pos.to_be_bytes().to_vec());
    }
    Ok(())
}

/// Sets the anchors of `object` on layout `layout` (LAY-06 §2.3): any of
/// [`ANCHOR_LEFT`], [`ANCHOR_TOP`], [`ANCHOR_RIGHT`], [`ANCHOR_BOTTOM`];
/// the other bits of field 3 are kept.
pub fn set_anchors(
    file: &mut Vec<u8>,
    layout: u32,
    object: u32,
    anchors: u64,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, layout, who, storage, |m, e| {
        set_flag_bits(m, e, object, ANCHORS, anchors & ANCHORS)
    })
}

/// Replaces the tab order of layout `layout` with `order` (LAY-06
/// §2.3): key `15` and every object's `07` are rewritten together; an
/// object left out loses its `07`.
pub fn set_tab_order(
    file: &mut Vec<u8>,
    layout: u32,
    order: &[u32],
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, layout, who, storage, |m, e| {
        let objs = objects_of(m, e)?;
        if let Some(&id) = order.iter().find(|&&id| objs.get(id).is_none()) {
            return Err(TableError::NotFound(id).into());
        }
        // v1.10 X09: the order set by hand, `07` on every object in it.
        write_tab_order(m, e, &objs, order, true)
    })
}

/// Appends `ids` to the end of the tab order of layout `layout` (LAY-02
/// v1.11, X15–X16: key `15` only, no `07`); ids already in it are left.
pub fn append_tab_order(
    file: &mut Vec<u8>,
    layout: u32,
    ids: &[u32],
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, layout, who, storage, |m, e| {
        let objs = objects_of(m, e)?;
        let mut n = objs.tab_order.len();
        for &id in ids.iter().filter(|i| !objs.tab_order.contains(i)) {
            objs.get(id).ok_or(TableError::NotFound(id))?;
            n += 1;
            let pos = u16::try_from(n).map_err(|_| malformed("tab order"))?;
            put_tab_entry(m, e, pos, id, false)?;
        }
        Ok(())
    })
}

/// The objects of layout `id` (LAY-02).
pub fn read_objects(file: &[u8], id: u32) -> Result<LayoutObjects, ScriptError> {
    let e = entry_path(id)?;
    objects_of(&crate::tables::items_under(file, &e)?, &e)
}

/// An object decoded from its record alone, without node parts (text,
/// calculations): one not yet in a file.
pub fn object_from_record(r: &Block) -> Result<Object, ScriptError> {
    object_of(&r.encode(), &Items::new(), &[])
}

/// LAY-10 §2.3: the left edges of `n` segments across a bar `width` wide,
/// then the last one's right edge: round(1 + k(width − 2)/n), k = 0…n.
pub fn segment_edges(width: f64, n: usize) -> Vec<f64> {
    (0..=n)
        .map(|k| (1.0 + k as f64 * (width - 2.0) / n.max(1) as f64).round())
        .collect()
}

fn common(kind: u64, b: Bounds, style: u64) -> Block {
    let mut f = Block::default();
    for (n, v) in [(1, b.top), (2, b.left), (3, b.bottom), (4, b.right)] {
        f.0.push((n, Value::Float(v)));
    }
    let mut r = ints(&[(1, kind), (2, 0), (3, OBJ_FLAGS)]);
    r.0.push((4, nested(&f)));
    let s = crate::themes::ObjectStyle::default_for(style);
    r.0.push((5, nested(&s.encode())));
    r
}

/// A field object record (§2.3): one repetition from the first, control
/// style `display`, value list `value_list` (8.6); the style number
/// follows the control style (61, 63 pop-up, 64 checkboxes, 65 radio
/// buttons).
pub fn field_record(b: Bounds, field: FieldRef, display: u64, value_list: Option<u32>) -> Block {
    let rf = ints(&[
        (1, u64::from(field.occurrence)),
        (2, u64::from(field.field)),
        (3, 1),
    ]);
    let mut f = ints(&[(1, 32)]);
    f.0.push((2, nested(&rf)));
    f.0.extend(ints(&[(3, 1), (5, display)]).0);
    if let Some(v) = value_list {
        f.0.push((6, Value::Int(u64::from(v))));
    }
    f.0.extend(ints(&[(7, 1), (8, 1)]).0);
    let mut r = common(OBJ_FIELD, b, field_style(display, 32));
    r.0.push((8, nested(&f)));
    r
}

/// A text object record (§2.4): style 70, 7.1 = 0 ([`set_text_flags`]
/// for text with placeholders). Its text goes to [`add_object`].
pub fn text_record(b: Bounds) -> Block {
    let mut r = common(OBJ_TEXT, b, 70);
    r.0.push((7, nested(&ints(&[(1, 0)]))));
    r
}

/// 7.1 of text record `r` set to `flags`.
pub fn set_text_flags(r: &mut Block, flags: u64) {
    r.set(7, nested(&ints(&[(1, flags)])));
}

/// LAY-09 v1.5 §2.5: what a writer stores in 7.1 for `text`:
/// [`TEXT_PLACEHOLDERS`] when it holds a placeholder, else 0. `text` may be
/// as typed, its fields and symbols by name: the callers store the
/// identifiers later. 🔸 So a name that is none's sets the bit too.
pub fn text_flags_for(text: &str) -> u64 {
    if crate::merge::has_placeholder(text) {
        TEXT_PLACEHOLDERS
    } else {
        0
    }
}

/// LAY-09 v1.5 §2.5: bit `08` of a text object's 7.1, « this text holds
/// placeholders »; its merge fields, variables and symbols are replaced
/// only with it (`<TextObj flags>` on the clipboard). The text wraps with
/// it, as with bit `02` ([`TEXT_WRAP`]), which is kept as read.
pub const TEXT_PLACEHOLDERS: u64 = 8;

/// LAY-09 v1.11 §2.1.4 (P24): bits `20` and `80` of 7.1, set with
/// [`TEXT_PLACEHOLDERS`] (7.1 = `A8`) on a text object holding a layout
/// calculation (`<<ƒ:…>>`). 🔸 Their meaning alone.
pub const TEXT_CALC: u64 = 0xA0;

/// LAY-09 v1.7 §2.5 (P09): bit `02` of 7.1, « the text wraps inside the
/// object's width »; without it and without [`TEXT_PLACEHOLDERS`] the
/// text stays on one line. No part in placeholders (P08). 🔸 Which gesture
/// sets it is unknown.
pub const TEXT_WRAP: u64 = 2;

/// 7.1 of a text object's record, when stored.
pub fn text_flags(o: &Object) -> Option<u64> {
    o.record.block(7)?.int(1)
}

/// A rectangle ([`OBJ_RECTANGLE`], style 51) or line ([`OBJ_LINE`],
/// style 50): 9.1 = 5 or 4, 9.2 = 0.
pub fn shape_record(b: Bounds, kind: u64) -> Block {
    let style = if kind == OBJ_LINE { 50 } else { 51 };
    let mut r = common(kind, b, style);
    r.0.push((9, nested(&ints(&[(1, kind), (2, 0)]))));
    r
}

/// A button (§2.5) running `step`, labelled `label`: style 80. The
/// calculation of the step's first part holding one (Perform Script's
/// parameter in part 0, Go to Layout's name in part 5) goes to
/// `05/<id>/11/<part>`.
pub fn button_record(
    b: Bounds,
    step: &Step,
    label: Option<&str>,
) -> Result<NewObject, ScriptError> {
    let mut r = common(OBJ_BUTTON, b, 80);
    r.0.push((16, nested(&button_field(step, 0, 8)?)));
    let calc = step
        .parts
        .iter()
        .find_map(|(n, p)| Some((*n, p.calc.clone()?)));
    Ok(NewObject {
        record: r,
        text: label.map(str::to_string),
        step_part: calc.as_ref().map_or(0, |(n, _)| *n),
        step_calc: calc.map(|(_, c)| c),
        ..NewObject::default()
    })
}

/// Field 16 of a button (§2.5): 16.1 = 0, 16.2 = `two`, 16.3 = `step`,
/// 16.5 = `five`, 16.6 = 0.
fn button_field(step: &Step, two: u64, five: u64) -> Result<Block, ScriptError> {
    let rec = scripts::encode_step(step)?;
    let mut s = ints(&[
        (1, u64::from(step.code)),
        (2, u64::from(step.param)),
        (3, u64::from(step.flags)),
    ]);
    s.0.push((4, Value::Bytes([&rec[6..16], &[0; 4][..]].concat())));
    let mut f = ints(&[(1, 0), (2, two)]);
    f.0.push((3, nested(&s)));
    f.0.extend(ints(&[(5, five), (6, 0)]).0);
    Ok(f)
}

// ---------------------------------------------------------------- LAY-10

/// LAY-10 §2.3: 16.6, the icon's place relative to the label (XML
/// `displayType`). The button's bounds never change with it.
pub const BUTTON_LABEL_ONLY: u64 = 0;
pub const BUTTON_ICON_ONLY: u64 = 1;
pub const BUTTON_ICON_ABOVE: u64 = 2;
pub const BUTTON_ICON_BELOW: u64 = 3;
pub const BUTTON_ICON_LEFT: u64 = 4;
pub const BUTTON_ICON_RIGHT: u64 = 5;
/// LAY-10 §2.3: 16.5 by default.
pub const ICON_SIZE_DEFAULT: u64 = 16;

/// LAY-10 §2.3: a button's (or segment's) icon settings, 16.4–16.6.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonIcon {
    /// 16.4: the icon's number `n` in the library `1f/05/<n>`
    /// ([`crate::icons`]); `None` when absent.
    pub icon: Option<u32>,
    /// 16.5: the size in pt ([`ICON_SIZE_DEFAULT`] when absent).
    pub size: u64,
    /// 16.6: [`BUTTON_LABEL_ONLY`] … [`BUTTON_ICON_RIGHT`] (0 when absent).
    pub display: u64,
}

impl Default for ButtonIcon {
    fn default() -> Self {
        Self {
            icon: None,
            size: ICON_SIZE_DEFAULT,
            display: BUTTON_LABEL_ONLY,
        }
    }
}

impl Object {
    /// LAY-10: 16.4–16.6 of a button or segment (kind 10).
    pub fn button_icon(&self) -> Option<ButtonIcon> {
        if self.kind != OBJ_BUTTON {
            return None;
        }
        let f = self.record.block(16)?;
        Some(ButtonIcon {
            icon: f.int(4).and_then(|n| u32::try_from(n).ok()),
            size: f.int(5).unwrap_or(ICON_SIZE_DEFAULT),
            display: f.int(6).unwrap_or(BUTTON_LABEL_ONLY),
        })
    }
}

/// LAY-10 §2.3: sets 16.4 (removed for no icon), 16.5 and 16.6 of button
/// (or segment) `object` on layout `layout`; the bounds and the rest of
/// field 16 are kept. The icon must already be in the file's library:
/// [`crate::icons::add_icon`] copies it there, and it stays there when
/// the button goes.
pub fn set_button_icon(
    file: &mut Vec<u8>,
    layout: u32,
    object: u32,
    icon: ButtonIcon,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    if icon.display > BUTTON_ICON_RIGHT {
        return Err(malformed("button display"));
    }
    edit_layout(file, layout, who, storage, |m, e| {
        if let Some(n) = icon.icon {
            let at = crate::icons::icon_node(n).ok_or(TableError::NoId)?;
            if !m.keys().any(|k| k.full.starts_with(&at)) {
                return Err(TableError::NotFound(n).into());
            }
        }
        let mut objs = objects_of(m, e)?;
        let slot = record_slot(&mut objs.block, object).ok_or(TableError::NotFound(object))?;
        let mut r = Block::decode(slot).ok_or(malformed("object record"))?;
        if r.int(1) != Some(OBJ_BUTTON) {
            return Err(malformed("not a button"));
        }
        let mut f = r.block(16).ok_or(malformed("button field 16"))?;
        f.0.retain(|x| x.0 != 4);
        if let Some(n) = icon.icon {
            f.set(4, Value::Int(u64::from(n)));
        }
        f.set(5, Value::Int(icon.size));
        f.set(6, Value::Int(icon.display));
        r.set(16, nested(&f));
        *slot = r.encode();
        write_object_bytes(m, e, &objs.block.encode())
    })
}

// ---------------------------------------------------------------- §2.8

/// A §2.8 record: the common fields with the kind's style class (LAY-04
/// §2.3), then field `n` = `fields`.
fn kind_record(kind: u64, b: Bounds, n: u8, fields: &[(u8, u64)]) -> Block {
    let class = crate::themes::style_class(kind).unwrap_or_default();
    let mut r = common(kind, b, class);
    r.0.push((n, nested(&ints(fields))));
    r
}

/// A tab control: 13 = `{1: 264, 2: 0, 3: 46, 5: 3}` (🔸 as observed).
pub fn tab_control_record(b: Bounds) -> Block {
    kind_record(OBJ_TAB_CONTROL, b, 13, &[(1, 264), (2, 0), (3, 46), (5, 3)])
}

/// A tab panel (bounds relative to its control): 14 = `{1: 1, 2: x,
/// 3: width, 4: 0}`.
pub fn tab_panel_record(b: Bounds, x: u64, width: u64) -> Block {
    kind_record(OBJ_TAB_PANEL, b, 14, &[(1, 1), (2, x), (3, width), (4, 0)])
}

/// A slide control: 19 = `{1: 0}`.
pub fn slide_control_record(b: Bounds) -> Block {
    kind_record(OBJ_SLIDE_CONTROL, b, 19, &[(1, 0)])
}

/// A slide panel (bounds relative to its control): 20 = `{1: 0}`.
pub fn slide_panel_record(b: Bounds) -> Block {
    kind_record(OBJ_SLIDE_PANEL, b, 20, &[(1, 0)])
}

/// A popover button: [`IS_BUTTON`], 17 = `{1: 0, 2: 2, 3: popover,
/// 5: 16, 6: 0}` (v1.4 §2.9: 17.3 is its popover's id; the rest 🔸).
pub fn popover_button_record(b: Bounds, popover: u32) -> Block {
    let mut r = kind_record(
        OBJ_POPOVER_BUTTON,
        b,
        17,
        &[(1, 0), (2, 2), (3, u64::from(popover)), (5, 16), (6, 0)],
    );
    r.set(3, Value::Int(OBJ_FLAGS | IS_BUTTON));
    r
}

/// A popover: 18 = `{1: flags, 3: side, 4: button}` (APP-09 v1.3 §2.7: the
/// side of its button it opens on, 0 right, 1 below, 2 left, 3 above; its
/// button's id, written by [`set_popover_button`] once there is one).
pub fn popover_record(b: Bounds, flags: u64, side: u64) -> Block {
    kind_record(OBJ_POPOVER, b, 18, &[(1, flags), (3, side), (4, 0)])
}

/// APP-09 v1.3 §2.7: 18.4 of `popover` = its button's id.
pub(crate) fn set_popover_button(
    file: &mut Vec<u8>,
    layout: u32,
    (button, popover): (u32, u32),
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_record(file, layout, popover, who, storage, |r| {
        if let Some(mut x) = r.block(18) {
            x.set(4, Value::Int(u64::from(button)));
            r.set(18, Value::Bytes(x.encode()));
        }
    })
}

/// APP-09 v1.4 §2.8: a button bar's 21.1, its segments stacked (bit 1; 🔸
/// the other bits, kept).
pub const BAR_VERTICAL: u64 = 1;

/// A button bar: 21 = `{1: flags}` ([`BAR_VERTICAL`]).
pub fn button_bar_record(b: Bounds, flags: u64) -> Block {
    kind_record(OBJ_BUTTON_BAR, b, 21, &[(1, flags)])
}

/// A button-bar segment (a button, bounds relative to its bar):
/// [`IS_BUTTON`], 16 = `{1: 0, 2: 2, 3: step, 5: 16, 6: 0}`.
pub fn segment_record(b: Bounds, step: &Step) -> Result<Block, ScriptError> {
    let mut r = common(OBJ_SEGMENT, b, crate::themes::CLASS_SEGMENT);
    r.set(3, Value::Int(OBJ_FLAGS | IS_BUTTON));
    r.0.push((16, nested(&button_field(step, 2, 16)?)));
    Ok(r)
}

/// A web viewer: 11 = `{1: WEBV, 2: 0, 3: options}`.
pub fn web_viewer_record(b: Bounds, options: u64) -> Block {
    kind_record(OBJ_WEB_VIEWER, b, 11, &[(1, WEBV), (2, 0), (3, options)])
}

/// A text-constant calculation (CAL-42a: source = executable).
pub fn text_calc(text: &str) -> Result<Calc, ScriptError> {
    let c = crate::containers::text_constant(text).ok_or(malformed("text constant"))?;
    Ok(Calc {
        source: c.clone(),
        exec: c,
    })
}

/// Adds `container` to layout `layout` at `place`, then each of `inside`
/// into it ([`Place::Container`]); returns their ids.
fn add_group(
    file: &mut Vec<u8>,
    layout: u32,
    container: NewObject,
    inside: Vec<NewObject>,
    place: Place,
    who: Author<'_>,
    storage: Storage,
) -> Result<(u32, Vec<u32>), ScriptError> {
    let c = add_object(file, layout, container, place, who, storage)?;
    let ids = inside
        .into_iter()
        .map(|o| add_object(file, layout, o, Place::Container(c), who, storage))
        .collect::<Result<_, _>>()?;
    Ok((c, ids))
}

/// The bounds `0, 0, height, width` of a panel filling container `b`.
fn filling(b: Bounds) -> Bounds {
    Bounds {
        top: 0.0,
        left: 0.0,
        bottom: b.bottom - b.top,
        right: b.right - b.left,
    }
}

/// §2.8: a tab control at `b` with one panel per `(name, tab width)`;
/// each tab follows the last, overlapping it by one point (`Un` 0 / 54,
/// `Deux` 53 / 71), its label the name as a text constant. Returns the
/// control's and the panels' ids.
pub fn add_tab_control(
    file: &mut Vec<u8>,
    layout: u32,
    b: Bounds,
    tabs: &[(&str, u64)],
    place: Place,
    who: Author<'_>,
    storage: Storage,
) -> Result<(u32, Vec<u32>), ScriptError> {
    let mut x = 0;
    let mut panels = vec![];
    for &(name, width) in tabs {
        panels.push(NewObject {
            text: Some(name.into()),
            label: Some(text_calc(name)?),
            ..NewObject::from(tab_panel_record(filling(b), x, width))
        });
        x = (x + width).saturating_sub(1);
    }
    let c = tab_control_record(b).into();
    add_group(file, layout, c, panels, place, who, storage)
}

/// §2.8: a slide control at `b` with `n` panels filling it (🔸 as tab
/// panels).
pub fn add_slide_control(
    file: &mut Vec<u8>,
    layout: u32,
    b: Bounds,
    n: usize,
    place: Place,
    who: Author<'_>,
    storage: Storage,
) -> Result<(u32, Vec<u32>), ScriptError> {
    let panels = (0..n)
        .map(|_| slide_panel_record(filling(b)).into())
        .collect();
    let c = slide_control_record(b).into();
    add_group(file, layout, c, panels, place, who, storage)
}

/// §2.8: a popover button at `b` and its popover at `popover` (🔸 layout
/// coordinates), titled `title` (`"Popover"` by default). v1.4 §2.9: the
/// popover is added first, the button after it with 17.3 = its id.
/// Returns (button, popover).
pub fn add_popover(
    file: &mut Vec<u8>,
    layout: u32,
    (b, popover): (Bounds, Bounds),
    title: Option<Calc>,
    place: Place,
    who: Author<'_>,
    storage: Storage,
) -> Result<(u32, u32), ScriptError> {
    let p = NewObject {
        label: Some(title.map_or_else(|| text_calc("Popover"), Ok)?),
        ..NewObject::from(popover_record(popover, 0, 0))
    };
    let p = add_object(file, layout, p, place, who, storage)?;
    let r = popover_button_record(b, p);
    let b = add_object(file, layout, r, place, who, storage)?;
    set_popover_button(file, layout, (b, p), who, storage)?;
    Ok((b, p))
}

/// §2.8: a button bar at `b` with one unlabelled segment per step
/// ([`add_button_bar_with_labels`]).
pub fn add_button_bar(
    file: &mut Vec<u8>,
    layout: u32,
    b: Bounds,
    steps: &[Step],
    place: Place,
    who: Author<'_>,
    storage: Storage,
) -> Result<(u32, Vec<u32>), ScriptError> {
    let segs: Vec<_> = steps.iter().map(|s| (s.clone(), None)).collect();
    add_button_bar_with_labels(file, layout, b, &segs, place, who, storage)
}

/// §2.8, LAY-10 §2.3: a button bar at `b` (style 78) with one segment
/// (kind 10, style 79) per `(step, label)`, side by side in bar
/// coordinates, inset by 1 pt and of equal widths: edges at
/// round(1 + i × (width − 2) / n), full height (🔸); 1–96, 96–190,
/// 190–285 across 286 pt. A label is the segment's text `01` (🔸 as a
/// button's). Returns the bar's and the segments' ids (the bar's field 6).
pub fn add_button_bar_with_labels(
    file: &mut Vec<u8>,
    layout: u32,
    b: Bounds,
    segments: &[(Step, Option<&str>)],
    place: Place,
    who: Author<'_>,
    storage: Storage,
) -> Result<(u32, Vec<u32>), ScriptError> {
    let (w, h, n) = (b.right - b.left, b.bottom - b.top, segments.len() as f64);
    let edge = |i: usize| (1.0 + i as f64 * (w - 2.0) / n).round();
    let segments = segments
        .iter()
        .enumerate()
        .map(|(i, (s, label))| {
            let sb = Bounds {
                top: 0.0,
                left: edge(i),
                bottom: h,
                right: edge(i + 1),
            };
            Ok(NewObject {
                text: label.map(str::to_string),
                ..segment_record(sb, s)?.into()
            })
        })
        .collect::<Result<_, ScriptError>>()?;
    let c = button_bar_record(b, 0).into();
    add_group(file, layout, c, segments, place, who, storage)
}

/// §2.8: a web viewer at `b` showing `address`, default options.
pub fn add_web_viewer(
    file: &mut Vec<u8>,
    layout: u32,
    b: Bounds,
    address: Calc,
    place: Place,
    who: Author<'_>,
    storage: Storage,
) -> Result<u32, ScriptError> {
    let o = NewObject {
        address: Some(address),
        ..NewObject::from(web_viewer_record(b, WEB_DEFAULT_OPTIONS))
    };
    add_object(file, layout, o, place, who, storage)
}

/// A portal (§2.6) on `occurrence`, `rows` rows from row `first_row`,
/// 15.3 = `flags`: style 83. Its field 6 is set when the first object is
/// added inside it.
pub fn portal_record(b: Bounds, occurrence: u32, first_row: u64, rows: f64, flags: u64) -> Block {
    let mut p = ints(&[
        (1, 0),
        (2, u64::from(occurrence)),
        (3, flags),
        (5, first_row),
    ]);
    p.0.push((6, Value::Float(rows)));
    p.0.push((7, Value::Int(1)));
    let mut r = common(OBJ_PORTAL, b, 83);
    r.0.push((15, nested(&p)));
    r
}

fn insert_empty(m: &mut Items, path: FullKey, v: Vec<u8>) {
    for i in 1..path.len() {
        let node = path[..i].to_vec();
        if !m.contains_key(&ItemKey::value(node.clone())) {
            m.entry(ItemKey::marker(node)).or_default();
        }
    }
    m.insert(ItemKey::value(path), v);
}

/// What [`add_object`] adds: the record and its `05/<id>` values.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NewObject {
    pub record: Block,
    /// `01`: a text object's text or a button's label.
    pub text: Option<String>,
    /// `11/<step_part>`: a button step's calculation.
    pub step_calc: Option<Calc>,
    /// The step part [`NewObject::step_calc`] belongs to (0: a script
    /// parameter, 5: Go to Layout's name or number).
    pub step_part: u16,
    /// `0A`: a portal's sort; its fields join the field index.
    pub sort: Option<Vec<SortEntry>>,
    /// `25`: a portal's filter.
    pub filter: Option<Calc>,
    /// APP-13 v1.3.1 §2.6.1 `04`, `05`: the accessibility title and help.
    pub acc_title: Option<Calc>,
    pub acc_help: Option<Calc>,
    /// v1.13 §2.11 `06`: a field's placeholder text.
    pub placeholder: Option<Calc>,
    /// v1.19 §2.11 `92`: a field's *Défini par calcul* calculation.
    pub entry_calc: Option<Calc>,
    /// Further fields the filter uses (formula bytes are opaque here),
    /// entered in the field index under the portal.
    pub uses: Vec<FieldRef>,
    /// `02`: a tab panel's label, a popover's title (§2.8).
    pub label: Option<Calc>,
    /// `0000/05`: a web viewer's address (§2.8).
    pub address: Option<Calc>,
    /// v1.9 §2.10: `10` the name, with its `08` entry and `8A/04` = 0.
    pub name: Option<String>,
    /// v1.9 §2.4: `01` as a styled node (then `text` is not used).
    pub styled: Option<StyledText>,
    /// 🔸 An id chosen by the caller, kept when it is above the last id
    /// before the [`edit_objects`] call and not taken (the ids skipped stay
    /// unused, as deleted ones do); otherwise, and by default, the last
    /// id + 1 (§2.10).
    pub id: Option<u32>,
}

impl From<Block> for NewObject {
    fn from(record: Block) -> Self {
        Self {
            record,
            ..Self::default()
        }
    }
}

/// Where [`add_object`] puts an object.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    /// The part whose span holds the object's top, else the last part.
    Auto,
    /// Part n (from 1, top to bottom).
    Part(u32),
    /// Inside this portal: no part list, field 3 gets [`IN_PORTAL`].
    Portal(u32),
    /// §2.8: inside this container (tab or slide control or panel, button
    /// bar), bounds relative to it: listed in its field 6, no part list
    /// (🔸 as a portal's object).
    Container(u32),
}

/// v1.9 §2.10: the position of `b` in the spatial index `0A`, whole
/// points (🔸 rounded, and clamped to 0…65 535).
fn spatial_key(b: Bounds, id: u32) -> Vec<u8> {
    let w = |x: f64| (x.round().clamp(0.0, 65_535.0) as u16).to_be_bytes();
    // The third word is id − 1 (§2.10; 🔸 wider ids wrap).
    let n = (id.wrapping_sub(1) as u16).to_be_bytes();
    [w(b.top), w(b.left), n].concat()
}

/// `00 <len> <id value> 00000000 01`: a tab-order or `0A` value (§2.1).
fn index_ref(id: u32) -> Result<Vec<u8>, ScriptError> {
    let v = idv(id)?;
    Ok([&[0, v.len() as u8][..], &v, &[0, 0, 0, 0, 1]].concat())
}

/// v1.9 §2.10: removes every `0A` entry of `ids`.
fn drop_spatial(m: &mut Items, e: &[Key], ids: &BTreeSet<u32>) -> Result<(), ScriptError> {
    let refs = ids
        .iter()
        .map(|&i| index_ref(i))
        .collect::<Result<Vec<_>, _>>()?;
    let at = join(e, &[&[SPATIAL]]);
    let hit: Vec<ItemKey> = crate::tables::under(m, &at)
        .filter(|(k, v)| {
            k.kind == ItemKind::Value && k.full.len() == at.len() + 1 && refs.contains(v)
        })
        .map(|(k, _)| k.clone())
        .collect();
    for k in hit {
        m.remove(&k);
    }
    Ok(())
}

/// v1.10 §2.10 (X11): whether object `id` has an `0A` entry: a field,
/// button, button bar, tab control or web viewer, not inside a portal,
/// and (v1.11) not a button bar's segment (🔸 some of these are missing in
/// the starter files; the rule is not settled).
pub fn in_spatial_index(objs: &LayoutObjects, id: u32) -> bool {
    let segment = || {
        objs.parent(id)
            .and_then(|p| objs.get(p))
            .is_some_and(|p| p.kind == OBJ_BUTTON_BAR)
    };
    // Also inside a portal: what a group in one holds.
    let in_portal = || {
        holders(&holder_map(objs), id)
            .iter()
            .any(|&p| objs.get(p).is_some_and(|p| p.kind == OBJ_PORTAL))
    };
    objs.get(id).is_some_and(|o| {
        matches!(
            o.kind,
            OBJ_FIELD | OBJ_BUTTON | OBJ_BUTTON_BAR | OBJ_TAB_CONTROL | OBJ_WEB_VIEWER
        ) && !o.in_portal()
    }) && !segment()
        && !in_portal()
}

/// Each object a field 6 lists → the object listing it:
/// [`LayoutObjects::parent`], or a portal.
fn holder_map(objs: &LayoutObjects) -> BTreeMap<u32, u32> {
    let mut map = BTreeMap::new();
    for o in &objs.objects {
        for v in o.record.all(6) {
            if let Value::Int(c) = v
                && let Ok(c) = u32::try_from(*c)
            {
                map.entry(c).or_insert(o.id);
            }
        }
    }
    map
}

/// What holds `id` by [`holder_map`], innermost first (at most one per
/// object: a cyclic field 6 ends).
fn holders(map: &BTreeMap<u32, u32>, id: u32) -> Vec<u32> {
    let up = |id: &u32| map.get(id).copied();
    std::iter::successors(up(&id), up).take(map.len()).collect()
}

/// The top left on the layout of each of `ids`, offset by each of its
/// [`holders`].
fn places(objs: &LayoutObjects, ids: &[u32]) -> BTreeMap<u32, (f64, f64)> {
    let map = holder_map(objs);
    let corners = objs.objects.iter();
    let corners: BTreeMap<u32, (f64, f64)> = corners
        .filter_map(|o| Some((o.id, o.bounds.map(|b| (b.top, b.left))?)))
        .collect();
    let place = |&id: &u32| {
        let own = *corners.get(&id)?;
        let up = holders(&map, id).into_iter();
        let at = up.map(|p| corners.get(&p)).try_fold(own, |at, c| {
            let c = c?;
            Some((at.0 + c.0, at.1 + c.1))
        })?;
        Some((id, at))
    };
    ids.iter().filter_map(place).collect()
}

/// v1.10 §2.10: (re)writes the `0A` entry of each of `ids` at its absolute
/// position ([`LayoutObjects::absolute_bounds`], X12) when
/// [`in_spatial_index`]; any other entry of theirs is removed.
fn respatial(m: &mut Items, e: &[Key], ids: &[u32]) -> Result<(), ScriptError> {
    let objs = objects_of(m, e)?;
    let at = join(e, &[&[SPATIAL]]);
    for &id in ids {
        let r = index_ref(id)?;
        let had: Vec<ItemKey> = crate::tables::under(m, &at)
            .filter(|(k, v)| k.kind == ItemKind::Value && k.full.len() == at.len() + 1 && **v == r)
            .map(|(k, _)| k.clone())
            .collect();
        for k in had {
            m.remove(&k);
        }
        if !in_spatial_index(&objs, id) {
            continue;
        }
        if let Some(b) = objs.absolute_bounds(id) {
            insert_empty(m, join(&at, &[&spatial_key(b, id)]), r);
        }
    }
    Ok(())
}

/// `id` and the objects its field 6 holds, recursively (not a portal's).
fn with_children(objs: &LayoutObjects, id: u32) -> Vec<u32> {
    let mut out = vec![id];
    let mut i = 0;
    while let Some(&x) = out.get(i) {
        if let Some(o) = objs.get(x) {
            for c in &o.children {
                if !out.contains(c) {
                    out.push(*c);
                }
            }
        }
        i += 1;
    }
    out
}

/// v1.9 §2.1: the object-name index `08` entry of `name` → `id`; `put`
/// false removes it (when it still points to `id`).
fn name_entry(m: &mut Items, e: &[Key], name: &str, id: u32, put: bool) -> Result<(), ScriptError> {
    if name.is_empty() {
        return Ok(());
    }
    let at = join(e, &[&[NAME_INDEX], &crate::tables::collation_key(name).0]);
    let v = idv(id)?;
    if put {
        insert_empty(m, at, v);
    } else if get(m, at.clone()) == Some(&v) {
        m.remove(&ItemKey::value(at));
    }
    Ok(())
}

/// Removes the empty nodes below `at` (markers with nothing under them),
/// deepest first.
fn prune(m: &mut Items, at: &[Key]) {
    let nodes: Vec<FullKey> = crate::tables::under(m, at)
        .filter(|(k, _)| k.kind != ItemKind::Value && k.full.len() > at.len())
        .map(|(k, _)| k.full.clone())
        .collect();
    for n in nodes.into_iter().rev() {
        if !crate::tables::under(m, &n).any(|(k, _)| k.full.len() > n.len()) {
            m.retain(|k, _| k.full != n);
        }
    }
}

/// LAY-01 v1.5 §2.3: the index of the part holding `top`; below the last
/// part, the last.
fn part_at(parts: &[Part], top: f64) -> Option<usize> {
    let last = parts.len().checked_sub(1)?;
    Some(
        parts
            .iter()
            .position(|p| top < p.top().unwrap_or(0.0) + p.height().unwrap_or(0.0))
            .unwrap_or(last),
    )
}

fn part_key(e: &[Key], i: usize, k: u8) -> Result<FullKey, ScriptError> {
    let n = u32::try_from(i + 1).map_err(|_| malformed("parts"))?;
    Ok(join(e, &[&[PARTS], &knum(n)?, &[k]]))
}

/// Cut when it is long, as the layout's own list: FileMaker Pro 26.0.1 reads
/// 1 000 bytes of one stored whole, and does not show the other objects.
fn write_part_list(m: &mut Items, e: &[Key], i: usize, ids: &[u32]) -> Result<(), ScriptError> {
    scripts::write_cut(m, &part_key(e, i, OBJECTS)?, &encode_id_list(ids)?)
}

/// LAY-06 §2.3: rewrites key `15` (keys from 1, without gaps). `ranked`
/// (an order set by hand, X09) also rewrites every object's
/// `05/<id>/07` to its new position; otherwise (LAY-02 v1.11, X17) the
/// `07` values are left as they are, gaps included.
fn write_tab_order(
    m: &mut Items,
    e: &[Key],
    objs: &LayoutObjects,
    order: &[u32],
    ranked: bool,
) -> Result<(), ScriptError> {
    remove_under(m, &join(e, &[&[TAB_ORDER]]));
    if ranked {
        for o in &objs.objects {
            m.remove(&ItemKey::value(join(
                e,
                &[&[PER_OBJECT], &knum(o.id)?, &[TAB_RANK]],
            )));
        }
    }
    for (pos, &id) in (1u16..).zip(order) {
        put_tab_entry(m, e, pos, id, ranked)?;
    }
    Ok(())
}

/// v1.11 §2.10 (X15–X17): the objects with a hand-set position
/// (`05/<id>/07`) in their `07` order, then the others by absolute (top,
/// left).
fn merged_tab_order(objs: &LayoutObjects) -> Vec<u32> {
    let rank = |i: u32| objs.get(i).and_then(|o| o.tab_rank);
    let (mut order, mut free): (Vec<u32>, Vec<u32>) =
        objs.tab_order.iter().partition(|&&i| rank(i).is_some());
    order.sort_by_key(|&i| rank(i));
    let at = places(objs, &free);
    let at = |i: &u32| at.get(i).copied().unwrap_or_default();
    free.sort_by(|a, b| {
        at(a)
            .partial_cmp(&at(b))
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    order.append(&mut free);
    order
}

/// v1.11 §2.10: the [`FORMAT_LEN`]-byte `0D` FileMaker writes on a new
/// field (X04's fields `05`, `07` and `2B`), as hex.
const NEW_FIELD_FORMAT: &str = "000c0100000020ac00000000000000000000202f002cdd0000000002004f0075006900000000000000000000004e006f006e0000000000000000000000000101002f030106080000000000000000000000000000000000200000000000000000000000000000002000000000000000000000000000000020000000000000000000000000000000000000000000000000000000000000009f00000100003a00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000500";

/// v1.9–v1.11 §2.10: an object's `05/<id>/0D` when new: `00 0C` for a
/// text, [`NEW_FIELD_FORMAT`] for a field, nothing for the other kinds.
pub(crate) fn new_format(kind: u64) -> Option<Vec<u8>> {
    match kind {
        OBJ_TEXT => Some(vec![0x00, 0x0C]),
        OBJ_FIELD => (0..NEW_FIELD_FORMAT.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&NEW_FIELD_FORMAT[i..i + 2], 16).ok())
            .collect(),
        _ => None,
    }
}

/// Field 3 `flags` with [`IN_PORTAL`] as an object in a portal, or not in
/// one, has it.
fn portal_flag(flags: u64, inside: bool) -> u64 {
    flags & !IN_PORTAL | if inside { IN_PORTAL } else { 0 }
}

/// Adds `obj` to the layout at `e` (v1.9 §2.10); returns its id.
fn add_in(
    m: &mut Items,
    e: &[Key],
    obj: NewObject,
    place: Place,
    floor: u32,
) -> Result<u32, ScriptError> {
    let mut record = obj.record;
    let portal = match place {
        Place::Portal(p) => Some(p),
        _ => None,
    };
    let inside = portal.is_some() || matches!(place, Place::Container(_));
    let mut objs = objects_of(m, e)?;
    let last = objs
        .objects
        .iter()
        .map(|o| o.id)
        .chain(objs.last_id)
        .max()
        .unwrap_or(0);
    let used = |i: u32| objs.objects.iter().any(|o| o.id == i);
    let new = obj
        .id
        .filter(|&i| i > floor && !used(i))
        .unwrap_or_else(|| {
            // APP-13 v1.4 §2.6.2: not the id of a deleted label.
            let mut i = last + 1;
            while objs.objects.iter().any(|o| o.label_key() == Some(i)) {
                i += 1;
            }
            i
        });
    record.set(2, Value::Int(u64::from(new)));
    let f = record.int(3).unwrap_or(OBJ_FLAGS);
    record.set(3, Value::Int(portal_flag(f, portal.is_some())));
    let probe = object_of(&record.encode(), m, e)?;
    // 2. The object block. LAY-01 v1.5: an object inside a container is
    // not in the stacking order. Then the record, the container's field 6.
    let b = &mut objs.block.0;
    if !inside {
        let at = b.iter().rposition(|f| f.0 == 1).map_or(0, |i| i + 1);
        b.insert(at, (1, Value::Int(u64::from(new))));
    }
    b.push((2, Value::Bytes(record.encode())));
    if let Some(p) = portal {
        let slot = record_slot(&mut objs.block, p).ok_or(TableError::NotFound(p))?;
        let mut pr = Block::decode(slot).ok_or(malformed("object record"))?;
        let at = pr.0.iter().rposition(|f| f.0 <= 6).map_or(0, |i| i + 1);
        pr.0.insert(at, (6, Value::Int(u64::from(new))));
        *slot = pr.encode();
    }
    if let Place::Container(c) = place {
        let slot = record_slot(&mut objs.block, c).ok_or(TableError::NotFound(c))?;
        let mut cr = Block::decode(slot).ok_or(malformed("object record"))?;
        // After the last field up to 6, so repeats stay together.
        let at = cr.0.iter().rposition(|f| f.0 <= 6).map_or(0, |i| i + 1);
        cr.0.insert(at, (6, Value::Int(u64::from(new))));
        *slot = cr.encode();
    }
    write_object_bytes(m, e, &objs.block.encode())?;
    // 1, 3. `05/00` = the highest id ever given (objects may come out of
    // order: FileMaker's Recover resets a layout whose `05/00` is lower);
    // the object's node.
    let po = join(e, &[&[PER_OBJECT]]);
    marker(m, &po);
    m.insert(ItemKey::value(join(&po, &[&[0]])), idv(new.max(last))?);
    let on = join(&po, &[&knum(new)?]);
    marker(m, &on);
    if let Some(s) = &obj.styled {
        put_text(m, &join(&on, &[&[TEXT]]), &s.text, Some(s))?;
    } else if let Some(t) = &obj.text {
        put_text(m, &join(&on, &[&[TEXT]]), t, None)?;
    }
    if let Some(f) = new_format(probe.kind) {
        m.insert(ItemKey::value(join(&on, &[&[FORMAT]])), f);
    }
    m.insert(ItemKey::value(join(&on, &[&[UID]])), new_uid());
    if let Some(n) = obj.name.as_deref().filter(|n| !n.is_empty()) {
        set_text(m, &join(&on, &[&[OBJECT_NAME]]), n)?;
        insert_empty(m, join(&on, &[&[CONDITIONS], &[0x04]]), vec![0, 0]);
        // 6. The name index.
        name_entry(m, e, n, new, true)?;
    }
    if let Some(c) = &obj.step_calc {
        let part = obj.step_part.to_be_bytes();
        put_calc(m, &join(&on, &[&[STEP_CALC], &part, &[0x05]]), c)?;
    }
    if let Some(c) = &obj.filter {
        put_calc(m, &join(&on, &[&[FILTER]]), c)?;
    }
    if let Some(c) = &obj.acc_title {
        put_calc(m, &join(&on, &[&[ACC_TITLE]]), c)?;
    }
    if let Some(c) = &obj.acc_help {
        put_calc(m, &join(&on, &[&[ACC_HELP]]), c)?;
    }
    if let Some(c) = &obj.placeholder {
        put_calc(m, &join(&on, &[&[PLACEHOLDER]]), c)?;
    }
    if let Some(c) = &obj.entry_calc {
        put_calc(m, &join(&on, &[&[ENTRY_CALC]]), c)?;
    }
    if let Some(c) = &obj.label {
        put_calc(m, &join(&on, &[&[LABEL]]), c)?;
    }
    if let Some(c) = &obj.address {
        put_calc(m, &join(&on, &[&[0, 0], &[0x05]]), c)?;
    }
    let mut uses = obj.uses.clone();
    if let Some(order) = &obj.sort {
        let n = u32::try_from(order.len()).map_err(|_| malformed("sort"))?;
        let mut v = n.to_be_bytes().to_vec();
        for s in order {
            s.encode(&mut v).ok_or(malformed("sort"))?;
            uses.push(FieldRef {
                occurrence: s.occ,
                field: s.field,
            });
        }
        m.insert(ItemKey::value(join(&on, &[&[SORT]])), v);
    }
    // 4. The part list; the last part grows to hold the object (Y07).
    if !inside {
        let mut parts = parts_of(m, e)?.unwrap_or_default();
        let i = match place {
            Place::Part(n) => usize::try_from(n).ok().and_then(|n| n.checked_sub(1)),
            _ => part_at(&parts, probe.bounds.map_or(0.0, |b| b.top)),
        };
        if let Some(i) = i.filter(|&i| i < parts.len()) {
            parts[i].objects.push(new);
            write_part_list(m, e, i, &parts[i].objects)?;
        }
        if let (Some(b), Some(n)) = (probe.bounds, parts.len().checked_sub(1)) {
            let last = &mut parts[n];
            let top = last.top().unwrap_or(0.0);
            if b.bottom > top + last.height().unwrap_or(0.0) {
                last.block.set(5, Value::Float(b.bottom - top));
                m.insert(ItemKey::value(part_key(e, n, PROPS)?), last.block.encode());
            }
        }
    }
    // 3, 5. The field index, the tab order and `0A`.
    let fi = join(e, &[&[FIELD_INDEX]]);
    if let Some(f) = probe.field {
        let path = join(
            &fi,
            &[
                &knum(f.field.occurrence)?,
                &knum(f.field.field)?,
                &knum(new)?,
            ],
        );
        insert_empty(m, path, vec![]);
    }
    // v1.10–v1.11 (X15–X16): a field or a button bar is appended to `15`,
    // without a hand-set position (`07`); 🔸 web viewers and slide
    // controls likewise (« expected the same »).
    if probe.field.is_some()
        || matches!(
            probe.kind,
            OBJ_BUTTON_BAR | OBJ_WEB_VIEWER | OBJ_SLIDE_CONTROL
        )
    {
        let pos = u16::try_from(objs.tab_order.len() + 1).map_err(|_| malformed("tab order"))?;
        put_tab_entry(m, e, pos, new, false)?;
    }
    respatial(m, e, &[new])?;
    if let Some(p) = probe.portal {
        let path = join(&fi, &[&knum(p.occurrence)?, &[0], &knum(new)?]);
        insert_empty(m, path, vec![0x09]);
    }
    for f in uses {
        let path = join(&fi, &[&knum(f.occurrence)?, &knum(f.field)?, &knum(new)?]);
        insert_empty(m, path, vec![0x09]);
    }
    Ok(new)
}

/// Sets the bounds of `id` (a move, a resize or both, v1.9 §2.10): field
/// 4; when its top or left changes, its `0A` key, its part list
/// (LAY-01 v1.5, Y06) and, when it is in the tab order, the tab order
/// merged ([`merged_tab_order`], X05, X09–X10).
fn bounds_in(m: &mut Items, e: &[Key], id: u32, b: Bounds) -> Result<(), ScriptError> {
    let mut objs = objects_of(m, e)?;
    let o = objs.get(id).ok_or(TableError::NotFound(id))?.clone();
    let slot = record_slot(&mut objs.block, id).ok_or(TableError::NotFound(id))?;
    let mut r = Block::decode(slot).ok_or(malformed("object record"))?;
    set_bounds(&mut r, b);
    *slot = r.encode();
    write_object_bytes(m, e, &objs.block.encode())?;
    if o.bounds
        .is_some_and(|old| (old.top, old.left) == (b.top, b.left))
    {
        return Ok(());
    }
    let moved = with_children(&objs, id);
    respatial(m, e, &moved)?;
    if let Some(mut parts) = parts_of(m, e)?
        && let Some(from) = parts.iter().position(|p| p.objects.contains(&id))
        && let Some(to) = part_at(&parts, b.top).filter(|&to| to != from)
    {
        parts[from].objects.retain(|&x| x != id);
        parts[to].objects.push(id);
        write_part_list(m, e, from, &parts[from].objects)?;
        write_part_list(m, e, to, &parts[to].objects)?;
    }
    sort_tab_order(m, e, &moved)
}

/// Deletes `ids` and what their field 6 holds (panels, segments, a
/// portal's first object), recursively (v1.9 §2.10, X06): stacking
/// order, records and containers' field 6, part lists, `05/<id>`, the
/// field index, `0A`, `08`, the tab order closed up. `05/00` is kept.
fn delete_in(m: &mut Items, e: &[Key], ids: &[u32]) -> Result<(), ScriptError> {
    let mut objs = objects_of(m, e)?;
    let mut gone: BTreeSet<u32> = BTreeSet::new();
    let mut todo: Vec<u32> = ids.to_vec();
    while let Some(id) = todo.pop() {
        let o = objs.get(id).ok_or(TableError::NotFound(id))?;
        if gone.insert(id) {
            todo.extend(o.record.all(6).filter_map(|v| match v {
                Value::Int(c) => u32::try_from(*c).ok().filter(|c| objs.get(*c).is_some()),
                _ => None,
            }));
        }
    }
    let is_gone = |v: &Value| matches!(v, Value::Int(i) if u32::try_from(*i).is_ok_and(|i| gone.contains(&i)));
    let mut kept = Vec::with_capacity(objs.block.0.len());
    for (n, v) in std::mem::take(&mut objs.block.0) {
        match (n, &v) {
            (1, _) if is_gone(&v) => {}
            (2, Value::Bytes(r)) => {
                let mut rb = Block::decode(r).ok_or(malformed("object record"))?;
                let id = rb.int(2).and_then(|i| u32::try_from(i).ok());
                if id.is_some_and(|i| gone.contains(&i)) {
                    continue;
                }
                if rb.0.iter().any(|(k, x)| *k == 6 && is_gone(x)) {
                    rb.0.retain(|(k, x)| !(*k == 6 && is_gone(x)));
                    kept.push((2, Value::Bytes(rb.encode())));
                } else {
                    kept.push((n, v));
                }
            }
            _ => kept.push((n, v)),
        }
    }
    objs.block.0 = kept;
    write_object_bytes(m, e, &objs.block.encode())?;
    if let Some(parts) = parts_of(m, e)? {
        for (i, p) in parts.iter().enumerate() {
            if p.objects.iter().any(|x| gone.contains(x)) {
                let left: Vec<u32> = p
                    .objects
                    .iter()
                    .copied()
                    .filter(|x| !gone.contains(x))
                    .collect();
                write_part_list(m, e, i, &left)?;
            }
        }
    }
    for &id in &gone {
        if let Some(n) = objs.get(id).and_then(|o| o.name.clone()) {
            name_entry(m, e, &n, id, false)?;
        }
        remove_under(m, &join(e, &[&[PER_OBJECT], &knum(id)?]));
    }
    let fi = join(e, &[&[FIELD_INDEX]]);
    let keys: Vec<Key> = gone.iter().map(|&i| knum(i)).collect::<Result<_, _>>()?;
    let hit: Vec<ItemKey> = crate::tables::under(m, &fi)
        .filter(|(k, _)| k.full.len() == fi.len() + 3 && keys.contains(&k.full[fi.len() + 2]))
        .map(|(k, _)| k.clone())
        .collect();
    for k in hit {
        m.remove(&k);
    }
    prune(m, &fi);
    drop_spatial(m, e, &gone)?;
    if objs.tab_order.iter().any(|x| gone.contains(x)) {
        let order: Vec<u32> = objs
            .tab_order
            .iter()
            .copied()
            .filter(|x| !gone.contains(x))
            .collect();
        write_tab_order(m, e, &objs, &order, false)?;
    }
    Ok(())
}

/// LAY-14 §2.3, *Ajouter au groupe* / *Supprimer du groupe*, and a drag
/// into or out of a portal, panel or popover (LAY-02 §2.6, §2.8): `id`,
/// now at `bounds` (relative to `parent`), leaves its container's field 6
/// (or the stacking order and its part list) and joins `parent`'s field 6,
/// or the stacking order just before its old container and the part
/// holding its top. [`IN_PORTAL`] follows; when its place on the layout
/// changes, the tab order does as in [`bounds_in`].
fn reparent_in(
    m: &mut Items,
    e: &[Key],
    id: u32,
    parent: Option<u32>,
    bounds: Bounds,
) -> Result<(), ScriptError> {
    let mut objs = objects_of(m, e)?;
    objs.get(id).ok_or(TableError::NotFound(id))?;
    let old = holder_map(&objs).get(&id).copied();
    if old == parent && (parent.is_some() || objs.stacking.contains(&id)) {
        return bounds_in(m, e, id, bounds);
    }
    let place = |objs: &LayoutObjects| places(objs, &[id]).get(&id).copied();
    let was = place(&objs);
    let is_portal = |p: u32| objs.get(p).is_some_and(|p| p.kind == OBJ_PORTAL);
    let portal = parent.is_some_and(is_portal);
    let left = holders(&holder_map(&objs), id).into_iter().any(is_portal);
    let slot = record_slot(&mut objs.block, id).ok_or(TableError::NotFound(id))?;
    let mut r = Block::decode(slot).ok_or(malformed("object record"))?;
    set_bounds(&mut r, bounds);
    let f = r.int(3).unwrap_or(OBJ_FLAGS);
    if portal || left {
        // Else as it is: LAY-D2 R16 has the bit outside portals too.
        r.set(3, Value::Int(portal_flag(f, portal)));
    }
    *slot = r.encode();
    let is_id = |v: &Value| matches!(v, Value::Int(i) if *i == u64::from(id));
    let b = &mut objs.block;
    b.0.retain(|(n, v)| !(*n == 1 && is_id(v)));
    if let Some(o) = old {
        let slot = record_slot(b, o).ok_or(TableError::NotFound(o))?;
        let mut r = Block::decode(slot).ok_or(malformed("object record"))?;
        r.0.retain(|(n, v)| !(*n == 6 && is_id(v)));
        *slot = r.encode();
    }
    match parent {
        Some(c) => {
            let slot = record_slot(b, c).ok_or(TableError::NotFound(c))?;
            let mut r = Block::decode(slot).ok_or(malformed("object record"))?;
            let at = r.0.iter().rposition(|f| f.0 <= 6).map_or(0, |i| i + 1);
            r.0.insert(at, (6, Value::Int(u64::from(id))));
            *slot = r.encode();
        }
        None => {
            let before = old.and_then(|o| {
                b.0.iter()
                    .position(|(n, v)| *n == 1 && matches!(v, Value::Int(i) if *i == u64::from(o)))
            });
            let at =
                before.unwrap_or_else(|| b.0.iter().rposition(|f| f.0 == 1).map_or(0, |i| i + 1));
            b.0.insert(at, (1, Value::Int(u64::from(id))));
        }
    }
    write_object_bytes(m, e, &objs.block.encode())?;
    if let Some(mut parts) = parts_of(m, e)? {
        for (i, p) in parts.iter_mut().enumerate() {
            if p.objects.contains(&id) {
                p.objects.retain(|&x| x != id);
                write_part_list(m, e, i, &p.objects)?;
            }
        }
        if parent.is_none() {
            let objs = objects_of(m, e)?;
            let top = objs.absolute_bounds(id).map_or(0.0, |b| b.top);
            if let Some(i) = part_at(&parts, top) {
                parts[i].objects.push(id);
                write_part_list(m, e, i, &parts[i].objects)?;
            }
        }
    }
    let objs = objects_of(m, e)?;
    let moved = with_children(&objs, id);
    respatial(m, e, &moved)?;
    // The same place, but for the arithmetic of relative bounds.
    let near = |a: (f64, f64), b: (f64, f64)| (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01;
    let still = matches!((was, place(&objs)), (Some(a), Some(b)) if near(a, b));
    if still {
        return Ok(());
    }
    sort_tab_order(m, e, &moved)
}

/// LAY-02 §2.10 (X05, X09–X10): the tab order merged again
/// ([`merged_tab_order`]) after `moved` moved, when it holds one of them or
/// what one holds (a portal's fields).
fn sort_tab_order(m: &mut Items, e: &[Key], moved: &[u32]) -> Result<(), ScriptError> {
    let objs = objects_of(m, e)?;
    let map = holder_map(&objs);
    let with = |i: &u32| moved.contains(i) || holders(&map, *i).iter().any(|p| moved.contains(p));
    if !objs.tab_order.iter().any(with) {
        return Ok(());
    }
    let order = merged_tab_order(&objs);
    if order != objs.tab_order {
        write_tab_order(m, e, &objs, &order, false)?;
    }
    Ok(())
}

/// Field 4 of record `r` = `b`.
fn set_bounds(r: &mut Block, b: Bounds) {
    let mut f = r.block(4).unwrap_or_default();
    for (n, v) in [(1, b.top), (2, b.left), (3, b.bottom), (4, b.right)] {
        f.set(n, Value::Float(v));
    }
    r.set(4, nested(&f));
}

/// §2.1, §2.6: the field index after object `id` shows another field, or
/// a portal another occurrence (`shown`: a field 0 is a portal's): its old
/// entry goes. The fields of `uses` (a portal's sort and filter) are added.
/// 🔸 Those they no longer use stay, as each may still name them.
fn uses_in(
    m: &mut Items,
    e: &[Key],
    id: u32,
    shown: Option<FieldRef>,
    uses: &[FieldRef],
) -> Result<(), ScriptError> {
    let objs = objects_of(m, e)?;
    objs.get(id).ok_or(TableError::NotFound(id))?;
    let fi = join(e, &[&[FIELD_INDEX]]);
    let key = |f: &FieldRef| -> Result<FullKey, ScriptError> {
        let field = if f.field == 0 {
            vec![0]
        } else {
            knum(f.field)?
        };
        Ok(join(&fi, &[&knum(f.occurrence)?, &field, &knum(id)?]))
    };
    if let Some(shown) = shown {
        for x in objs.field_index.iter().filter(|x| x.object == id) {
            if x.field == 0 || x.value.is_empty() {
                m.remove(&ItemKey::value(key(&FieldRef {
                    occurrence: x.occurrence,
                    field: x.field,
                })?));
            }
        }
        prune(m, &fi);
        let v = if shown.field == 0 { vec![0x09] } else { vec![] };
        insert_empty(m, key(&shown)?, v);
    }
    for f in uses {
        let at = key(f)?;
        if get(m, at.clone()).is_none() {
            insert_empty(m, at, vec![0x09]);
        }
    }
    Ok(())
}

/// One change of [`edit_objects`].
#[derive(Debug, Clone, PartialEq)]
pub enum ObjectEdit {
    /// [`add_object`].
    Add(Box<NewObject>, Place),
    /// [`set_object_bounds`].
    Bounds(u32, Bounds),
    /// [`delete_objects`].
    Delete(Vec<u32>),
    /// LAY-14 §2.3, LAY-02 §2.6, §2.8: an existing object into a container
    /// (`Some`: a group, a portal, a panel, a popover) or back to the top
    /// level (`None`), at these bounds, relative to it.
    Reparent(u32, Option<u32>, Bounds),
    /// §2.1: the field index of an object that shows another field, or of a
    /// portal that shows another occurrence (its field 0), and the fields
    /// its sort and filter use.
    Uses(u32, Option<FieldRef>, Vec<FieldRef>),
}

/// Applies `edits` in order to layout `id` in one write; returns the ids
/// of the objects added, in order.
pub fn edit_objects(
    file: &mut Vec<u8>,
    id: u32,
    edits: Vec<ObjectEdit>,
    who: Author<'_>,
    storage: Storage,
) -> Result<Vec<u32>, ScriptError> {
    let mut added = vec![];
    edit_layout(file, id, who, storage, |m, e| {
        // 🔸 [`NewObject::id`] is kept above the last id before this edit.
        let o = objects_of(m, e)?;
        let floor = o
            .objects
            .iter()
            .map(|o| o.id)
            .chain(o.last_id)
            .max()
            .unwrap_or(0);
        for x in edits {
            match x {
                ObjectEdit::Add(o, p) => added.push(add_in(m, e, *o, p, floor)?),
                ObjectEdit::Bounds(o, b) => bounds_in(m, e, o, b)?,
                ObjectEdit::Delete(ids) => delete_in(m, e, &ids)?,
                ObjectEdit::Reparent(o, p, b) => reparent_in(m, e, o, p, b)?,
                ObjectEdit::Uses(o, shown, uses) => uses_in(m, e, o, shown, &uses)?,
            }
        }
        Ok(())
    })?;
    Ok(added)
}

/// Adds `obj` to layout `id`; returns the new object id (v1.9 §2.10,
/// module notes).
pub fn add_object(
    file: &mut Vec<u8>,
    id: u32,
    obj: impl Into<NewObject>,
    place: Place,
    who: Author<'_>,
    storage: Storage,
) -> Result<u32, ScriptError> {
    let edit = ObjectEdit::Add(Box::new(obj.into()), place);
    let v = edit_objects(file, id, vec![edit], who, storage)?;
    v.first().copied().ok_or(malformed("object"))
}

/// Moves or resizes `object` of layout `layout` to `b`
/// ([`ObjectEdit::Bounds`]).
pub fn set_object_bounds(
    file: &mut Vec<u8>,
    layout: u32,
    object: u32,
    b: Bounds,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    let edit = ObjectEdit::Bounds(object, b);
    edit_objects(file, layout, vec![edit], who, storage).map(|_| ())
}

/// Deletes `objects` of layout `layout` and their contents
/// ([`ObjectEdit::Delete`]).
pub fn delete_objects(
    file: &mut Vec<u8>,
    layout: u32,
    objects: &[u32],
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    let edit = ObjectEdit::Delete(objects.to_vec());
    edit_objects(file, layout, vec![edit], who, storage).map(|_| ())
}

// ---------------------------------------------------------------- styled text

/// v1.9 §2.4: [`CharStyle::mask`] with every attribute set.
pub const STYLE_ALL: u16 = 0x7FB7;

/// v1.9 §2.4: one 21-byte style record of a styled text: `00000001`,
/// `0000000D` (🔸 both), mask, font, face, size, RGBA, `00`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharStyle(pub [u8; 21]);

impl CharStyle {
    pub fn new(mask: u16, font: u16, face: u16, size: u16, rgba: [u8; 4]) -> Self {
        let mut r = [0u8; 21];
        r[3] = 1;
        r[7] = 0x0D;
        for (i, w) in [mask, font, face, size].into_iter().enumerate() {
            r[8 + 2 * i..10 + 2 * i].copy_from_slice(&w.to_be_bytes());
        }
        r[16..20].copy_from_slice(&rgba);
        Self(r)
    }
    fn word(&self, i: usize) -> u16 {
        u16::from_be_bytes([self.0[i], self.0[i + 1]])
    }
    /// The attribute mask: 0 = the object's own style applies.
    pub fn mask(&self) -> u16 {
        self.word(8)
    }
    /// The font number (0 = the object's; 🔸 the font table).
    pub fn font(&self) -> u16 {
        self.word(10)
    }
    /// The face bits ([`crate::styled::face`]), stored as given (X13, X14).
    pub fn face(&self) -> u16 {
        self.word(12)
    }
    /// The size in points.
    pub fn size(&self) -> u16 {
        self.word(14)
    }
    /// The colour, RGBA.
    pub fn rgba(&self) -> [u8; 4] {
        [self.0[16], self.0[17], self.0[18], self.0[19]]
    }
}

/// v1.9 §2.4: a text with character styles: runs `(first character,
/// style index)` into `styles`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StyledText {
    pub text: String,
    pub runs: Vec<(u32, u32)>,
    pub styles: Vec<CharStyle>,
}

/// The node key of the runs (`FF`, value `01`).
const RUNS: u8 = 0xFF;

impl StyledText {
    /// The `FF/01` value: R, R pairs, S, S records, big-endian.
    pub fn encode_runs(&self) -> Vec<u8> {
        let mut v = (self.runs.len() as u32).to_be_bytes().to_vec();
        for &(c, s) in &self.runs {
            v.extend(c.to_be_bytes());
            v.extend(s.to_be_bytes());
        }
        v.extend((self.styles.len() as u32).to_be_bytes());
        for s in &self.styles {
            v.extend(s.0);
        }
        v
    }

    /// The runs of `st` (LAY-04 v1.7 §2.12); `None` when none sets
    /// anything.
    pub fn of(st: &crate::styled::Styled) -> Option<StyledText> {
        let set = st.chars.iter().any(|r| r.1.mask() != 0);
        let runs: Vec<_> = st.chars.iter().map(|(c, s)| (*c, s.0)).collect();
        set.then(|| Self::decode(&st.text, &crate::styled::encode_runs(&runs)))?
    }

    /// The text with one style per run.
    pub fn to_styled(&self) -> crate::styled::Styled {
        use crate::styled::{CharStyle, Styled};
        let style = |i: u32| self.styles.get(i as usize);
        let run = |&(c, i): &(u32, u32)| {
            let s = style(i)?;
            Some((
                c,
                CharStyle::new(s.mask(), s.font(), s.face(), s.size(), s.rgba()),
            ))
        };
        Styled {
            text: self.text.clone(),
            chars: self.runs.iter().filter_map(run).collect(),
            paras: vec![],
        }
    }

    /// `text` with the runs and styles of an `FF/01` value.
    pub fn decode(text: &str, v: &[u8]) -> Option<StyledText> {
        let mut r = v;
        let mut word = || -> Option<u32> {
            let (w, rest) = r.split_first_chunk::<4>()?;
            r = rest;
            Some(u32::from_be_bytes(*w))
        };
        let n = word()?;
        let runs = (0..n)
            .map(|_| Some((word()?, word()?)))
            .collect::<Option<Vec<_>>>()?;
        let s = word()?;
        let mut styles = vec![];
        for _ in 0..s {
            let (x, rest) = r.split_first_chunk::<21>()?;
            styles.push(CharStyle(*x));
            r = rest;
        }
        r.is_empty().then(|| StyledText {
            text: text.to_string(),
            runs,
            styles,
        })
    }
}

/// v1.9 §2.4: the styled text node at `at` (a 12-byte header whose last
/// word has bit `01`; 🔸 words 6 and 7 read the same), else `None`.
fn styled_at(m: &Items, at: &[Key]) -> Option<StyledText> {
    let h = get(m, join(at, &[&[0]]))?;
    let (len, flags) = match **h {
        [a, b, c, d, _, _, _, _, w, x, y, z] => (
            u32::from_be_bytes([a, b, c, d]) as usize,
            u32::from_be_bytes([w, x, y, z]),
        ),
        _ => return None,
    };
    if flags & 1 == 0 {
        return None;
    }
    let mut data = vec![];
    for n in 1.. {
        let k = crate::stream::slice_key(n).ok()?;
        match get(m, join(at, &[&k])) {
            Some(v) if data.len() < len => data.extend_from_slice(v),
            _ => break,
        }
    }
    (data.len() == len).then_some(())?;
    let text = crate::text::decode_text(&data).ok()?;
    let runs = scripts::read_cut(m, &join(at, &[&[RUNS], &[0x01]])).ok()??;
    StyledText::decode(&text, &runs)
}

/// v1.9 §2.4: an object's text at `at`. Plain, it is the value itself
/// when its bytes are its characters (up to 1 000, STO-04); otherwise, or
/// with `styled` runs, a node: the 12-byte header (bytes, characters,
/// last word 4, or 5 with runs), the text in 1 000-byte pieces from `01`,
/// and `FF/01` the runs, cut too when they are long. The empty plain text
/// removes it.
fn put_text(
    m: &mut Items,
    at: &[Key],
    text: &str,
    styled: Option<&StyledText>,
) -> Result<(), ScriptError> {
    let b = crate::text::encode_text(text);
    let n = crate::text::char_count(text);
    if styled.is_none() && b.len() == n && b.len() <= crate::stream::SLICE_LEN {
        return Ok(set_text(m, at, text)?);
    }
    remove_under(m, at);
    let len = u32::try_from(b.len()).map_err(|_| malformed("text"))?;
    let chars = u32::try_from(n).map_err(|_| malformed("text"))?;
    let flags: u32 = if styled.is_some() { 5 } else { 4 };
    marker(m, at);
    let h = [len.to_be_bytes(), chars.to_be_bytes(), flags.to_be_bytes()].concat();
    m.insert(ItemKey::value(join(at, &[&[0]])), h);
    for (i, c) in b.chunks(crate::stream::SLICE_LEN).enumerate() {
        let k = crate::stream::slice_key(i + 1).map_err(|_| malformed("text"))?;
        m.insert(ItemKey::value(join(at, &[&k])), c.to_vec());
    }
    if let Some(s) = styled {
        let runs = join(at, &[&[RUNS]]);
        marker(m, &runs);
        scripts::write_cut(m, &join(&runs, &[&[0x01]]), &s.encode_runs())?;
    }
    Ok(())
}

/// Replaces the text of `object` (`05/<id>/01`): `text`, or the styled
/// text `styled` (v1.9 §2.4, then `text` is not used).
pub fn set_object_text(
    file: &mut Vec<u8>,
    layout: u32,
    object: u32,
    text: &str,
    styled: Option<&StyledText>,
    who: Author<'_>,
    storage: Storage,
) -> Result<(), ScriptError> {
    edit_layout(file, layout, who, storage, |m, e| {
        let at = join(&object_node(m, e, object)?, &[&[TEXT]]);
        put_text(m, &at, styled.map_or(text, |s| &s.text), styled)
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// LAY-02 §2.6 and LAY-D2 R16: bit 20000 is set in a portal, cleared by
    /// leaving one, and otherwise (a header's field, grouped) kept.
    #[test]
    fn the_portal_bit_outside_portals_is_kept() {
        let mut f = include_bytes!("../../fmp12/assets/blank.fmp12").to_vec();
        let all = read_layouts(&f).unwrap();
        let l = *all.iter().find(|l| l.1.parts.is_some()).unwrap().0;
        let (who, storage) = (
            Author {
                user: "u",
                account: "a",
            },
            Storage::default(),
        );
        let b = Bounds {
            top: 5.0,
            left: 5.0,
            bottom: 25.0,
            right: 95.0,
        };
        let add = |record: Block| {
            let o = NewObject {
                record,
                ..NewObject::default()
            };
            ObjectEdit::Add(Box::new(o), Place::Auto)
        };
        let new = vec![
            add(text_record(b)),
            add(shape_record(b, 8)),
            add(portal_record(b, 1, 1, 1.0, 0)),
        ];
        let ids = edit_objects(&mut f, l, new, who, storage).unwrap();
        let (text, group, portal) = (ids[0], ids[1], ids[2]);
        let bit = |f: &[u8]| read_objects(f, l).unwrap().get(text).unwrap().in_portal();
        edit_layout(&mut f, l, who, storage, |m, e| {
            set_flag_bits(m, e, text, IN_PORTAL, IN_PORTAL)
        })
        .unwrap();
        for (parent, want) in [
            (Some(group), true),
            (None, true),
            (Some(portal), true),
            (None, false),
        ] {
            let to = vec![ObjectEdit::Reparent(text, parent, b)];
            edit_objects(&mut f, l, to, who, storage).unwrap();
            assert_eq!(bit(&f), want, "{parent:?}");
        }
    }
}
