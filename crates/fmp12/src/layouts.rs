//! Layouts (`[4]`). Most layout data is protobuf ([`crate::pb`]):
//!
//! * `[4].[5].[L]` key 16 = name, key 2 = header message
//!   (2 = table occurrence, 3 = menu set, 8 = width, 11 = print columns,
//!   12 = margins), keys 240/241 = Layout Setup flags and options ([`setup`]);
//! * `[4].[5].[L].[3].[P]` key 2 = part message
//!   (1 = kind, 4 = top, 5 = height, 10 = style);
//! * object list message: key 7 of the layout node, or when longer than
//!   1000 bytes, split over keys 1…n of `[4].[5].[L].[7]` (key 0 = total
//!   length). Repeated field 2 = object
//!   (1 = kind, 2 = id, 3 = options, 4 = bounds, 5 = style, 8 = field);
//! * `[4].[5].[L]` key 11 = theme number (`01 n`), see [`crate::theme`];
//! * `[4].[5].[L].[5].[obj]` key 1 = static text of a text object,
//!   key 16 = object name.
//!
//! Writing: [`encode_objects`] and [`patch_part`] re-encode edited layouts
//! from the original messages (see [`crate::save::save_layouts`]).

use std::collections::BTreeMap;

use crate::pb::{Field, MsgBuf};
use crate::{Chunk, Error, File, int_path, pb::Msg};

/// Part kinds (field 1): `fmstore::layouts`' (LAY-01 v1.4 §2.6, title
/// header 0, title footer 8).
pub mod part {
    pub use fmstore::layouts::{
        PART_BODY as BODY, PART_BOTTOM_NAVIGATION as BOTTOM_NAVIGATION, PART_FOOTER as FOOTER,
        PART_HEADER as HEADER, PART_LEADING_SUMMARY as LEADING_GRAND_SUMMARY,
        PART_SUB_SUMMARY_ABOVE as LEADING_SUB_SUMMARY,
        PART_SUB_SUMMARY_BELOW as TRAILING_SUB_SUMMARY, PART_TITLE_FOOTER as TITLE_FOOTER,
        PART_TITLE_HEADER as TITLE_HEADER, PART_TOP_NAVIGATION as TOP_NAVIGATION,
        PART_TRAILING_SUMMARY as TRAILING_GRAND_SUMMARY,
    };
}

/// Autosizing anchors (LAY-06 §2.3): the top four bits of the object
/// options (field 3). Left and top are FileMaker's default.
pub mod anchor {
    pub use fmstore::layouts::{
        ANCHOR_BOTTOM as BOTTOM, ANCHOR_LEFT as LEFT, ANCHOR_RIGHT as RIGHT, ANCHOR_TOP as TOP,
        ANCHORS as ALL,
    };
}

/// Other object option bits, set one at a time in FileMaker's Layout mode
/// (Arrange › Lock, Inspector › Sliding & visibility) and read back.
pub const LOCKED: u64 = 0x2;
/// Sliding up based on all objects above.
pub const SLIDE_UP: u64 = 0x10;
pub const SLIDE_LEFT: u64 = 0x20;
pub const HIDE_WHEN_PRINTING: u64 = 0x200;
/// LAY-06 §2.3: the object has conditional formatting (`8A`) / a « Hide
/// object when » calculation (`8D`).
pub use fmstore::layouts::{HAS_CONDITIONS, HAS_HIDE};
/// The object has a tooltip (node `.[3]`), checked on the templates.
pub const HAS_TOOLTIP: u64 = 0x4000;
/// "Hide object when" applies in Find mode too (LAY-05 v1.3 §2.6).
pub use fmstore::layouts::HIDE_IN_FIND;
/// Sliding up: "resize enclosing part" too.
pub const RESIZE_PART: u64 = 0x40;
/// Sliding up based on the objects directly above only (with [`SLIDE_UP`]).
pub const SLIDE_DIRECTLY_ABOVE: u64 = 0x8000;

/// Object kinds (field 1, XML `kind`).
pub mod kind {
    pub const FIELD: u64 = 1;
    pub const TEXT: u64 = 2;
    pub const GRAPHIC: u64 = 3;
    pub const PORTAL: u64 = 9;
    pub const BUTTON: u64 = 10;
    pub const TAB_CONTROL: u64 = 11;
    pub const TAB_PANEL: u64 = 12;
    /// External object: web viewer (`WEBV`) or chart (`CHRT`), field 11.
    pub const EXTERNAL: u64 = 13;
    pub const POPOVER_BUTTON: u64 = 14;
    pub const POPOVER: u64 = 15;
    pub const SLIDE_CONTROL: u64 = 16;
    pub const SLIDE_PANEL: u64 = 17;
    pub const BUTTON_BAR: u64 = 18;
}

/// Type id of a web viewer in object field 11.1 (`WEBV`).
pub const WEB_VIEWER: u64 = 0x5745_4256;
/// Type id of a chart in object field 11.1 (`CHRT`).
pub const CHART: u64 = 0x4348_5254;

/// Portal options (field 15.3, LAY-02 §2.6 v1.6). New portals get
/// [`portal_flags::NEW`].
pub mod portal_flags {
    /// « Barre de défilement vertical ».
    pub const SCROLL_BAR: u64 = 0x01;
    /// « Autoriser la suppression des enregistrements de la table externe ».
    pub const ALLOW_DELETE: u64 = 0x04;
    /// « Trier les enregistrements de la table externe ».
    pub const SORT: u64 = 0x08;
    /// Inverted: set when « Réinitialiser la barre de défilement en
    /// quittant un enregistrement » is *not* checked.
    pub const NO_RESET: u64 = 0x10;
    /// « Filtrer les enregistrements de la table externe ».
    pub const FILTER: u64 = 0x80;
    /// « Afficher la barre de défilement : Pendant le défilement »; clear
    /// is « Systématiquement ».
    pub const WHEN_SCROLLING: u64 = 0x100;
    /// A new portal (APP-07 v1.1 §2.4, the setup's defaults): sort,
    /// filter, deletion, scroll bar and reset all off, so only the
    /// inverted [`NO_RESET`] is set (16). LAY-02 O10's 29 was the
    /// analyst's portal, not a default.
    pub const NEW: u64 = NO_RESET;
}

/// Portal row states (LAY-02 §2.6 v1.6): local properties of the
/// portal's `.self:normal` rule (style field 5.1.1.3), not field 15.
pub mod portal_rows {
    use crate::theme::{self, NORMAL, SELF, Value};

    /// `-fm-portal-alt-background`: `{610, 1}`, removed when « Utiliser
    /// l'état rangée alternée » is unchecked.
    const ALT: u32 = 610;
    /// `-fm-use-portal-current-row-style`: `{620, 0}`, added when
    /// « Utiliser l'état rangée active » is unchecked.
    const ACTIVE: u32 = 620;

    /// (alternate row, active row) of a portal's style.
    pub fn get(style_raw: &[u8]) -> (bool, bool) {
        let s = theme::ObjectStyle::parse(style_raw);
        let p = s.local.get(&(SELF, NORMAL));
        let v = |id| p.and_then(|p| p.get(&id));
        (
            matches!(v(ALT), Some(Value::Enum(1))),
            !matches!(v(ACTIVE), Some(Value::Enum(0))),
        )
    }

    /// `style_raw` with the two row states set; other entries keep their bytes.
    pub fn set(style_raw: &[u8], alt: bool, active: bool) -> Vec<u8> {
        let (a0, c0) = get(style_raw);
        let mut s = style_raw.to_vec();
        if a0 != alt {
            s = theme::with_local_prop(&s, SELF, NORMAL, ALT, alt.then_some(&Value::Enum(1)));
        }
        if c0 != active {
            let v = (!active).then_some(&Value::Enum(0));
            s = theme::with_local_prop(&s, SELF, NORMAL, ACTIVE, v);
        }
        s
    }
}

/// Web viewer option bits (object field 11.3, XML `<External><Options>`),
/// the checkboxes of FileMaker's Web Viewer Setup. Each was toggled in
/// FileMaker Pro 26's Web Viewer Setup on a copy of Contacts (`0x8003`) and
/// read back in its XML export: `0x8007`, `0x800F`, `0x804F`, `0x804E`,
/// `0x804C`, `0x806C`. A new web viewer has `0x800D`; `0x8000` is set on
/// every viewer seen and no checkbox changes it (meaning unknown).
pub mod web {
    pub const INTERACTION: u64 = 0x1;
    pub const FIND_MODE: u64 = 0x2;
    pub const PROGRESS_BAR: u64 = 0x4;
    pub const STATUS: u64 = 0x8;
    /// "Do not automatically encode URL": set when the checkbox is cleared.
    pub const NO_ENCODE_URL: u64 = 0x20;
    /// "Allow JavaScript to perform FileMaker scripts".
    pub const JAVASCRIPT: u64 = 0x40;
}

/// A button's icon (object field 16): `4` = its picture in the file-wide
/// store `[31].[5].[id]` (streams `FNAM`, `GLPH` = 1, `SVG `), `5` = size
/// in points, `6` = label position (XML `IconData type`/`size`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Icon {
    pub picture: u32,
    pub size: u32,
    /// [`icon_position`].
    pub position: u32,
}

/// Label position of a button icon (field 16.6, XML `IconData type`).
/// 0 and 1 are seen with and without an icon, 4 on the templates' icons
/// beside a label (on the left); ponytail: 2, 3 and 5 follow the order of
/// FileMaker's Button Setup (top, bottom, right) and were not seen.
pub mod icon_position {
    pub const LABEL_ONLY: u32 = 0;
    pub const ICON_ONLY: u32 = 1;
    pub const TOP: u32 = 2;
    pub const BOTTOM: u32 = 3;
    pub const LEFT: u32 = 4;
    pub const RIGHT: u32 = 5;
}

/// Popover option bits (object field 18.1, [`LayoutObject::flags`]).
pub mod popover {
    /// "Show title bar" cleared: FileMaker Pro 26 drew a popover with
    /// flags 2 without its title bar, and with it at 0 and 1.
    pub const NO_TITLE_BAR: u64 = 0x2;
}

/// Slide control option bits (object field 19.1, FileMaker Server's XML
/// `<SlideControl><Options>`). ponytail: assumed, not yet matched with
/// FileMaker Pro's Inspector (FORMAT.md §10 🔸).
pub mod slide {
    /// Swipe gestures off.
    pub const NO_SWIPE: u64 = 0x1;
    /// Navigation dots hidden.
    pub const NO_DOTS: u64 = 0x2;
    /// Panel changes not animated.
    pub const NO_ANIMATION: u64 = 0x4;
}

/// Field object option bits (object field 8.1, the clipboard XML's
/// `FieldObj flags`; the templates' edit boxes have `0x1200E0`). Each was
/// set in FileMaker's Inspector › Data and read back.
pub mod field_flags {
    /// LAY-02 v1.13 §2.11's bits, v1.15 §2.11.1's placeholder bits.
    pub use fmstore::layouts::{
        FO_BROWSE_SELECT, FO_BROWSE_VIEW, FO_DEFAULT, FO_FIND_SELECT, FO_FIND_VIEW,
        FO_HAS_PLACEHOLDER, FO_NEXT_ENTER, FO_NEXT_RETURN, FO_NEXT_TAB, FO_NO_SPELL,
        FO_PLACEHOLDER_NO_FIND, FO_SCROLL_BAR, FO_SELECT_ALL,
    };
    /// Drop-down list: "Include arrow icon to show and hide list"; drop-down
    /// calendar: "Include icon to show and hide calendar" (FileMaker 26 drew
    /// no icon once it was cleared on a template copy). Not `0x80000`, set
    /// with it on new objects (LAY-15 §2.1).
    pub const ARROW: u64 = 0x400;
    /// Edit box: "Auto-complete using previously entered values"; drop-down
    /// list: "Auto-complete using value list".
    pub const AUTO_COMPLETE: u64 = 0x800;
    /// Edit box: the "Concealed edit box" control style (FileMaker 26 drew
    /// bullets once it was set on a template copy's edit box).
    pub const CONCEALED: u64 = 0x200000;
    /// "Include field for Quick Find" unchecked (Inspector › Data › Behavior).
    pub const NO_QUICK_FIND: u64 = 0x8000;
    /// Checkbox set, radio button set, pop-up menu: "Allow entry of other
    /// values" (the "Other…" item, LAY-15 §2.1). FileMaker 26 on a copy of
    /// Contacts' Title: pop-up `0xA0421` → `0xA0420` cleared, checkbox set
    /// `0x20020` → `0x20021` set; a radio button set `0x1200E0` →
    /// `0x1200E1` set.
    pub const OTHER: u64 = 0x1;
    /// Pop-up menu, drop-down list: "Allow editing of value list" (Title
    /// `0xA0421` → `0xA0429`). FileMaker 26's Inspector does not offer it
    /// for checkbox and radio button sets.
    pub const EDIT_VALUES: u64 = 0x8;
}

/// A conditional format (LAY-05 §2.4, `8A/<index>`): a test, and the
/// effects it applies (key `0D`, read by [`fmstore::layouts::Effects`]).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Condition {
    /// 0 formula; value comparisons, see [`op`] (effects field 3).
    pub op: u64,
    /// Key `05` (token stream): the formula, or a value condition's
    /// operand (`Date(1;1;2021)`, `0`).
    pub calc: Option<Vec<u8>>,
    /// Keys `01` and `06`: the values as stored (a date as month/day/year,
    /// days for « x days »).
    pub value1: String,
    pub value2: String,
    /// Key `0D` as stored: mask, effects and operator.
    pub format: Vec<u8>,
}

/// Effects mask bits (LAY-05 v1.2 §2.5): the condition is on, its text
/// colour and its fill are applied.
pub use fmstore::layouts::{MASK_FILL, MASK_ON, MASK_TEXT_COLOR};

/// Value operators (LAY-05 §2.2, effects field 3): 0 formula, then the
/// « Value is » choices in the order of the Conditional Formatting dialog.
pub mod op {
    pub const FORMULA: u64 = 0;
    pub const BETWEEN: u64 = 1;
    pub const NOT_BETWEEN: u64 = 2;
    pub const EQUAL: u64 = 3;
    pub const NOT_EQUAL: u64 = 4;
    pub const GREATER: u64 = 5;
    pub const LESS: u64 = 6;
    pub const GREATER_EQUAL: u64 = 7;
    pub const LESS_EQUAL: u64 = 8;
    pub const CONTAINING: u64 = 9;
    pub const NOT_CONTAINING: u64 = 10;
    pub const BEGINNING: u64 = 11;
    pub const ENDING: u64 = 12;
    pub const EMPTY: u64 = 13;
    pub const BEFORE_TODAY: u64 = 14;
    pub const TODAY: u64 = 15;
    pub const AFTER_TODAY: u64 = 16;
    pub const MORE_DAYS_AFTER: u64 = 17;
    pub const MORE_DAYS_BEFORE: u64 = 18;
    pub const LESS_DAYS_AFTER: u64 = 19;
    pub const LESS_DAYS_BEFORE: u64 = 20;
}

impl Condition {
    /// The effects as an object style message (local rules in field 1,
    /// the LAY-05 property numbers).
    pub fn style(&self) -> Vec<u8> {
        Msg::parse(&self.format)
            .and_then(|m| m.bytes(2).map(<[u8]>::to_vec))
            .unwrap_or_default()
    }

    /// The effects block applying `style` (an object style message, see
    /// [`crate::theme::ObjectStyle`]) under `mask`, the operator in field 3.
    pub fn with_style(&self, style: &[u8], mask: u64) -> Vec<u8> {
        let mut m = MsgBuf::parse(&self.format).unwrap_or_default();
        m.set(1, Field::Varint(mask));
        m.set(2, Field::Bytes(style.to_vec()));
        set_op(&mut m, self.op);
        m.encode()
    }
}

/// The operator: field 3 of a condition's `k13`, after the style.
fn set_op(m: &mut MsgBuf, op: u64) {
    m.remove(3);
    m.0.push((3, Field::Varint(op)));
}

/// Object type (style field 3) of a part kind, as FileMaker gives a new part.
pub fn part_style_type(kind: u64) -> u32 {
    match kind {
        part::TITLE_HEADER => 31,
        part::HEADER => 32,
        part::LEADING_GRAND_SUMMARY => 33,
        part::BODY => 34,
        part::LEADING_SUB_SUMMARY => 101,
        part::TRAILING_SUB_SUMMARY => 201,
        part::TRAILING_GRAND_SUMMARY => 37,
        part::FOOTER => 38,
        part::TITLE_FOOTER => 39,
        part::TOP_NAVIGATION => 40,
        part::BOTTOM_NAVIGATION => 41,
        _ => 30,
    }
}

/// Position of a part kind in FileMaker's fixed part order (top to bottom).
pub fn part_rank(kind: u64) -> usize {
    [12, 0, 1, 2, 3, 4, 5, 6, 7, 8, 13]
        .iter()
        .position(|k| *k == kind)
        .unwrap_or(5)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Part {
    /// Key of the part node `[4].[5].[L].[3].[P]`; 0 for a part not yet in
    /// the file.
    pub id: u32,
    /// See [`part`].
    pub kind: u64,
    pub top: f64,
    pub height: f64,
    pub style: String,
    /// Raw style message (field 10), see [`crate::theme::ObjectStyle`].
    pub style_raw: Vec<u8>,
    /// Break field of a sub-summary: (table occurrence id, field id).
    pub break_field: Option<(u32, u32)>,
    /// Field 2, the options (PRN-01 v1.3 §2.6,
    /// `fmstore::layouts::PART_PAGE_BREAK_BEFORE` …).
    pub options: u64,
    /// Field 3: the *n* of « Page break after every *n* occurrences ».
    pub every: u64,
}

/// Part field 6 of a sub-summary, `08 len 00 <TO ref> len <path-int
/// field>` (read by `fmstore::layouts::Part::sort_field`).
pub fn break_field_bytes(to: u32, field: u32) -> Vec<u8> {
    let [hi, lo] = (to.saturating_sub(128) as u16).to_be_bytes();
    let f = crate::save::path_elem(field);
    let mut rest = vec![0, 3, 0xD0, hi, lo, f.len() as u8];
    rest.extend(f);
    let mut out = vec![8, rest.len() as u8];
    out.extend(rest);
    out
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Bounds {
    pub top: f64,
    pub left: f64,
    pub bottom: f64,
    pub right: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutObject {
    pub id: u64,
    /// 1 Field, 2 Text, 10 Button, 18 Button bar… (XML `kind`).
    pub kind: u64,
    pub options: u64,
    pub bounds: Bounds,
    pub style: String,
    /// Raw style message (field 5), see [`crate::theme::ObjectStyle`].
    pub style_raw: Vec<u8>,
    /// (table occurrence id as in XML, field id, repetition)
    pub field: Option<(u64, u64, u64)>,
    /// Field objects: the repetitions shown from `field`'s (field 8.3;
    /// 0 when not stored, read as 1).
    pub repetitions: u64,
    /// Text as stored: merge fields by reference ([`merge_ref`]), CR (U+000D)
    /// between paragraphs.
    pub text: Option<String>,
    /// Style runs of a text object, raw: `.[1].[255]` key 1 (character
    /// runs, [`char_runs`]) and key 2 (paragraph runs, [`paragraph_runs`]).
    /// Their offsets are characters of `text` as stored.
    pub text_runs: Vec<(u32, Vec<u8>)>,
    /// LAY-09 v1.5 §2.5: a text object's options 7.1 as read (bit `08`:
    /// its placeholders are replaced, [`LayoutObject::live_text`]); `None`
    /// for an object not read from a file or whose text was typed, which
    /// follows its text (as written, [`set_merge_bit`]).
    pub text_flags: Option<u64>,
    /// LAY-09 v1.11 §2.1.4: a text object's layout calculations (token
    /// streams, node `.[144].[i].[5]`), one per `<<ƒ:…>>` of its text, in
    /// order.
    pub text_calcs: Vec<Vec<u8>>,
    /// Object name (Inspector, Position, Name), empty if none.
    pub name: String,
    /// Containing object (tab panel, portal, button bar…), if any.
    pub parent: Option<u64>,
    /// Field 6 of containers (repeated: their direct children, ascending):
    /// the first child, the front tab panel of a tab control.
    pub active_child: Option<u64>,
    /// Field display: 0 edit box, 1 drop-down list, 2 pop-up menu, … (field 8.5).
    pub display: u64,
    /// Value list id attached to a field object (field 8.6).
    pub value_list: Option<u32>,
    /// Field object options (field 8.1), see [`field_flags`].
    pub field_flags: u64,
    /// LAY-02 v1.13 §2.11: the input method (8.4) and touch keyboard
    /// (8.7) of a field object; `None` when not stored.
    pub input_method: Option<u64>,
    pub keyboard: Option<u64>,
    /// Button label calculation (token stream, `crate::calc::decompile`).
    pub label: Option<Vec<u8>>,
    /// Portal: (table occurrence as in XML, rows shown, first row).
    pub portal: Option<(u64, u32, u32)>,
    /// Portal options (field 15.3), see [`portal_flags`].
    pub portal_flags: u64,
    /// Portal Setup › Sort portal records (node key 10, the stored sort
    /// order of [`crate::graph`]); empty: the relationship's order.
    pub portal_sort: Vec<crate::graph::SortKey>,
    /// Portal Setup › Filter portal records (node `.[37]`), kept when the
    /// filter is off ([`portal_flags::FILTER`]).
    pub portal_filter: Option<Vec<u8>>,
    /// Tab panel: offset and width of its tab (field 14, fields 2 and 3).
    pub tab: Option<(u32, u32)>,
    /// Raw button message (field 16), see [`crate::scripts::button_action`].
    pub button_raw: Option<Vec<u8>>,
    /// Graphic object (kind 3): its picture in the file's picture store
    /// `[31].[5].[id]` ([`crate::containers::layout_pictures`]), field 10.1.
    pub picture: Option<u32>,
    /// Button action: a single step (Perform Script for a script button).
    pub button: Option<crate::scripts::Step>,
    /// LAY-02 v1.14 §2.5 « Transformer en curseur main sur le bouton »
    /// cleared: the pointer stays an arrow over the button. 🔸 Where
    /// FileMaker stores it is not known: kept in memory only (not saved,
    /// not copied); `false` (the hand) after opening a file.
    pub arrow_cursor: bool,
    /// Tooltip calculation (node `.[3]`).
    pub tooltip: Option<Vec<u8>>,
    /// APP-13 v1.3.1 §2.6.1: the Accessibility Inspector's *Titre* (node
    /// `.[4]`, clipboard `AccTitle`) and *Aide* (`.[5]`, `AccHelp`), of
    /// any object.
    pub acc_title: Option<Vec<u8>>,
    pub acc_help: Option<Vec<u8>>,
    /// Placeholder text calculation of a field (node `.[6]`).
    pub placeholder: Option<Vec<u8>>,
    /// LAY-02 v1.19 §2.11: *Défini par calcul*, the calculation deciding
    /// whether the field is entered in Browse mode (node `.[146]`, `92`).
    pub entry_calc: Option<Vec<u8>>,
    /// "Hide object when" calculation (node `.[141]`).
    pub hide: Option<Vec<u8>>,
    /// Data formatting (node key 13), see [`crate::formats`].
    pub format: Option<crate::formats::Format>,
    /// Conditional formatting, in order (node `.[138]`).
    pub conditions: Vec<Condition>,
    /// Web viewer address calculation (node `.[128].[5]`).
    pub url: Option<Vec<u8>>,
    /// External object (field 11): type (`WEBV`, `CHRT`) and options.
    pub external: Option<(u64, u64)>,
    /// Popover button: its popover (field 17.3); popover: its button (18.4).
    pub popover: Option<u64>,
    /// Popover: the side of its button it opens on (18.3, APP-09 v1.3
    /// §2.7): 0 right, 1 below, 2 left, 3 above.
    pub popover_side: u64,
    /// Options of popovers (18.1), slide controls (19.1, see [`slide`]),
    /// slide panels (20.1) and button bars (21.1).
    pub flags: u64,
    /// Button bar: the active segment (field 21.2).
    pub selected: Option<u64>,
    /// A chart (external object `CHRT`) as `fmstore::charts` reads and
    /// writes it; its `object` is the record as read (a new chart's, its
    /// first bounds), the layout object's fields win.
    pub chart: Option<Box<fmstore::charts::Chart>>,
    /// Button icon (field 16.4–6); `None`: a label only.
    pub icon: Option<Icon>,
    /// Object script triggers (node `.[48]`, [`crate::triggers`]).
    pub triggers: Vec<crate::triggers::Trigger>,
    /// The id of the object's label text object (field 51, LAY-06
    /// v1.6–1.7 §2.5; of any object, APP-13 v1.3.1 §2.6.1).
    pub label_key: Option<u64>,
}

impl LayoutObject {
    /// LAY-09 v1.5 §2.5: whether the merge fields, variables and symbols
    /// of the text are replaced when drawn (Browse, Preview, print);
    /// otherwise it is drawn as stored. Only text objects carry the flag.
    pub fn live_text(&self) -> bool {
        let flags = self.text_flags.filter(|_| self.kind == kind::TEXT);
        fmstore::merge::live(flags, self.text.as_deref().unwrap_or(""))
    }

    /// LAY-09 v1.7 §2.5 (P09): for a text object read from a file (7.1
    /// known), whether its text wraps inside the object's width (bit
    /// `02`, or `08`, whatever the text holds: FileMaker Pro 26.0.1) or
    /// stays on one line; `None` for BaseCraft's own objects with no 7.1,
    /// which keep their drawing.
    pub fn wraps(&self) -> Option<bool> {
        use fmstore::layouts::{TEXT_PLACEHOLDERS, TEXT_WRAP};
        self.text_flags
            .filter(|_| self.kind == kind::TEXT)
            .map(|f| f & (TEXT_WRAP | TEXT_PLACEHOLDERS) != 0)
    }

    /// LAY-09 v1.6 §2.5 (P07): whether a merge field written by name
    /// (`<<TO::Field>>`) is looked up when drawn. FileMaker merges only the
    /// stored identifier form, so a text read from a file (its 7.1 known)
    /// draws a name form literally, even with bit `08`. 🔸 BaseCraft's own
    /// objects not yet written (no 7.1) keep merging names.
    pub fn merges_names(&self) -> bool {
        self.text_flags
            .filter(|_| self.kind == kind::TEXT)
            .is_none()
    }

    /// LAY-02 v1.13 §2.11 (X20): *Afficher la barre de défilement
    /// vertical*, bit [`field_flags::FO_SCROLL_BAR`], and the style number
    /// 5.3 from 61 to 68 (back from 68 to 61 when cleared); v1.15 §2.11.1
    /// (X43): on an edit box only, other control styles keep theirs.
    pub fn set_scroll_bar(&mut self, on: bool) {
        use fmstore::layouts::{STYLE_FIELD, STYLE_FIELD_SCROLL};
        let bit = field_flags::FO_SCROLL_BAR;
        self.field_flags = if on {
            self.field_flags | bit
        } else {
            self.field_flags & !bit
        };
        let (from, to) = if on {
            (STYLE_FIELD, STYLE_FIELD_SCROLL)
        } else {
            (STYLE_FIELD_SCROLL, STYLE_FIELD)
        };
        if self.display == 0
            && u64::from(crate::theme::ObjectStyle::parse(&self.style_raw).object_type) == from
        {
            self.style_raw = crate::theme::with_object_type(&self.style_raw, to as u32);
        }
    }

    /// §2.11 (X29), v1.15 §2.11.1: the placeholder text, with bit
    /// [`field_flags::FO_HAS_PLACEHOLDER`]; a new one is shown in Find mode,
    /// a changed one keeps its choice; cleared, both bits go.
    pub fn set_placeholder(&mut self, calc: Option<Vec<u8>>) {
        let find = match (&self.placeholder, &calc) {
            (_, None) => None,
            (None, Some(_)) => Some(true),
            (Some(_), Some(_)) => Some(self.placeholder_in_find()),
        };
        self.field_flags = fmstore::layouts::with_placeholder(self.field_flags, find);
        self.placeholder = calc;
    }

    /// v1.15 §2.11.1: the placeholder is drawn in Find mode (it has one,
    /// without [`field_flags::FO_PLACEHOLDER_NO_FIND`]).
    pub fn placeholder_in_find(&self) -> bool {
        self.placeholder.is_some() && self.field_flags & field_flags::FO_PLACEHOLDER_NO_FIND == 0
    }
}

impl Bounds {
    fn contains(&self, o: &Bounds) -> bool {
        o.top >= self.top - 0.5
            && o.left >= self.left - 0.5
            && o.bottom <= self.bottom + 0.5
            && o.right <= self.right + 0.5
    }
}

/// The objects front to back, as the app draws them (last painted on
/// top). FileMaker stacks by field 1 of the object list (top-level ids,
/// back to front), not by the records' stored order: a top-level object
/// listed there comes in that order, front first, each with its contents
/// just in front of it (children in list order, before their container;
/// [`layouts`] puts them front first by their container's field 6).
/// Top-level objects missing from `stacking` stay in front in stored
/// order; without a stacking order the list is kept as stored.
pub fn front_to_back(objects: Vec<LayoutObject>, stacking: &[u64]) -> Vec<LayoutObject> {
    if stacking.is_empty() {
        return objects;
    }
    let at: BTreeMap<u64, usize> = objects.iter().enumerate().map(|(i, o)| (o.id, i)).collect();
    let mut kids: BTreeMap<u64, Vec<usize>> = BTreeMap::new();
    let mut roots = Vec::new();
    for (i, o) in objects.iter().enumerate() {
        match o.parent.filter(|p| at.contains_key(p) && *p != o.id) {
            Some(p) => kids.entry(p).or_default().push(i),
            None => roots.push(i),
        }
    }
    let rank: BTreeMap<u64, usize> = stacking
        .iter()
        .rev()
        .enumerate()
        .map(|(r, id)| (*id, r))
        .collect();
    // Not stacked first (stored order), then front to back.
    roots.sort_by_key(|&i| rank.get(&objects[i].id).map_or((false, 0), |&r| (true, r)));
    fn emit(
        i: usize,
        objects: &[LayoutObject],
        kids: &BTreeMap<u64, Vec<usize>>,
        seen: &mut [bool],
        out: &mut Vec<usize>,
    ) {
        if std::mem::replace(&mut seen[i], true) {
            return;
        }
        for &c in kids.get(&objects[i].id).into_iter().flatten() {
            emit(c, objects, kids, seen, out);
        }
        out.push(i);
    }
    let mut seen = vec![false; objects.len()];
    let mut order = Vec::with_capacity(objects.len());
    for &i in &roots {
        emit(i, &objects, &kids, &mut seen, &mut order);
    }
    // A parent cycle: what is left, as stored.
    order.extend((0..objects.len()).filter(|&i| !seen[i]));
    let mut slots: Vec<Option<LayoutObject>> = objects.into_iter().map(Some).collect();
    order.into_iter().filter_map(|i| slots[i].take()).collect()
}

/// Field 3's bit of the records no part, container or stacking order
/// lists (🔸 not in the specs: one file seen, with 65 of them on a layout,
/// all marked, in the coordinates of a container that is gone).
const LEFT_BEHIND: u64 = 0x0080_0000;

/// The deepest nesting kept. Damaged lists can make a cycle, or a chain
/// long enough to exhaust the stack.
const MAX_NESTING: usize = 100;

/// Takes the parent off an object that is its own ancestor, then off one
/// nested deeper than [`MAX_NESTING`]: every walk up the parents ends.
fn bound_nesting(objects: &mut [LayoutObject]) {
    let mut parents: BTreeMap<u64, u64> = objects
        .iter()
        .filter_map(|o| Some((o.id, o.parent?)))
        .collect();
    for cycles in [true, false] {
        for o in objects.iter_mut() {
            let up = |id: &u64| parents.get(id).copied();
            let mut above = std::iter::successors(up(&o.id), up).take(MAX_NESTING + 1);
            if match cycles {
                true => above.any(|id| id == o.id),
                false => above.count() > MAX_NESTING,
            } {
                parents.remove(&o.id);
                o.parent = None;
            }
        }
    }
}

/// Sets `parent` on every object. Children's bounds are relative to their
/// container: use [`Layout::absolute`] for page coordinates. Ids are in pre-order and containers carry
/// their first child; a container's subtree is the run of following ids
/// that lie inside its bounds. Objects listed in `top` (object list field 1)
/// are top-level and close every open container.
fn link_parents(objects: &mut [LayoutObject], top: &std::collections::BTreeSet<u64>) {
    let mut order: Vec<usize> = (0..objects.len()).collect();
    order.sort_by_key(|&i| objects[i].id);
    let mut stack: Vec<usize> = Vec::new();
    for i in order {
        if top.contains(&objects[i].id) {
            stack.clear();
        }
        while let Some(&top) = stack.last() {
            let t = &objects[top];
            let started = objects[i].id > t.id;
            // Children's bounds are relative to their container.
            let relative = Bounds {
                top: 0.0,
                left: 0.0,
                bottom: t.bounds.bottom - t.bounds.top,
                right: t.bounds.right - t.bounds.left,
            };
            let b = &objects[i].bounds;
            // FileMaker's rules: a panel belongs to a tab control; no portal in a portal.
            let allowed = match objects[i].kind {
                12 => t.kind == 11,
                9 => t.kind != 9,
                _ => true,
            };
            if started && allowed && relative.contains(b) {
                break;
            }
            stack.pop();
        }
        objects[i].parent = stack.last().map(|&p| objects[p].id);
        if matches!(objects[i].kind, 8 | 9 | 11 | 12 | 18) {
            stack.push(i);
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub id: u32,
    pub name: String,
    /// Table occurrence id as in XML (`0x104000 | id`), 0 for folders.
    pub table_occurrence: u64,
    pub width: f64,
    /// Theme number (`[6].[5].[n]`), from layout key 11 (`01 n`); 0 if none.
    pub theme: u32,
    /// Raw header style message (field 5) and local CSS (field 7),
    /// see [`crate::theme::ObjectStyle::of_layout`].
    pub style_raw: Vec<u8>,
    pub css_raw: Vec<u8>,
    /// The style changes the layout holds until its theme is saved (key
    /// 33, LAY-04 v1.6 §2.11), in the theme's compiled form:
    /// [`crate::theme::of_layout`].
    pub styles_raw: Vec<u8>,
    /// The style names it holds so (key 23): `fmstore::themes::style_names`.
    pub names_raw: Vec<u8>,
    pub parts: Vec<Part>,
    pub objects: Vec<LayoutObject>,
    /// Tab order (`[L].[21]`): object ids, first to last.
    pub tab_order: Vec<u64>,
    /// Layout Setup options, key 241 (u64 BE, also in `[4].[1].[7].[L]`;
    /// the XML's `<Options>`): bits in [`setup`].
    pub options: u64,
    /// Catalog flags, key 240 (u64 BE, also in `[4].[1].[7].[L]`):
    /// [`setup::FOLDER`], [`setup::SEPARATOR`], [`setup::HIDDEN`].
    pub flags: u64,
    /// Menu set (header field 3, also catalog key 2 field 3): 0 the
    /// file's default menus, 1 FileMaker's standard menus, else a custom
    /// menu set id.
    pub menu_set: u64,
    /// Printing: number of columns (header field 11).
    pub columns: u64,
    /// Printing: how wide a column is, in points (header field 10, LAY-11
    /// §2.4); 0: not set.
    pub column_width: f64,
    /// Printing: fixed page margins in points (header field 12): top,
    /// left (inside with facing pages), bottom, right (outside).
    pub margins: [f64; 4],
    /// Layout script triggers (`[L].[48]`, [`crate::triggers`]).
    pub triggers: Vec<crate::triggers::Trigger>,
    /// LAY-14 §2.5: the guides, key `16` (hex) of the entry.
    pub guides: Vec<Guide>,
    pub table: Table,
}

/// Table View as the file keeps it (`[L].[13]`): empty when it keeps none.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Table {
    /// Left to right, the hidden ones too.
    pub columns: Vec<Column>,
    /// Of the column headings and of a row.
    pub heights: Option<(f64, f64)>,
}

/// A column of a [`Table`].
#[derive(Debug, Clone)]
pub struct Column {
    /// Its occurrence and field.
    pub field: (u32, u32),
    pub width: f64,
    /// Hidden in « Modify Table View ».
    pub hidden: bool,
    /// Added there: its field is not on the form.
    pub added: bool,
    /// Its look there, as [`LayoutObject::style_raw`]: only read. Empty for
    /// a column the file doesn't have yet.
    pub style_raw: Vec<u8>,
}

impl PartialEq for Column {
    /// What the file is to keep of it.
    fn eq(&self, other: &Self) -> bool {
        let kept = |c: &Self| (c.field, c.width, c.hidden, c.added);
        kept(self) == kept(other)
    }
}

/// LAY-14 §2.5: a guide, `at` points from the layout's top-left corner;
/// a vertical guide's `at` is an x, a horizontal one's a y.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Guide {
    pub vertical: bool,
    pub at: f64,
}

/// LAY-14 §2.5: key `16` of a layout entry, a big-endian 2-byte count,
/// then 13 bytes a guide: orientation (`01` horizontal, `02` vertical),
/// 4 zero bytes (🔸), the position as a big-endian float64. `None` when
/// the bytes do not have that form.
pub fn decode_guides(b: &[u8]) -> Option<Vec<Guide>> {
    let (n, rest) = b.split_first_chunk::<2>()?;
    let n = usize::from(u16::from_be_bytes(*n));
    (rest.len() == 13 * n).then_some(())?;
    rest.as_chunks::<13>()
        .0
        .iter()
        .map(|g| {
            let vertical = match g[0] {
                1 => false,
                2 => true,
                _ => return None,
            };
            let at = f64::from_be_bytes(g[5..13].try_into().ok()?);
            Some(Guide { vertical, at })
        })
        .collect()
}

/// [`decode_guides`]' inverse.
pub fn encode_guides(guides: &[Guide]) -> Vec<u8> {
    let n = u16::try_from(guides.len()).unwrap_or(u16::MAX);
    let mut v = n.to_be_bytes().to_vec();
    for g in guides.iter().take(usize::from(n)) {
        v.push(if g.vertical { 2 } else { 1 });
        v.extend([0; 4]);
        v.extend(g.at.to_be_bytes());
    }
    v
}

/// Layout Setup settings (`docs/FORMAT.md` §10, "Layout Setup"), decoded
/// by changing one setting at a time in FileMaker Pro 26's Layout Setup.
pub mod setup {
    /// [`super::Layout::options`]: "Delineate fields on current row only".
    pub const DELINEATE: u64 = 0x1;
    /// Form view not available.
    pub const NO_FORM: u64 = 0x2;
    /// List view not available.
    pub const NO_LIST: u64 = 0x4;
    /// Table view not available.
    pub const NO_TABLE: u64 = 0x8;
    /// "Save record changes automatically" off.
    pub const NO_AUTO_SAVE: u64 = 0x10;
    /// "Show field frames when record is active".
    pub const FIELD_FRAMES: u64 = 0x20;
    /// "Use fixed page margins".
    pub const FIXED_MARGINS: u64 = 0x40;
    /// "Facing pages" (with fixed margins).
    pub const FACING_PAGES: u64 = 0x80;
    /// "Print in n columns".
    pub const COLUMNS: u64 = fmstore::labels::F1_COLUMNS;
    /// Columns "Down" (else "Across first").
    pub const COLUMNS_DOWN: u64 = fmstore::labels::F1_VERTICAL;
    /// "Enable Quick Find" off.
    pub const NO_QUICK_FIND: u64 = 0x8000;
    /// Table view's columns were put in an order of their own. Without it
    /// FileMaker goes back to the fields' order on the form when "Modify
    /// Table View" adds a column.
    pub const TABLE_ORDER: u64 = 0x0400_0000;
    /// "Show current record indicator in List view" off.
    pub const NO_RECORD_INDICATOR: u64 = 0x1000_0000;
    /// Table View Properties' "System appearance", a Mac's only.
    pub const SYSTEM_APPEARANCE: u64 = 0x1_0000_0000;
    /// Its "Comfortable formatting", which that one turns on.
    pub const COMFORTABLE: u64 = 0x2_0000_0000;
    /// Its "Display alternating row colors", too.
    pub const STRIPES: u64 = 0x4_0000_0000;
    /// The options of a layout which stores none
    /// ([`super::Layout::usual_options`]).
    pub const USUAL: u64 = fmstore::layouts::F1_USUAL;
    /// The options FileMaker Pro 26.0.1 gives New Layout/Report's *Table*:
    /// Table view only, its columns in an order of their own.
    pub const TABLE_ONLY: u64 = 0xF_14F3_4A07;
    /// [`super::Layout::flags`]: a folder of the layout list.
    pub const FOLDER: u64 = 0x1;
    /// The end of a folder (`--`, LAY-01 §2.1); a separator has no flag:
    /// it is a `-` entry without parts ([`super::Layout::is_separator`]).
    pub const FOLDER_END: u64 = 0x2;
    /// "Include in layout menus" off.
    pub const HIDDEN: u64 = 0x8;
}

impl Layout {
    /// A folder or a folder end of the layout list.
    pub fn is_folder(&self) -> bool {
        self.flags & (setup::FOLDER | setup::FOLDER_END) != 0
    }

    /// Takes the Table view of `now`, the same layout as the file has it.
    pub fn take_table(&mut self, now: &Self) {
        self.table.clone_from(&now.table);
        if now.options & setup::TABLE_ORDER != 0 {
            self.order_table();
        }
    }

    /// The layout's options, the usual ones when it stores none: what they
    /// are read from, and what a change of one is made to, since FileMaker
    /// takes the usual ones as off once another is stored.
    pub fn usual_options(&self) -> u64 {
        match self.options {
            0 => setup::USUAL,
            v => v,
        }
    }

    /// Table view's columns are in an order of their own from now on
    /// ([`setup::TABLE_ORDER`]).
    pub fn order_table(&mut self) {
        self.options = self.usual_options() | setup::TABLE_ORDER;
    }

    /// A separator of the layout list: `-` without parts (LAY-01 §2.1).
    pub fn is_separator(&self) -> bool {
        !self.is_folder() && self.name == "-" && self.parts.is_empty()
    }

    /// A layout proper (not a folder or a separator).
    pub fn is_layout(&self) -> bool {
        !self.is_folder() && !self.is_separator() && self.table_occurrence != 0
    }

    /// Views available in Browse and Find mode: form, list, table
    /// (LAY-07 §2.5, read by `fmstore::layouts::Views`).
    pub fn views(&self) -> [bool; 3] {
        fmstore::layouts::Views::decode(self.options).allowed
    }

    /// Default view: 0 form, 1 list, 2 table (LAY-07 §2.5).
    pub fn default_view(&self) -> usize {
        usize::from(fmstore::layouts::Views::decode(self.options).default)
    }

    /// Sets the default view (LAY-07 §2.5: key `F1` byte 7 `08` / `0A` /
    /// `4A`); the allowed views and the other bits are kept.
    pub fn set_default_view(&mut self, v: usize) {
        let mut views = fmstore::layouts::Views::decode(self.options);
        views.default = v.min(2) as u8;
        self.options = views.encode(self.usual_options());
    }

    /// Bounds of an object in layout coordinates (adds its ancestors' origins).
    pub fn absolute(&self, o: &LayoutObject) -> Bounds {
        let mut b = o.bounds.clone();
        let mut p = o.parent;
        while let Some(pid) = p {
            let Some(parent) = self.objects.iter().find(|x| x.id == pid) else {
                break;
            };
            b.top += parent.bounds.top;
            b.bottom += parent.bounds.top;
            b.left += parent.bounds.left;
            b.right += parent.bounds.left;
            p = parent.parent;
        }
        b
    }

    /// The container of `o`.
    fn container(&self, o: &LayoutObject) -> Option<&LayoutObject> {
        o.parent
            .and_then(|p| self.objects.iter().find(|x| x.id == p))
    }

    /// How much wider and higher than designed the space `o`'s anchors go
    /// by is, in a display area of `area`: the area's growth over the
    /// layout; in a group, what the group's own space has; in a portal's
    /// row, the portal's growth in width (v1.11 §2.6). 🔸 Not specified,
    /// none: across in panels and popovers, down in any container. A
    /// navigation part follows the window itself, so its objects only move
    /// sideways (🔸).
    fn growth(&self, o: &LayoutObject, area: (f64, f64)) -> (f64, f64) {
        if o.parent.is_some() {
            let dx = match self.container(o) {
                Some(p) if p.kind == fmstore::layouts::OBJ_GROUP => self.growth(p, area).0,
                Some(p) if p.kind == kind::PORTAL => {
                    let now = self.moved(p, area);
                    (now.right - now.left) - (p.bounds.right - p.bounds.left)
                }
                _ => 0.0,
            };
            return (dx, 0.0);
        }
        let height = (self.parts.iter()).map(|p| p.top + p.height);
        let height = height.fold(0.0, f64::max);
        let pinned = self.parts.iter().any(|p| {
            matches!(p.kind, part::TOP_NAVIGATION | part::BOTTOM_NAVIGATION)
                && (p.top..p.top + p.height).contains(&o.bounds.top)
        });
        let dy = if pinned { 0.0 } else { area.1 - height };
        ((area.0 - self.width).max(0.0), dy.max(0.0))
    }

    /// `o`'s bounds by its own anchors (LAY-06 §2.1, §2.4–2.5), in whole
    /// points further (a half up, as measured). A popover goes by its
    /// button.
    fn moved(&self, o: &LayoutObject, area: (f64, f64)) -> Bounds {
        let was = &o.bounds;
        if o.kind == kind::POPOVER {
            return was.clone();
        }
        let b = fmstore::layouts::Bounds {
            top: was.top,
            left: was.left,
            bottom: was.bottom,
            right: was.right,
        };
        let mut c = fmstore::layouts::Object::new(o.kind, o.id as u32, b);
        c.flags = o.options;
        let Some(b) = c.bounds_in((0.0, 0.0), self.growth(o, area)) else {
            return was.clone();
        };
        let to = |was: f64, now: f64| was + (now - was).round();
        Bounds {
            top: to(was.top, b.top),
            left: to(was.left, b.left),
            bottom: to(was.bottom, b.bottom),
            right: to(was.right, b.right),
        }
    }

    /// `o`'s bounds in a display area of `area`, relative to its container
    /// as it is there. v1.11 §2.6: the segments of a (horizontal) button bar
    /// share its width whatever their anchors; a group's members go by
    /// theirs, not with the group.
    fn anchored(&self, o: &LayoutObject, area: (f64, f64)) -> Bounds {
        let mut b = self.moved(o, area);
        let Some(p) = self.container(o) else {
            return b;
        };
        let now = self.moved(p, area);
        if p.kind == fmstore::layouts::OBJ_GROUP {
            b.left -= now.left - p.bounds.left;
            b.right -= now.left - p.bounds.left;
        }
        let width = now.right - now.left;
        if p.kind == kind::BUTTON_BAR
            && p.flags & fmstore::layouts::BAR_VERTICAL == 0
            && width != p.bounds.right - p.bounds.left
        {
            let segments = || self.objects.iter().filter(|x| x.parent == Some(p.id));
            let before = |x: &&LayoutObject| (x.bounds.left, x.id) < (o.bounds.left, o.id);
            let edges = fmstore::layouts::segment_edges(width, segments().count());
            let i = segments().filter(before).count();
            (b.left, b.right) = (edges[i], edges[i + 1]);
        }
        b
    }

    /// Autosizing (LAY-06): moves and stretches the objects for a display
    /// area of `area` (a height of 0, List view's: across only, v1.11
    /// §2.6); the parts keep their sizes, a portal its designed row count. Returns how far down each
    /// object of `objects` went (0 for one in a container).
    pub fn resize(&mut self, area: (f64, f64)) -> Vec<f64> {
        let now: Vec<Bounds> = (self.objects.iter())
            .map(|o| self.anchored(o, area))
            .collect();
        (self.objects.iter_mut().zip(now))
            .map(|(o, b)| {
                let down = b.top - o.bounds.top;
                o.bounds = b;
                down
            })
            .collect()
    }

    /// [`Self::absolute`] once the layout is resized to `area`
    /// ([`Self::resize`]).
    pub fn absolute_in(&self, o: &LayoutObject, area: (f64, f64)) -> Bounds {
        let mut b = self.anchored(o, area);
        let up = |x: &&LayoutObject| self.container(x);
        for p in std::iter::successors(self.container(o), up) {
            let at = self.anchored(p, area);
            b.top += at.top;
            b.bottom += at.top;
            b.left += at.left;
            b.right += at.left;
        }
        b
    }
}

/// Occurrence and field id of a merge field stored by reference in a text
/// object's `.[1]` node (the text between `<<` and `>>`), read by
/// `fmstore::merge::decode_ref` (LAY-09 §2.3: `0003D000020106` is
/// occurrence `03 D00002`, field 6; v1.3 §2.4: bare or after U+0001
/// U+0001 / U+0002 and the digit count). `None` for a merge field by name.
pub fn merge_ref(inner: &str) -> Option<(u32, u32)> {
    let r = fmstore::merge::decode_ref(inner)?;
    Some((crate::store_id(r.occurrence), crate::store_id(r.field)))
}

/// LAY-09 v1.11 §2.1.3: the `Get` parameter (English) of symbol `{{n}}`,
/// stored as 1000 + its CAL-42b code (`{{1043}}` = `RecordAccess`).
pub fn symbol_get(n: u32) -> Option<&'static str> {
    let code = u8::try_from(n.checked_sub(1000)?).ok()?;
    fmformula::codes::get_param(code)
}

/// LAY-09 v1.11 §2.1.3: the symbol number of `Get` parameter `name`.
pub fn get_symbol(name: &str) -> Option<u32> {
    fmformula::codes::get_code(name).map(|c| 1000 + u32::from(c))
}

/// The stored reference of field `field` of occurrence `to` (the inverse
/// of [`merge_ref`]): LAY-09 v1.3 §2.4's prefix (`qualified`: written
/// with its occurrence name, `<<TO::Field>>`), then the hex.
pub fn merge_ref_text(to: u32, field: u32, qualified: bool) -> String {
    merge_rep_text(to, field, 1, qualified)
}

/// The same for repetition `rep` of the field (LAY-09 v1.13 §2.4.1).
pub fn merge_rep_text(to: u32, field: u32, rep: u32, qualified: bool) -> String {
    let mut b = break_field_bytes(to, field).split_off(2);
    if rep != 1 {
        let rep = crate::save::path_elem(rep);
        b[5] += rep.len() as u8;
        b.extend(rep);
    }
    let hex: String = b.iter().map(|b| format!("{b:02X}")).collect();
    format!(
        "{}{hex}",
        fmstore::merge::merge_prefix(qualified, hex.len())
    )
}

/// Character style of a run of a text object (`.[1].[255]` key 1,
/// FORMAT.md §10). `None` keeps the object's own style.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct CharStyle {
    /// Font catalog id (`[25].[5].[id]`, see [`crate::theme::fonts`]).
    pub font: Option<u32>,
    /// Points.
    pub size: Option<u16>,
    /// Bits of [`face`], `None` when the run sets none.
    pub face: Option<u16>,
    /// The bits the run decides, on or off; the others are the object's.
    pub over: u16,
    /// RGBA.
    pub color: Option<[u8; 4]>,
}

impl CharStyle {
    /// The faces drawn over an object whose own are `own`.
    pub fn faces(&self, own: u16) -> u16 {
        own & !self.over | self.face.unwrap_or(0)
    }
}

/// Text style bits of [`CharStyle::face`] (FileMaker's `TextStyleAdd`
/// values), checked on FileMaker Pro 26's rendering.
pub mod face {
    pub const STRIKETHROUGH: u16 = 1;
    pub const SMALL_CAPS: u16 = 2;
    pub const SUPERSCRIPT: u16 = 4;
    pub const SUBSCRIPT: u16 = 8;
    pub const UPPERCASE: u16 = 16;
    pub const LOWERCASE: u16 = 32;
    pub const WORD_UNDERLINE: u16 = 64;
    pub const DOUBLE_UNDERLINE: u16 = 128;
    pub const BOLD: u16 = 256;
    pub const ITALIC: u16 = 512;
    pub const UNDERLINE: u16 = 1024;
    pub const HIGHLIGHT: u16 = 4096;
    pub const CONDENSE: u16 = 8192;
    pub const EXTEND: u16 = 16384;
}

/// A `.[1].[255]` run list: n, n × (start character, style index), the
/// style count, then per style `00 00 00 01`, its length and its bytes.
/// Returns (start, style bytes) per run.
fn run_list(b: &[u8]) -> Option<Vec<(usize, &[u8])>> {
    let u32_at = |i: usize| Some(u32::from_be_bytes(b.get(i..i + 4)?.try_into().ok()?) as usize);
    let n = u32_at(0)?;
    let mut p = 4 + 8 * n;
    let count = u32_at(p)?;
    p += 4;
    let mut styles = Vec::with_capacity(count.min(1024));
    for _ in 0..count {
        let len = u32_at(p + 4)?;
        styles.push(b.get(p + 8..p + 8 + len)?);
        p += 8 + len;
    }
    (0..n)
        .map(|i| Some((u32_at(4 + 8 * i)?, *styles.get(u32_at(8 + 8 * i)?)?)))
        .collect()
}

/// Character runs (`.[1].[255]` key 1; LAY-02 v1.9 §2.4). LAY-04 v1.7
/// §2.12: their masks and face bits are those of a styled field value
/// (T44: bold `0100` under mask `0011`, superscript `0004` under `2000`),
/// not the low bits LAY-02 v1.11 X13 read in a pasted text.
pub fn char_runs(b: &[u8]) -> Vec<(usize, CharStyle)> {
    use fmstore::styled::{CharStyle as Run, Styled, decode_runs};
    let runs = decode_runs(b).unwrap_or_default().into_iter();
    value_char_runs(&Styled {
        chars: runs.map(|(at, s)| (at, Run(s))).collect(),
        ..Default::default()
    })
}

/// APP-11 §2.3: the character runs of a styled field value, for drawing:
/// only the attributes whose mask bit is set (§4). Its face bytes, read
/// big-endian, are [`face`]'s bits (bold `0100`, strike-through `0001`);
/// the font number as in [`char_runs`] (+ 128).
pub fn value_char_runs(s: &fmstore::styled::Styled) -> Vec<(usize, CharStyle)> {
    use fmstore::styled::{FACES, mask};
    s.chars
        .iter()
        .map(|(start, c)| {
            let set = FACES.iter().filter(|f| c.has(f.0));
            let over = set.fold(0, |m, f| m | f.1);
            let style = CharStyle {
                font: c.has(mask::FONT).then(|| u32::from(c.font()) + 128),
                size: c.has(mask::SIZE).then(|| c.size()),
                face: (over != 0).then(|| c.faces()),
                over,
                color: c.has(mask::COLOR).then(|| c.rgba()),
            };
            (*start as usize, style)
        })
        .collect()
}

/// APP-11 §2.3: the alignment of each paragraph of a styled field value
/// (0 = the field's own), as [`paragraph_aligns`] gives it.
pub fn value_paragraph_aligns(s: &fmstore::styled::Styled) -> Vec<u8> {
    use fmstore::styled::para;
    let runs: Vec<(usize, u8)> = s
        .paras
        .iter()
        .map(|(p, st)| {
            (
                *p as usize,
                if st.mask() & para::ALIGN != 0 {
                    st.align()
                } else {
                    0
                },
            )
        })
        .collect();
    paragraph_aligns(&s.text, &runs)
}

/// Paragraph runs (`.[1].[255]` key 2): 36-byte styles, mask 0x80 = the
/// alignment (u16 at 28: 1 left, 2 centre, 3 right, 4 full) is set.
/// Returns (start, alignment), 0 for the object's own.
pub fn paragraph_runs(b: &[u8]) -> Vec<(usize, u8)> {
    run_list(b)
        .unwrap_or_default()
        .into_iter()
        .map(|(start, s)| {
            let set = s.get(1).is_some_and(|m| m & 0x80 != 0);
            (start, s.get(29).copied().filter(|_| set).unwrap_or(0))
        })
        .collect()
}

/// The merge fields `<<…>>` of `text`, as byte ranges.
pub fn merge_ranges(text: &str) -> Vec<std::ops::Range<usize>> {
    let mut fields = Vec::new();
    let mut from = 0;
    while let Some(a) = text[from..].find("<<") {
        let Some(b) = text[from + a..].find(">>") else {
            break;
        };
        fields.push(from + a..from + a + b + 2);
        from += a + b + 2;
    }
    fields
}

/// `text` cut where its runs start (character indexes of the stored
/// text), each piece with its style. A cut inside a merge field `<<…>>`
/// moves to the field's end: FileMaker Pro 26.0.1 prints the whole field in
/// the style of its first `<`.
pub fn styled_pieces<'a>(text: &'a str, runs: &[(usize, CharStyle)]) -> Vec<(&'a str, CharStyle)> {
    if runs.is_empty() {
        return vec![(text, CharStyle::default())];
    }
    // Byte offset of every character, and the merge fields' byte ranges.
    let starts: Vec<usize> = text.char_indices().map(|(i, _)| i).collect();
    let fields = merge_ranges(text);
    let cut = |c: usize| {
        let i = starts.get(c).copied().unwrap_or(text.len());
        fields
            .iter()
            .find(|f| f.start < i && i < f.end)
            .map_or(i, |f| f.end)
    };
    let mut out: Vec<(&str, CharStyle)> = Vec::new();
    if runs[0].0 > 0 {
        out.push((&text[..cut(runs[0].0)], CharStyle::default()));
    }
    for (k, (start, style)) in runs.iter().enumerate() {
        let a = cut(*start);
        let b = runs.get(k + 1).map_or(text.len(), |n| cut(n.0)).max(a);
        out.push((&text[a..b], *style));
    }
    out.retain(|p| !p.0.is_empty());
    out
}

/// A line to draw of a text object: its paragraph's number in the stored
/// text, and its words with their style.
pub type FilledLine = (usize, Vec<(String, CharStyle)>);

/// The lines of `text` ([`styled_pieces`]), its merge fields filled in by
/// `f`. A paragraph that holds something in the layout and comes out empty
/// is left out: FileMaker removes the line of an empty merge field that is
/// by itself on it, such as a label's second address line (Claris, "Placing
/// merge fields on a layout"), of several with nothing between them and of
/// an empty variable (FileMaker Pro 26.0.1). A line left blank in the layout
/// stays.
// 🔸 A layout calculation that comes out empty goes the same way here: not
// seen in FileMaker.
pub fn filled_lines(
    text: &str,
    runs: &[(usize, CharStyle)],
    f: impl Fn(&str) -> String,
) -> Vec<FilledLine> {
    let mut paragraphs = vec![(0, Vec::new())];
    let mut line_ends = 0;
    for (piece, style) in styled_pieces(text, runs) {
        let fields = merge_ranges(piece);
        let mut from = 0;
        for (i, _) in piece.match_indices(['\r', '\n']) {
            line_ends += 1;
            // A layout calculation's formula can have several lines.
            if fields.iter().any(|f| f.contains(&i)) {
                continue;
            }
            if let Some(p) = paragraphs.last_mut() {
                p.1.push((&piece[from..i], style));
            }
            paragraphs.push((line_ends, Vec::new()));
            from = i + 1;
        }
        if let Some(p) = paragraphs.last_mut() {
            p.1.push((&piece[from..], style));
        }
    }
    let mut lines: Vec<FilledLine> = Vec::new();
    for (n, pieces) in paragraphs {
        let first = lines.len();
        let (mut held, mut empty) = (false, true);
        lines.push((n, Vec::new()));
        for (s, style) in pieces {
            let words = f(s);
            held |= !s.is_empty();
            empty &= words.is_empty();
            for (i, s) in words.split(['\r', '\n']).enumerate() {
                if i > 0 {
                    lines.push((n, Vec::new()));
                }
                if let Some(l) = lines.last_mut() {
                    l.1.push((s.to_string(), style));
                }
            }
        }
        if held && empty {
            lines.truncate(first);
        }
    }
    lines
}

/// [`filled_lines`] of a text in one style.
pub fn filled(text: &str, f: impl Fn(&str) -> String) -> String {
    let lines = filled_lines(text, &[], f).into_iter();
    let words = lines.map(|l| l.1.into_iter().map(|p| p.0).collect::<String>());
    words.collect::<Vec<_>>().join("\r")
}

/// Alignment of each paragraph (`\r`-separated) of `text` from its
/// paragraph runs: 0 = the object's own.
pub fn paragraph_aligns(text: &str, runs: &[(usize, u8)]) -> Vec<u8> {
    let starts = std::iter::once(0).chain(
        text.chars()
            .enumerate()
            .filter(|(_, c)| matches!(c, '\r' | '\n'))
            .map(|(i, _)| i + 1),
    );
    starts
        .map(|s| runs.iter().rev().find(|r| r.0 <= s).map_or(0, |r| r.1))
        .collect()
}

/// What a layout holds beyond LAY-01 / LAY-02 (🔸 not in either spec),
/// still read here: styled text, tooltips, placeholders, a button's step
/// parameters and the style changes the layout holds.
#[derive(Default)]
struct Extra {
    /// Keys 33 and 23, inline (part 0) or as a long value `[33]`, `[23]`
    /// (parts 1…), by (key, part).
    held: BTreeMap<(u32, u32), Vec<u8>>,
    /// Text with style runs: `.[1]` keys 1…, its pieces as stored, whose
    /// header (key 0) has flags beyond STO-04's text form (4 + 1 character
    /// runs + 2 paragraph runs).
    texts: BTreeMap<u32, Vec<u8>>,
    /// Style runs of a text object: `.[1].[255]` key → bytes.
    runs: BTreeMap<u32, Vec<(u32, Vec<u8>)>>,
    /// Tooltip (`.[3]`), accessibility title and help (`.[4]`, `.[5]`),
    /// placeholder (`.[6]`) and entry calculation (`.[146]`) token streams:
    /// (object, sub-node, key 5 or 6).
    calcs: BTreeMap<(u32, u32, u32), Vec<u8>>,
    /// Button step parameters: `[4].[5].[L].[5].[obj].[17]`.
    actions: BTreeMap<u32, crate::scripts::RawParams>,
    /// LAY-14 §2.5: key `16` (hex), the guides.
    guides: Vec<Guide>,
}

fn extras(file: &File) -> Result<BTreeMap<u32, Extra>, Error> {
    let mut raw: BTreeMap<u32, Extra> = BTreeMap::new();
    file.walk_where(
        |a, _| a == 4,
        |path, c| {
            let Some(p) = int_path(path) else { return };
            if let [4, 5, l, 5, obj, 17, rest @ ..] = p.as_slice() {
                let a = raw.entry(*l).or_default().actions.entry(*obj).or_default();
                crate::scripts::add_param(a, rest, c);
                return;
            }
            let Chunk::Kv { key, data } = c else { return };
            match p.as_slice() {
                [4, 5, l] if matches!(key, 23 | 33) => {
                    let held = &mut raw.entry(*l).or_default().held;
                    held.insert((*key, 0), data.to_vec());
                }
                // Too long to be inline: `[L].[33]`, key 0 its length,
                // keys 1… its parts in order (as the theme's `[22]`).
                [4, 5, l, k @ (23 | 33)] if *key >= 1 => {
                    let held = &mut raw.entry(*l).or_default().held;
                    held.insert((*k, *key), data.to_vec());
                }
                [4, 5, l] if *key == 0x16 => {
                    raw.entry(*l).or_default().guides = decode_guides(data).unwrap_or_default();
                }
                [4, 5, l, 5, obj, 1] if *key >= 1 => {
                    let texts = &mut raw.entry(*l).or_default().texts;
                    texts.entry(*obj).or_default().extend_from_slice(data);
                }
                [4, 5, l, 5, obj, sub @ (3..=6 | 146)] if matches!(key, 5 | 6) => {
                    raw.entry(*l)
                        .or_default()
                        .calcs
                        .entry((*obj, *sub, *key))
                        .or_default()
                        .extend_from_slice(data);
                }
                // Long: cut, key 0 its length (STO-03b §2.7).
                [4, 5, l, 5, obj, sub @ (3..=6 | 146), form @ (5 | 6)] if *key >= 1 => {
                    let calcs = &mut raw.entry(*l).or_default().calcs;
                    let v = calcs.entry((*obj, *sub, *form)).or_default();
                    v.extend_from_slice(data);
                }
                // Long: `.[255].[kind]`, cut as above.
                [4, 5, l, 5, obj, 1, 255, rest @ ..] => {
                    let kind = match rest {
                        [] => *key,
                        [kind] if *key >= 1 => *kind,
                        _ => return,
                    };
                    if !matches!(kind, 1 | 2) {
                        return;
                    }
                    let runs = raw.entry(*l).or_default().runs.entry(*obj).or_default();
                    match runs.last_mut() {
                        Some((k, v)) if *k == kind => v.extend_from_slice(data),
                        _ => runs.push((kind, data.to_vec())),
                    }
                }
                _ => {}
            }
        },
    )?;
    Ok(raw)
}

/// Field 5 of `o`, with the object type (5.3) of its kind where the file
/// names none: a layout from before FileMaker Pro 12 names none until
/// someone changes it. FileMaker draws those objects as the others of their
/// kind (26.0.1, on a Mac). 🔸 Web viewers and charts stay without.
fn object_style(o: &fmstore::layouts::Object, raw: &[u8]) -> Vec<u8> {
    let class = match &o.field {
        _ if o.style.is_some() || o.kind == fmstore::layouts::OBJ_WEB_VIEWER => None,
        Some(f) => Some(fmstore::layouts::field_style(
            f.display.unwrap_or(0),
            f.flags.unwrap_or(0),
        )),
        None => fmstore::themes::style_class(o.kind),
    };
    class.map_or_else(
        || raw.to_vec(),
        |c| crate::theme::with_object_type(raw, c as u32),
    )
}

fn style_name(m: &Msg) -> String {
    m.str(2).unwrap_or_default().to_string()
}

/// A field of the record as a nested message (fields LAY-02 does not name).
fn sub(o: &fmstore::layouts::Object, n: u8) -> Option<Msg<'_>> {
    Msg::parse(o.record.bytes(n)?)
}

/// An `fmstore::layouts::Part` (LAY-01 §2.3) as the app's [`Part`]; `id` is
/// its node `03/<n>`.
fn part_of(id: u32, p: &fmstore::layouts::Part) -> Part {
    let b = &p.block;
    Part {
        id,
        kind: p.kind().unwrap_or(0),
        top: p.top().unwrap_or(0.0),
        height: p.height().unwrap_or(0.0),
        style: b
            .bytes(10)
            .and_then(Msg::parse)
            .map(|s| style_name(&s))
            .unwrap_or_default(),
        style_raw: b.bytes(10).unwrap_or_default().to_vec(),
        break_field: p
            .sort_field()
            .map(|f| (crate::store_id(f.occurrence), crate::store_id(f.field))),
        options: p.options(),
        every: p.every(),
    }
}

/// An `fmstore::layouts::Object` (LAY-02) as the app's [`LayoutObject`];
/// fields the spec does not name come from the record kept whole.
fn object_of(o: &fmstore::layouts::Object, x: Option<&Extra>) -> LayoutObject {
    let id = o.id;
    let r = &o.record;
    let calc = |sub: u32| {
        let form = |key| x?.calcs.get(&(id, sub, key));
        let source = form(5)?;
        crate::save::keep_exec(source, form(6).map_or(&[], |v| v));
        Some(source.clone())
    };
    let source = |c: &fmstore::scripts::Calc| {
        crate::save::keep_exec(&c.source, &c.exec);
        c.source.clone()
    };
    let src = |c: &Option<fmstore::scripts::Calc>| c.as_ref().map(source);
    let f8 = sub(o, 8);
    let external = sub(o, 11).map(|x| (x.uint(1).unwrap_or(0), x.uint(3).unwrap_or(0)));
    let portal = r.block(15).map(|p| {
        (
            p.int(2).unwrap_or(0),
            p.float(6)
                .unwrap_or(1.0)
                .min(fmstore::layouts::MAX_PORTAL_ROWS) as u32,
            p.int(5).unwrap_or(1) as u32,
        )
    });
    let params = || {
        x.and_then(|x| x.actions.get(&id))
            .cloned()
            .unwrap_or_default()
    };
    LayoutObject {
        id: u64::from(id),
        kind: o.kind,
        options: o.flags,
        bounds: o.bounds.map_or_else(Bounds::default, |b| Bounds {
            top: b.top,
            left: b.left,
            bottom: b.bottom,
            right: b.right,
        }),
        style: sub(o, 5).map(|s| style_name(&s)).unwrap_or_default(),
        style_raw: object_style(o, r.bytes(5).unwrap_or_default()),
        field: f8.as_ref().and_then(|f| f.msg(2)).map(|r| {
            (
                r.uint(1).unwrap_or(0),
                r.uint(2).unwrap_or(0),
                r.uint(3).unwrap_or(1),
            )
        }),
        repetitions: f8.as_ref().and_then(|f| f.uint(3)).unwrap_or(0),
        text: o
            .text
            .clone()
            .or_else(|| x.and_then(|x| x.texts.get(&id)).map(|t| crate::text(t))),
        // LAY-02 v1.9 §2.4: the character runs as `fmstore` reads them; the
        // paragraph runs (`FF` key 2, 🔸) from [`Extra`].
        text_flags: sub(o, 7)
            .filter(|_| o.kind == kind::TEXT)
            .and_then(|t| t.uint(1)),
        text_runs: {
            let raw = x.and_then(|x| x.runs.get(&id)).cloned().unwrap_or_default();
            match &o.styled {
                Some(s) => std::iter::once((1, s.encode_runs()))
                    .chain(raw.into_iter().filter(|r| r.0 != 1))
                    .collect(),
                None => raw,
            }
        },
        name: o.name.clone().unwrap_or_default(),
        parent: None,
        // LAY-02 §2.9: a tab control's front panel is 13.5.
        active_child: r
            .block(13)
            .filter(|_| o.kind == fmstore::layouts::OBJ_TAB_CONTROL)
            .and_then(|t| t.int(5))
            .filter(|f| o.children.iter().any(|c| u64::from(*c) == *f))
            .or(r.int(6)),
        display: f8.as_ref().and_then(|f| f.uint(5)).unwrap_or(0),
        value_list: f8.as_ref().and_then(|f| f.uint(6)).map(|v| v as u32),
        // LAY-02 v1.13 §2.11: a field object without 8.1 has the defaults.
        field_flags: f8
            .as_ref()
            .map_or(0, |f| f.uint(1).unwrap_or(field_flags::FO_DEFAULT)),
        input_method: f8.as_ref().and_then(|f| f.uint(4)),
        keyboard: f8.as_ref().and_then(|f| f.uint(7)),
        // Tab panels keep their label in `text`.
        label: if o.kind == kind::TAB_PANEL {
            None
        } else {
            src(&o.label)
        },
        portal,
        // Without options stored, the rows can be deleted (🔸).
        portal_flags: r
            .block(15)
            .map_or(0, |p| p.int(3).unwrap_or(portal_flags::ALLOW_DELETE)),
        portal_sort: o
            .sort
            .iter()
            .flatten()
            .filter(|_| portal.is_some())
            .map(crate::graph::SortKey::read)
            .collect(),
        portal_filter: portal.and_then(|_| src(&o.filter)),
        tab: o.tab.map(|(a, b)| (a as u32, b as u32)),
        button_raw: r.bytes(16).map(<[u8]>::to_vec),
        picture: sub(o, 10)
            .filter(|_| o.kind == kind::GRAPHIC)
            .and_then(|g| g.uint(1))
            .map(|v| v as u32),
        button: r
            .bytes(16)
            .and_then(|b| crate::scripts::button_action(b, params()))
            .or_else(|| crate::scripts::legacy_button_action(r.bytes(12)?, params())),
        tooltip: calc(3),
        acc_title: calc(4),
        acc_help: calc(5),
        placeholder: calc(6),
        entry_calc: calc(146),
        hide: src(&o.hide),
        text_calcs: o.text_calcs.iter().map(source).collect(),
        format: o.format.as_deref().and_then(crate::formats::Format::parse),
        conditions: o
            .conditions
            .iter()
            .map(|c| Condition {
                op: fmstore::layouts::Effects::decode(&c.effects).map_or(0, |e| e.operator),
                calc: src(&c.calc),
                value1: c.text.clone(),
                value2: c.second.clone(),
                format: c.effects.clone(),
            })
            .collect(),
        url: external
            .filter(|e| e.0 == WEB_VIEWER)
            .and_then(|_| src(&o.address)),
        external,
        popover: sub(o, 17)
            .and_then(|x| x.uint(3))
            .or_else(|| sub(o, 18).and_then(|x| x.uint(4))),
        popover_side: sub(o, 18).and_then(|x| x.uint(3)).unwrap_or(0),
        flags: [18, 19, 20, 21]
            .iter()
            .find_map(|f| sub(o, *f).and_then(|x| x.uint(1)))
            .unwrap_or(0),
        selected: sub(o, 21).and_then(|x| x.uint(2)),
        label_key: o.label_key().map(u64::from),
        // Buttons: field 16; popover buttons: field 17, the same numbers.
        icon: sub(o, 16).or_else(|| sub(o, 17)).and_then(|b| {
            Some(Icon {
                picture: b.uint(4)? as u32,
                size: b.uint(5).unwrap_or(16) as u32,
                position: b.uint(6).unwrap_or(0) as u32,
            })
        }),
        ..Default::default()
    }
}

/// [`Layout::table`], without the sizes no table has.
fn table_of(t: &fmstore::layouts::TableView) -> Table {
    let sizes = fmstore::layouts::COLUMN_WIDTHS;
    let size = |x: f64| sizes.contains(&x).then_some(x);
    let column = |o: &fmstore::layouts::Object| {
        let (f, b) = (o.field?.field, o.bounds?);
        let column = Column {
            field: (f.occurrence & 0xFFF, f.field),
            width: size(b.right - b.left).filter(|_| f.field != 0)?,
            hidden: o.flags & fmstore::layouts::HIDDEN_COLUMN != 0,
            added: o.flags & fmstore::layouts::ADDED_COLUMN != 0,
            style_raw: object_style(o, o.record.bytes(5).unwrap_or_default()),
        };
        Some((b.left, column))
    };
    let all = t
        .objects
        .stacking
        .iter()
        .filter_map(|id| t.objects.get(*id));
    let mut columns: Vec<_> = all.filter_map(column).collect();
    // (A hidden one starts where the next one does.)
    columns.sort_by(|a, b| a.0.total_cmp(&b.0).then(b.1.hidden.cmp(&a.1.hidden)));
    let high = |kind| {
        let part = t.parts.iter().find(|p| p.kind() == Some(kind))?;
        size(part.height()?)
    };
    Table {
        columns: columns.into_iter().map(|c| c.1).collect(),
        heights: high(part::HEADER).zip(high(part::BODY)),
    }
}

/// The layouts, folders and separators in the catalog's display order
/// (LAY-01 §2.1 `04/01/03`); entries missing from it follow by id. Read
/// by `fmstore::layouts::read_layout_catalog`, plus [`Extra`].
pub fn layouts(file: &File) -> Result<Vec<Layout>, Error> {
    let cat = fmstore::layouts::read_layout_catalog(file.bytes())
        .map_err(|e| Error::Layout(format!("layouts: {e:?}")))?;
    let mut extra = extras(file)?;
    for c in cat
        .triggers
        .values()
        .flatten()
        .filter_map(|t| t.param.as_ref())
    {
        crate::save::keep_exec(&c.source, &c.exec);
    }
    let (mut triggers, mut object_triggers) = crate::triggers::split(cat.triggers);
    let mut out: Vec<Layout> = Vec::new();
    for (id, e) in &cat.entries {
        let id = *id;
        let x = extra.remove(&id);
        let header = e.props.as_deref().and_then(Msg::parse).unwrap_or_default();
        let margins = header.msg(12).unwrap_or_default();
        let objs = cat.objects.get(&id);
        let mut objects: Vec<LayoutObject> = objs
            .iter()
            .flat_map(|l| &l.objects)
            .map(|o| object_of(o, x.as_ref()))
            .collect();
        for o in objects.iter_mut() {
            o.triggers = object_triggers.remove(&(id, o.id)).unwrap_or_default();
        }
        // Containers list their direct children (field 6, LAY-02 §2.8,
        // and a portal's first object); layouts without such lists fall
        // back to the geometry (🔸 BaseCraft's own).
        let kids: BTreeMap<u64, u64> = objs
            .iter()
            .flat_map(|l| &l.objects)
            .flat_map(|o| {
                o.record.all(6).filter_map(move |v| match v {
                    fmstore::layouts::Value::Int(c) => Some((*c, u64::from(o.id))),
                    _ => None,
                })
            })
            .collect();
        if kids.is_empty() {
            let top = objs
                .iter()
                .flat_map(|l| &l.stacking)
                .map(|i| u64::from(*i))
                .collect();
            link_parents(&mut objects, &top);
        } else {
            for o in objects.iter_mut() {
                o.parent = kids.get(&o.id).copied();
            }
        }
        bound_nesting(&mut objects);
        let stacking: Vec<u64> = objs
            .iter()
            .flat_map(|l| &l.stacking)
            .map(|i| u64::from(*i))
            .collect();
        // Records left behind: in no container, not stacked, and marked so.
        // They are on no part ([`encode_objects`] keeps them in the file),
        // even once every other object is deleted.
        let left = |o: &&LayoutObject| {
            o.parent.is_none() && o.options & LEFT_BEHIND != 0 && !stacking.contains(&o.id)
        };
        let mut gone: std::collections::BTreeSet<u64> =
            objects.iter().filter(left).map(|o| o.id).collect();
        // With what they contain.
        loop {
            let before = gone.len();
            let inside = |o: &&LayoutObject| o.parent.is_some_and(|p| gone.contains(&p));
            let more: Vec<u64> = objects.iter().filter(inside).map(|o| o.id).collect();
            gone.extend(more);
            if gone.len() == before {
                break;
            }
        }
        objects.retain(|o| !gone.contains(&o.id));
        // A container's list (field 6) is its contents back to front, as
        // the stacking order is: siblings go front first. Panels and
        // segments ([`in_order`]) are first to last in both. Tabs go by
        // their place (14.2), the same order but in the files of BaseCraft
        // 0.1.4 and before, which listed them last to first.
        if !stacking.is_empty() {
            let at: BTreeMap<u64, i64> = objs
                .iter()
                .flat_map(|l| &l.objects)
                .flat_map(|o| {
                    o.record
                        .all(6)
                        .filter_map(|v| match v {
                            fmstore::layouts::Value::Int(c) => Some(*c),
                            _ => None,
                        })
                        .zip(1..)
                        .map(|(c, i)| (c, if in_order(o.kind) { i } else { -i }))
                })
                .collect();
            objects.sort_by_key(|o| {
                let tab = o.tab.filter(|_| o.kind == kind::TAB_PANEL);
                let i = at.get(&o.id).copied().unwrap_or(0);
                (tab.map_or(i, |t| i64::from(t.0)), i)
            });
        }
        let objects = front_to_back(objects, &stacking);
        let held = |k: u32| -> Vec<u8> {
            let parts = x.iter().flat_map(|x| &x.held).filter(|p| p.0.0 == k);
            parts.flat_map(|p| p.1.iter().copied()).collect()
        };
        out.push(Layout {
            id,
            name: e.name.clone(),
            table_occurrence: header.uint(2).unwrap_or(0),
            width: header.f64(8).unwrap_or(0.0),
            theme: e.theme.unwrap_or(0),
            style_raw: header.bytes(5).unwrap_or_default().to_vec(),
            css_raw: header.bytes(7).unwrap_or_default().to_vec(),
            guides: x.as_ref().map(|x| x.guides.clone()).unwrap_or_default(),
            styles_raw: held(33),
            names_raw: held(23),
            parts: e
                .parts
                .iter()
                .flatten()
                .zip(1..)
                .map(|(p, n)| part_of(n, p))
                .collect(),
            objects,
            tab_order: objs
                .iter()
                .flat_map(|l| &l.tab_order)
                .map(|i| u64::from(*i))
                .collect(),
            options: e.f1,
            flags: e.f0,
            menu_set: header.uint(3).unwrap_or(0),
            columns: header.uint(11).unwrap_or(2),
            column_width: header.f64(10).unwrap_or(0.0),
            // LAY-11 §2.4.1: with none stored, the print setup's.
            margins: [1, 2, 3, 4].map(|f| margins.f64(f).unwrap_or(12.0)),
            triggers: triggers.remove(&id).unwrap_or_default(),
            table: cat.tables.get(&id).map(table_of).unwrap_or_default(),
        });
    }
    let rank: BTreeMap<u32, usize> = cat
        .header
        .order
        .values()
        .enumerate()
        .map(|(i, id)| (*id, i))
        .collect();
    out.sort_by_key(|l| (rank.get(&l.id).copied().unwrap_or(usize::MAX), l.id));
    // Charts (CHT-01, CHT-02) through `fmstore::charts`.
    for l in &mut out {
        if !l
            .objects
            .iter()
            .any(|o| o.external.is_some_and(|e| e.0 == CHART))
        {
            continue;
        }
        for c in fmstore::charts::read_charts(file.bytes(), l.id).unwrap_or_default() {
            if let Some(o) = l
                .objects
                .iter_mut()
                .find(|o| o.id == u64::from(c.object.id))
            {
                o.chart = Some(Box::new(c));
            }
        }
    }
    Ok(out)
}

impl LayoutObject {
    /// Character runs of a text object ([`char_runs`]).
    pub fn char_runs(&self) -> Vec<(usize, CharStyle)> {
        self.text_runs
            .iter()
            .find(|r| r.0 == 1)
            .map(|r| char_runs(&r.1))
            .unwrap_or_default()
    }

    /// Alignment of each paragraph of a text object ([`paragraph_aligns`]).
    pub fn paragraph_aligns(&self) -> Vec<u8> {
        let runs = self
            .text_runs
            .iter()
            .find(|r| r.0 == 2)
            .map(|r| paragraph_runs(&r.1))
            .unwrap_or_default();
        paragraph_aligns(self.text.as_deref().unwrap_or(""), &runs)
    }
}

/// Bounds message `{1 top, 2 left, 3 bottom, 4 right}` (doubles), patched
/// over `old` so that other fields stay.
fn bounds_msg(old: MsgBuf, b: &Bounds) -> MsgBuf {
    let mut m = old;
    for (f, v) in [(1, b.top), (2, b.left), (3, b.bottom), (4, b.right)] {
        m.set(f, Field::F64(v));
    }
    m
}

/// Button message field 3 (the step): `{1 id, 2 arg, 3 options, 4 the
/// 14-byte inline block}`, see [`crate::scripts::button_action`].
fn step_msg(old: MsgBuf, s: &crate::scripts::Step) -> MsgBuf {
    let mut m = old;
    // Typed parameters into the options (0x4000: a calculation attached).
    let mut s = s.clone();
    s.sync();
    let mut block = s.raw.get(6..20).unwrap_or_default().to_vec();
    block.resize(14, 0);
    m.set(1, Field::Varint(s.id as u64));
    m.set(2, Field::Varint(s.arg as u64));
    m.set(3, Field::Varint(s.options as u64));
    m.set(4, Field::Bytes(block));
    m
}

/// Whether what a container of kind `kind` lists in field 6 is in reading
/// order (LAY-02 §2.8: a tab or slide control's panels, a button bar's
/// segments), not back to front.
pub fn in_order(kind: u64) -> bool {
    matches!(
        kind,
        kind::TAB_CONTROL | kind::SLIDE_CONTROL | kind::BUTTON_BAR
    )
}

/// Front panel of a tab or slide control: the user's choice, else the
/// default one, else its first panel. A panel it no longer has is not one.
pub fn front_panel(l: &Layout, tc: &LayoutObject, chosen: &BTreeMap<u64, u64>) -> Option<u64> {
    let ps = panels(l, tc.id);
    let known = [chosen.get(&tc.id).copied(), tc.active_child];
    let mut known = known.into_iter().flatten();
    known
        .find(|p| ps.contains(p))
        .or_else(|| ps.first().copied())
}

/// The panels of tab or slide control `tc`, in their order.
pub fn panels(l: &Layout, tc: u64) -> Vec<u64> {
    let mut v: Vec<u64> = l
        .objects
        .iter()
        .filter(|x| x.parent == Some(tc) && matches!(x.kind, kind::TAB_PANEL | kind::SLIDE_PANEL))
        .map(|x| x.id)
        .collect();
    v.sort_unstable();
    v
}

/// Field-object message (object field 8): `{2 {1 TO, 2 field, 3 repetition},
/// 3 repetitions shown, 5 display, 6 value list}`.
fn field_msg(old: MsgBuf, o: &LayoutObject) -> MsgBuf {
    let mut m = old;
    if let Some((to, field, rep)) = o.field {
        let mut r = m.msg(2);
        r.set(1, Field::Varint(to));
        r.set(2, Field::Varint(field));
        r.set(3, Field::Varint(rep));
        m.set_msg(2, &r);
    }
    if o.field_flags != 0 {
        m.set(1, Field::Varint(o.field_flags));
    }
    if o.repetitions != 0 {
        m.set(3, Field::Varint(o.repetitions));
    }
    if let Some(v) = o.input_method {
        m.set(4, Field::Varint(v));
    }
    m.set(5, Field::Varint(o.display));
    if let Some(v) = o.keyboard {
        m.set(7, Field::Varint(v));
    }
    match o.value_list {
        Some(v) => m.set(6, Field::Varint(v as u64)),
        None => m.remove(6),
    }
    m
}

/// Replaces every occurrence of the repeated varint `field` with `values`,
/// where the first one was (or before the first higher field).
fn set_repeated(m: &mut MsgBuf, field: u32, values: &[u64]) {
    let at =
        m.0.iter()
            .position(|(f, _)| *f >= field)
            .unwrap_or(m.0.len());
    m.remove(field);
    for (i, v) in values.iter().enumerate() {
        m.0.insert(at + i, (field, Field::Varint(*v)));
    }
}

/// The ids a record's field 6 lists.
fn listed(m: &MsgBuf) -> Vec<u64> {
    let ids = m.0.iter().filter_map(|f| match f {
        (6, Field::Varint(c)) => Some(*c),
        _ => None,
    });
    ids.collect()
}

/// Tab control field 13.5 (the front panel, XML `default`): `front` when it
/// is one of `panels`, else kept when it still is, else the first. Returns
/// whether it changed.
fn set_front_panel(m: &mut MsgBuf, panels: &[u64], front: Option<u64>) -> bool {
    let mut t = m.msg(13);
    let cur = match t.get(5) {
        Some(Field::Varint(v)) => Some(*v),
        _ => None,
    };
    let own = |c: &u64| panels.contains(c);
    let want = front.filter(own).or(cur.filter(own));
    let Some(want) = want.or(panels.first().copied()) else {
        return false;
    };
    if cur == Some(want) {
        return false;
    }
    t.set(5, Field::Varint(want));
    m.set_msg(13, &t);
    true
}

/// Portal message (object field 15): `{1: 0, 2 TO, 3 options, 5 first row,
/// 6 rows (double), 7: 1}`, patched over `old`.
fn portal_msg(old: MsgBuf, (to, rows, first): (u64, u32, u32), flags: u64) -> MsgBuf {
    let mut m = old;
    if m.0.is_empty() {
        // As in the templates' portals.
        m.set(1, Field::Varint(0));
    }
    m.set(3, Field::Varint(flags));
    m.set(2, Field::Varint(to));
    m.set(5, Field::Varint(first as u64));
    m.set(6, Field::F64(rows as f64));
    if m.get(7).is_none() {
        m.set(7, Field::Varint(1));
    }
    m
}

/// Re-encodes one object message, patching only what differs between
/// `old` and `new`; an unchanged object keeps its exact bytes. `children`
/// is the new list of direct children (field 6) when it changed.
pub fn patch_object(
    raw: &[u8],
    old: &LayoutObject,
    new: &LayoutObject,
    children: Option<&[u64]>,
) -> Vec<u8> {
    let Some(mut m) = MsgBuf::parse(raw) else {
        return raw.to_vec();
    };
    let mut changed = false;
    if new.kind != old.kind {
        m.set(1, Field::Varint(new.kind));
        changed = true;
    }
    if effective_options(new) != effective_options(old) {
        m.set(3, Field::Varint(effective_options(new)));
        changed = true;
    }
    if let Some(c) = children {
        set_repeated(&mut m, 6, c);
        changed = true;
    }
    if new.kind == kind::TAB_CONTROL && (children.is_some() || new.active_child != old.active_child)
    {
        let panels = listed(&m);
        changed |= set_front_panel(&mut m, &panels, new.active_child);
    }
    if new.tab != old.tab
        && let Some((x, w)) = new.tab
    {
        let mut t = m.msg(14);
        t.set(2, Field::Varint(x as u64));
        t.set(3, Field::Varint(w as u64));
        m.set_msg(14, &t);
        changed = true;
    }
    if (new.portal, new.portal_flags) != (old.portal, old.portal_flags)
        && let Some(p) = new.portal
    {
        let pm = portal_msg(m.msg(15), p, new.portal_flags);
        m.set_msg(15, &pm);
        changed = true;
    }
    if new.bounds != old.bounds {
        let b = bounds_msg(m.msg(4), &new.bounds);
        m.set_msg(4, &b);
        changed = true;
    }
    if new.style_raw != old.style_raw {
        m.set(5, Field::Bytes(new.style_raw.clone()));
        changed = true;
    }
    if new.label_key != old.label_key {
        set_label_key(&mut m, new.label_key);
        changed = true;
    }
    let f8 = |o: &LayoutObject| {
        (
            o.field,
            o.display,
            o.value_list,
            o.field_flags,
            o.input_method,
            o.keyboard,
            o.repetitions,
        )
    };
    if f8(new) != f8(old) {
        let mut f = field_msg(m.msg(8), new);
        // LAY-02 v1.13 X22: every option cleared is stored as 0 (a new
        // object's 0 means "the prototype's", so only here).
        if new.field_flags == 0 {
            f.set(1, Field::Varint(0));
        }
        m.set_msg(8, &f);
        changed = true;
    }
    if (
        new.external,
        new.popover,
        new.popover_side,
        new.flags,
        new.selected,
        new.picture,
    ) != (
        old.external,
        old.popover,
        old.popover_side,
        old.flags,
        old.selected,
        old.picture,
    ) {
        kind_fields(&mut m, new);
        changed = true;
    }
    if new.button != old.button {
        match &new.button {
            Some(s) => {
                let mut b = m.msg(16);
                let st = step_msg(b.msg(3), s);
                b.set_msg(3, &st);
                m.set_msg(16, &b);
            }
            None => m.remove(16),
        }
        changed = true;
    }
    // A button's (field 16) is written by `fmstore` ([`crate::save`]).
    if new.kind == kind::POPOVER_BUTTON && new.icon != old.icon && m.get(17).is_some() {
        let mut b = m.msg(17);
        icon_fields(&mut b, new.icon.as_ref());
        m.set_msg(17, &b);
        changed = true;
    }
    if new.kind == 2
        && (new.text != old.text
            || new.text_flags != old.text_flags
            || new.text_calcs != old.text_calcs)
    {
        changed |= set_merge_bit(&mut m, new);
    }
    if changed { m.encode() } else { raw.to_vec() }
}

/// Popover button fields 17.4–6 (FileMaker Server's XML prints 17.6 as
/// the popover button's `IconData type`) ([`Icon`]): picture, size and
/// label position; without an icon the size stays and the position is 0.
/// Fields stay in ascending order, as FileMaker writes them. A button's
/// 16.4–6 go through `fmstore::layouts::set_button_icon` (LAY-10).
fn icon_fields(b: &mut MsgBuf, icon: Option<&Icon>) {
    match icon {
        Some(i) => {
            b.set(4, Field::Varint(i.picture as u64));
            b.set(5, Field::Varint(i.size as u64));
            b.set(6, Field::Varint(i.position as u64));
        }
        None => {
            b.remove(4);
            b.set(6, Field::Varint(0));
        }
    }
    b.0.sort_by_key(|f| f.0);
}

/// Text options (field 7.1) bit 0x8 (LAY-09 v1.5 §2.5): the text holds
/// placeholders (merge fields, variables, symbols), replaced only with the
/// bit ([`LayoutObject::live_text`]). [`LayoutObject::text_flags`] is
/// written as it is; without it, the bit follows the text and the other
/// bits are kept (🔸 `02`). Returns whether the message changed.
fn set_merge_bit(m: &mut MsgBuf, o: &LayoutObject) -> bool {
    let mut t = m.msg(7);
    let cur = match t.get(1) {
        Some(Field::Varint(v)) => *v,
        _ => 2,
    };
    let calc = fmstore::layouts::TEXT_CALC;
    let text = o.text.as_deref().unwrap_or_default();
    let want = match o.text_flags {
        Some(f) => f,
        None if !o.text_calcs.is_empty() => cur | 8 | calc,
        None if fmstore::merge::has_stored_placeholder(text) => cur & !calc | 8,
        None => cur & !(8 | calc),
    };
    if t.get(1).is_some() && want == cur {
        return false;
    }
    t.set(1, Field::Varint(want));
    m.set_msg(7, &t);
    true
}

/// Options with the bits FileMaker keeps in step with the object's node:
/// [`HAS_CONDITIONS`], [`HAS_TOOLTIP`] and [`HAS_HIDE`].
pub fn effective_options(o: &LayoutObject) -> u64 {
    let mut v = o.options & !(HAS_CONDITIONS | HAS_TOOLTIP | HAS_HIDE);
    if o.hide.is_some() {
        v |= HAS_HIDE;
    }
    if !o.conditions.is_empty() {
        v |= HAS_CONDITIONS;
    }
    if o.tooltip.is_some() {
        v |= HAS_TOOLTIP;
    }
    v
}

/// The fields of popover buttons (17), popovers (18), slide controls (19),
/// slide panels (20), button bars (21) and external objects (11), as
/// FileMaker writes them for new objects (Insert menu, FileMaker Pro 26).
fn kind_fields(m: &mut MsgBuf, o: &LayoutObject) {
    let set1 = |m: &mut MsgBuf, f: u32, extra: &[(u32, u64)]| {
        let mut x = m.msg(f);
        x.set(1, Field::Varint(o.flags));
        for (k, v) in extra {
            x.set(*k, Field::Varint(*v));
        }
        m.set_msg(f, &x);
    };
    match o.kind {
        // LAY-02 §2.2, LAY-14 §2.1: lines and graphic shapes repeat
        // their kind in field 9, `{1: kind, 2: 0}`.
        4..=7 => {
            let mut x = m.msg(9);
            x.set(1, Field::Varint(o.kind));
            if x.get(2).is_none() {
                x.set(2, Field::Varint(0));
            }
            m.set_msg(9, &x);
        }
        // LAY-13 §2.2: a picture, field 10 = [1: its entry in the file's
        // picture store, 2: 3, 3: 0] (🔸 10.2 and 10.3 as observed).
        kind::GRAPHIC => {
            if let Some(p) = o.picture {
                let mut x = m.msg(10);
                x.set(1, Field::Varint(p as u64));
                if x.get(2).is_none() {
                    x.set(2, Field::Varint(3));
                }
                if x.get(3).is_none() {
                    x.set(3, Field::Varint(0));
                }
                m.set_msg(10, &x);
            }
        }
        kind::POPOVER_BUTTON => {
            let mut x = m.msg(17);
            if x.0.is_empty() {
                x = MsgBuf(vec![
                    (1, Field::Varint(0)),
                    (2, Field::Varint(2)),
                    (3, Field::Varint(0)),
                    (5, Field::Varint(12)),
                    (6, Field::Varint(0)),
                ]);
            }
            x.set(3, Field::Varint(o.popover.unwrap_or(0)));
            icon_fields(&mut x, o.icon.as_ref());
            m.set_msg(17, &x);
        }
        kind::POPOVER => {
            let link = [(3, o.popover_side), (4, o.popover.unwrap_or(0))];
            set1(m, 18, &link);
        }
        kind::SLIDE_CONTROL => set1(m, 19, &[]),
        kind::SLIDE_PANEL => set1(m, 20, &[]),
        kind::BUTTON_BAR => {
            set1(m, 21, &[]);
            let mut x = m.msg(21);
            match o.selected {
                Some(s) => x.set(2, Field::Varint(s)),
                None => x.remove(2),
            }
            m.set_msg(21, &x);
        }
        kind::EXTERNAL => {
            if let Some((ty, flags)) = o.external {
                let mut x = m.msg(11);
                x.set(1, Field::Varint(ty));
                if x.get(2).is_none() {
                    x.set(2, Field::Varint(0));
                }
                x.set(3, Field::Varint(flags));
                m.set_msg(11, &x);
            }
        }
        _ => {}
    }
}

/// Field 51 (LAY-06 v1.6 §2.5): the label's id, none without one.
fn set_label_key(m: &mut MsgBuf, label: Option<u64>) {
    match label {
        Some(k) => m.set(51, Field::Varint(k)),
        None => m.remove(51),
    }
}

/// Message of a new object, built on `proto` (an existing object of the
/// same kind and style type, whose unknown fields FileMaker expects) or
/// from scratch.
pub fn new_object(proto: Option<&[u8]>, o: &LayoutObject, children: &[u64]) -> Vec<u8> {
    let from_scratch = proto.is_none();
    let mut m = proto.and_then(MsgBuf::parse).unwrap_or_default();
    // Container links, portal setup and actions belong to the prototype.
    m.remove(6);
    let proto_portal = m.msg(15);
    m.remove(15);
    m.set(1, Field::Varint(o.kind));
    m.set(2, Field::Varint(o.id));
    // Its own, never the prototype's: without any anchor the object is
    // centred (LAY-06 §2.4).
    m.set(3, Field::Varint(effective_options(o)));
    let b = bounds_msg(m.msg(4), &o.bounds);
    m.set_msg(4, &b);
    if o.style_raw.is_empty() {
        // Groups have no style.
        m.remove(5);
    } else {
        m.set(5, Field::Bytes(o.style_raw.clone()));
    }
    set_repeated(&mut m, 6, children);
    if o.field.is_some() {
        let mut f = m.msg(8);
        if f.0.is_empty() {
            // Options and display flags of the templates' edit boxes.
            f = MsgBuf(vec![
                (1, Field::Varint(1179872)),
                (2, Field::Bytes(Vec::new())),
                (3, Field::Varint(1)),
                (4, Field::Varint(0)),
                (5, Field::Varint(0)),
                (7, Field::Varint(1)),
                (8, Field::Varint(1)),
            ]);
        }
        let mut f = field_msg(f, o);
        if o.repetitions == 0 {
            // Not given: one (LAY-13 §2), never the prototype's.
            f.set(3, Field::Varint(1));
        }
        m.set_msg(8, &f);
    } else {
        m.remove(8);
    }
    if let Some(p) = o.portal {
        let pm = portal_msg(proto_portal, p, o.portal_flags);
        m.set_msg(15, &pm);
    }
    if from_scratch {
        match o.kind {
            // Text options, as on the templates' text objects.
            2 => m.set_msg(7, &MsgBuf(vec![(1, Field::Varint(2))])),
            // Tab control: {1 options, 2, 3 tab width, 5 front panel}.
            11 => m.set_msg(
                13,
                &MsgBuf(vec![
                    (1, Field::Varint(264)),
                    (2, Field::Varint(0)),
                    (3, Field::Varint(45)),
                    (5, Field::Varint(children.first().copied().unwrap_or(0))),
                ]),
            ),
            _ => {}
        }
    }
    if o.kind == 2 {
        set_merge_bit(&mut m, o);
    }
    if o.kind == 11 {
        // The front panel must be one of its own: FileMaker does not draw a
        // tab control whose front panel is missing.
        set_front_panel(&mut m, children, o.active_child);
    }
    if o.kind == 12 {
        // Tab panel: {1: 1, 2 tab offset, 3 tab width, 4: 0}, filled in by
        // the caller through `tab`.
        if let Some((x, w)) = o.tab {
            m.set_msg(
                14,
                &MsgBuf(vec![
                    (1, Field::Varint(1)),
                    (2, Field::Varint(x as u64)),
                    (3, Field::Varint(w as u64)),
                    (4, Field::Varint(0)),
                ]),
            );
        }
    }
    kind_fields(&mut m, o);
    // Not the prototype's label.
    set_label_key(&mut m, o.label_key);
    match &o.button {
        None if o.kind == kind::BUTTON && m.get(16).is_none() => {
            // A button without an action (a new button bar segment), as
            // FileMaker writes one: an empty step and its inline block.
            let step = MsgBuf(vec![
                (1, Field::Varint(0)),
                (2, Field::Varint(0)),
                (3, Field::Varint(0)),
                (4, Field::Bytes(vec![0; 14])),
            ]);
            let mut b = MsgBuf(vec![(1, Field::Varint(0)), (2, Field::Varint(2))]);
            b.set_msg(3, &step);
            b.set(5, Field::Varint(12));
            m.set_msg(16, &b);
        }
        None if o.kind == kind::BUTTON => {}
        Some(s) => {
            let mut b = m.msg(16);
            if b.0.is_empty() {
                // Seen on buttons: {1: 0, 2: 0, 3: step, 5: 16, 6: 0}.
                b.set(1, Field::Varint(0));
                b.set(2, Field::Varint(0));
            }
            let st = step_msg(b.msg(3), s);
            b.set_msg(3, &st);
            if b.get(5).is_none() {
                b.set(5, Field::Varint(16));
            }
            m.set_msg(16, &b);
        }
        None => m.remove(16),
    }
    m.encode()
}

/// The object list message of `new`, re-encoded from the list `blob` of
/// `old` (the same objects: adding, deleting, moving and resizing are
/// `fmstore`'s, LAY-02 v1.9 §2.10): each record patched where the object
/// changed ([`patch_object`]), in their stored order; the stacking order
/// (field 1) in `new`'s list order ([`front_to_back`]); the other fields
/// as they are. Unchanged objects keep their bytes, so
/// `encode_objects(b, l, l) == b` (but for tabs listed backwards).
pub fn encode_objects(blob: &[u8], old: &Layout, new: &Layout) -> Vec<u8> {
    let top = MsgBuf::parse(blob).unwrap_or_default();
    let raws: BTreeMap<u64, &[u8]> = top
        .0
        .iter()
        .filter_map(|(f, v)| match (f, v) {
            (2, Field::Bytes(b)) => Some((Msg::parse(b)?.uint(2).unwrap_or(0), b.as_slice())),
            _ => None,
        })
        .collect();
    let olds: BTreeMap<u64, &LayoutObject> = old.objects.iter().map(|o| (o.id, o)).collect();
    // A container's contents (field 6), as [`layouts`] reads them: panels
    // and segments in order, others back to front.
    let children = |l: &Layout, o: &LayoutObject| -> Vec<u64> {
        let inside = l.objects.iter().filter(|c| c.parent == Some(o.id));
        let mut v: Vec<u64> = inside.map(|c| c.id).collect();
        if !in_order(o.kind) {
            v.reverse();
        }
        v
    };
    let news: BTreeMap<u64, &LayoutObject> = new.objects.iter().map(|o| (o.id, o)).collect();
    let record_id = |v: &Field| match v {
        Field::Bytes(b) => Msg::parse(b).map(|m| m.uint(2).unwrap_or(0)),
        _ => None,
    };
    // The stacking order (field 1) follows `new`'s list, front to back
    // (an Arrange command), into the same slots.
    let place: BTreeMap<u64, usize> = new
        .objects
        .iter()
        .enumerate()
        .map(|(i, o)| (o.id, i))
        .collect();
    let mut stack: Vec<u64> = top
        .0
        .iter()
        .filter_map(|(f, v)| match (f, v) {
            (1, Field::Varint(id)) => Some(*id),
            _ => None,
        })
        .collect();
    stack.sort_by_key(|id| std::cmp::Reverse(place.get(id).copied().map_or(usize::MAX, |p| p + 1)));
    let mut stack = stack.into_iter();
    // The records in their stored order, each patched where it changed.
    let mut out = MsgBuf::default();
    for (f, v) in &top.0 {
        match f {
            1 if matches!(v, Field::Varint(_)) => {
                if let Some(id) = stack.next() {
                    out.0.push((1, Field::Varint(id)));
                }
            }
            2 => {
                // Not read as an object: kept.
                let Some(id) = record_id(v).filter(|id| olds.contains_key(id)) else {
                    out.0.push((*f, v.clone()));
                    continue;
                };
                let (Some(raw), Some(prev), Some(o)) =
                    (raws.get(&id), olds.get(&id), news.get(&id))
                else {
                    continue;
                };
                let kids = children(new, o);
                // Tabs: against the record's own list, which 0.1.4 and
                // before wrote backwards ([`layouts`]).
                let was = match o.kind {
                    kind::TAB_CONTROL => listed(&MsgBuf::parse(raw).unwrap_or_default()),
                    _ => children(old, prev),
                };
                let changed = (kids != was).then_some(kids.as_slice());
                out.0
                    .push((2, Field::Bytes(patch_object(raw, prev, o, changed))));
            }
            _ => out.0.push((*f, v.clone())),
        }
    }
    out.encode()
}

/// Part `old`'s stored block (LAY-01 §2.3) with the fields `new` changes:
/// type (1), options (2, 3), top (4), height (5), sort field (6), style
/// (10, 🔸); the others kept.
pub fn part_block(
    mut b: fmstore::layouts::Block,
    old: &Part,
    new: &Part,
) -> fmstore::layouts::Block {
    use fmstore::layouts::Value;
    if old.kind != new.kind {
        b.set(1, Value::Int(new.kind));
    }
    if old.options != new.options {
        b.set(2, Value::Int(new.options));
    }
    if old.every != new.every {
        b.set(3, Value::Int(new.every));
    }
    if old.top != new.top {
        b.set(4, Value::Float(new.top));
    }
    if old.height != new.height {
        b.set(5, Value::Float(new.height));
    }
    if old.break_field != new.break_field {
        b.0.retain(|f| f.0 != 6);
        if let Some((to, f)) = new.break_field {
            b.set(6, Value::Bytes(break_field_bytes(to, f)));
        }
    }
    if old.style_raw != new.style_raw {
        b.set(10, Value::Bytes(new.style_raw.clone()));
    }
    b
}

/// The style of a new part of `kind`: its type alone, so the theme's own
/// look for that part shows.
pub fn new_part_style(kind: u64) -> Vec<u8> {
    use fmstore::layouts::{Block, Value};
    Block(vec![(3, Value::Int(u64::from(part_style_type(kind))))]).encode()
}

/// The block of a new part: LAY-01's fields 1–5 (`fmstore::layouts::Part::new`
/// with its options), the sort field, then 🔸 BaseCraft's style fields as
/// FileMaker writes them (10 = the style, 11 = the alternate-row style).
pub fn new_part_block(p: &Part) -> fmstore::layouts::Block {
    use fmstore::layouts::{Block, Value};
    let ty = u64::from(part_style_type(p.kind));
    let mut b = fmstore::layouts::Part::new(p.kind, p.top, p.height)
        .with_options(p.options)
        .with_every(p.every)
        .block;
    if let Some((to, f)) = p.break_field {
        b.set(6, Value::Bytes(break_field_bytes(to, f)));
    }
    let style = if p.style_raw.is_empty() {
        new_part_style(p.kind)
    } else {
        p.style_raw.clone()
    };
    b.set(10, Value::Bytes(style));
    let alt = if p.kind == part::BODY { 35 } else { ty };
    b.set(11, Value::Bytes(Block(vec![(3, Value::Int(alt))]).encode()));
    b
}

#[cfg(test)]
mod option_bit_tests {
    use super::{field_flags, web};

    /// Option values FileMaker Pro 26 wrote as each checkbox was toggled.
    #[test]
    fn bits_match_filemaker() {
        let all = web::INTERACTION | web::FIND_MODE | web::PROGRESS_BAR | web::STATUS;
        assert_eq!(0x8000 | all | web::JAVASCRIPT, 0x804F);
        assert_eq!(0x804C | web::NO_ENCODE_URL, 0x806C);
        assert_eq!(0x800D & web::NO_ENCODE_URL, 0, "a new viewer encodes URLs");
        assert_eq!(0xA0421 & !field_flags::OTHER, 0xA0420);
        assert_eq!(0xA0421 | field_flags::EDIT_VALUES, 0xA0429);
    }

    /// PRN-01 v1.3 PR07: the body `4,2,5` (break after 5 occurrences)
    /// and a title header `0,0,0`, written and patched in fields 1–3.
    #[test]
    fn part_options_and_title_types() {
        use super::{Part, new_part_block, part, part_block};
        let body = Part {
            kind: part::BODY,
            options: 2,
            every: 5,
            height: 44.0,
            ..Default::default()
        };
        let b = new_part_block(&body);
        assert_eq!((b.int(1), b.int(2), b.int(3)), (Some(4), Some(2), Some(5)));
        let title = Part {
            kind: part::TITLE_HEADER,
            ..Default::default()
        };
        let raw = new_part_block(&title);
        assert_eq!(raw.int(1), Some(0));
        // The style a new part shows in Layout mode is the one it is saved with.
        let styled = Part {
            style_raw: super::new_part_style(title.kind),
            ..title.clone()
        };
        assert_eq!(new_part_block(&styled), raw);
        let footer = Part {
            kind: part::TITLE_FOOTER,
            options: 320,
            ..title.clone()
        };
        let m = part_block(raw, &title, &footer);
        assert_eq!((m.int(1), m.int(2)), (Some(8), Some(320)));
    }
}

#[cfg(test)]
mod guide_tests {
    use super::{Guide, decode_guides, encode_guides};

    /// LAY-14 §2.5 example and G12: a horizontal guide at y = 543 and a
    /// vertical one at x = 955; no guide is `00 00`.
    #[test]
    fn g12_key_16_bytes() {
        let hex = "0002 01 00000000 4080F80000000000 02 00000000 408DD80000000000";
        let b: Vec<u8> = hex
            .replace(' ', "")
            .as_bytes()
            .chunks(2)
            .map(|c| u8::from_str_radix(std::str::from_utf8(c).unwrap(), 16).unwrap())
            .collect();
        let g = [
            Guide {
                vertical: false,
                at: 543.0,
            },
            Guide {
                vertical: true,
                at: 955.0,
            },
        ];
        assert_eq!(decode_guides(&b).unwrap(), g);
        assert_eq!(encode_guides(&g), b);
        assert_eq!(decode_guides(&[0, 0]).unwrap(), []);
        assert_eq!(encode_guides(&[]), [0, 0]);
        assert_eq!(decode_guides(&[0, 1, 3]), None);
    }
}

#[cfg(test)]
mod autosizing {
    use super::{Bounds, Layout, LayoutObject, Part, anchor, kind, part};

    /// LAY-06 v1.11 §2.6, A20–A24: the measured left and right edges (8 pt
    /// of window frame less) in four content areas, List view's (the third
    /// area less its 3 pt margin) across only.
    #[test]
    fn containers_as_measured() {
        let group = fmstore::layouts::OBJ_GROUP;
        let o = |id, kind, parent, right, [left, to]: [f64; 2]| LayoutObject {
            id,
            kind,
            parent,
            options: anchor::LEFT | anchor::TOP | if right { anchor::RIGHT } else { 0 },
            bounds: Bounds {
                top: 1.0,
                left,
                bottom: 21.0,
                right: to,
            },
            ..Default::default()
        };
        let mut l = Layout {
            width: 1024.0,
            parts: vec![Part {
                kind: part::BODY,
                height: 768.0,
                ..Default::default()
            }],
            objects: vec![
                o(1, kind::PORTAL, None, true, [560.0, 1000.0]),
                o(2, kind::FIELD, Some(1), true, [2.0, 202.0]),
                o(3, kind::FIELD, Some(1), false, [206.0, 301.0]),
                o(4, kind::BUTTON_BAR, None, true, [560.0, 1000.0]),
                o(5, kind::BUTTON, Some(4), false, [1.0, 147.0]),
                o(6, kind::BUTTON, Some(4), false, [147.0, 293.0]),
                o(7, kind::BUTTON, Some(4), false, [293.0, 439.0]),
                o(8, group, None, true, [560.0, 860.0]),
                o(9, kind::TEXT, Some(8), true, [0.0, 140.0]),
                o(10, kind::TEXT, Some(8), false, [160.0, 300.0]),
            ],
            ..Default::default()
        };
        l.objects[0].options |= anchor::BOTTOM;
        (l.objects[0].bounds.top, l.objects[0].bounds.bottom) = (506.0, 758.0);
        let shown = |l: &Layout, area| -> Vec<[i64; 2]> {
            let at = |o| l.absolute_in(o, area);
            let at = l.objects.iter().map(at);
            at.map(|b| [b.left as i64 + 8, b.right as i64 + 8])
                .collect()
        };
        let portal = |l: &Layout, area| {
            let b = l.absolute_in(&l.objects[0], area);
            [b.top as i64 + 8, b.bottom as i64 + 8]
        };
        for (area, right, segments, bottom) in [
            ((1367.0, 757.0), 1351, [569, 829, 1090, 1350], 766),
            ((1967.0, 757.0), 1951, [569, 1029, 1490, 1950], 766),
            ((1984.0, 1157.0), 1968, [569, 1035, 1501, 1967], 1155),
            ((1981.0, 0.0), 1965, [569, 1034, 1499, 1964], 766),
        ] {
            let [a, b, c, d] = segments;
            let dx = right - 1008;
            let want = [
                [568, right],
                [570, 770 + dx],
                [774, 869],
                [568, right],
                [a, b],
                [b, c],
                [c, d],
                [568, 868 + dx],
                [568, 708 + dx],
                [728, 868],
            ];
            assert_eq!(shown(&l, area), want, "{area:?}");
            assert_eq!(portal(&l, area), [514, bottom]);
            // The layout resized: the same, its objects still relative.
            let mut now = l.clone();
            now.resize(area);
            let at = now.objects.iter().map(|o| now.absolute(o));
            let at: Vec<_> = at
                .map(|b| [b.left as i64 + 8, b.right as i64 + 8])
                .collect();
            assert_eq!(at, want, "{area:?}");
        }
        // Members anchored right only move, the group with them or not.
        for o in &mut l.objects[7..9] {
            o.options &= !anchor::LEFT;
        }
        let at = shown(&l, (1367.0, 757.0));
        assert_eq!(at[7..], [[911, 1211], [911, 1051], [728, 868]]);
    }
}
