//! SCR-01 v1.1 (part 1): script storage, the catalog `11`.
//!
//! - [`read_scripts`] / [`read_script_header`] / [`read_script_tree`]: the
//!   entries `11/05/<id>` (scripts, folders, folder ends, separators), the
//!   header `11/01` and the display tree of `11/01/03`.
//! - [`decode_steps`] / [`encode_step`]: the 28-byte step records of `04`
//!   (§2.3) as [`Step`]; [`Step`] also carries the step's calculation
//!   parts `05/<step>/<part>` (§2.5), read by [`read_scripts`].
//! - [`set_field`], [`go_to_record`], [`set_variable`], … build the §2.4
//!   steps, and the control (SCR-10), record (SCR-14) and transaction
//!   (REC-07 v1.2 §2.6) steps; [`link_branches`] fills the block steps'
//!   jump targets.
//! - [`create_script`], [`create_folder`], [`create_separator`],
//!   [`add_steps`], [`replace_steps`].
//! - SCR-16 (window steps: [`new_window_with`], [`move_resize_window`],
//!   [`window_option`], …), SCR-20 ([`OPEN_MENU_ITEMS`], [`empty_step`]),
//!   SCR-21 ([`comment`], [`show_custom_dialog`], …; [`options_missing`])
//!   and SCH-05 v1.1 ([`open_file`], [`close_file`]: the source in
//!   [`Step::source`], `05/<step>` key `20`).
//! - SCR-15: the found-set steps; a stored sort order is [`Step::sort`]
//!   (`05/<step>/0A`) and stored find requests [`Step::requests`]
//!   (`05/<step>/06`). SCR-13: the field steps (insert, replace, relookup).
//!
//! Formula bytes are CAL-42a's source / executable forms, made and read by
//! `fmformula` (which depends on this crate, so they are opaque here).
//!
//! Choices, each 🔸 or silent in the spec:
//! - SCR-11 §2.6: bytes 0–3 are the step number as a length-prefixed
//!   [`id_value`] (`02 01 nn 00`, `03 02 80 xx`); numbers above 16 511
//!   (a 3-byte key) do not fit in 4 bytes and are refused;
//! - the 4-byte parameter is two halves: [`Step::param`] (`0001 0000` =
//!   1) and [`Step::param2`] (Set Error Capture `0000 0003`);
//! - the leftover bytes (v1.1: 4–5, 16–17, the byte after the
//!   reference's first identifier) are kept as read and zero when built;
//!   the fillers after the reference (v1.2 §2.3.1) are not checked when
//!   read and written as zeros;
//! - a reference is a field when a second identifier follows the leftover
//!   byte, else a script or layout; padded with zeros to 10 bytes, one
//!   that does not fit is refused;
//! - each step node `05/<step>` gets a `D8` (v1.1), kept when read;
//! - script and folder names follow the table name rules (SCH-01 §2.3),
//!   unique among scripts and folders; a separator or folder end only
//!   takes a name index entry whose key is free;
//! - header `20` = `04` is written on the first create; header `08` (v1.2
//!   §2.6: a digest of the script list and its full-access flags, 🔸 its
//!   formula) is never written: kept as it is. In a catalog where a
//!   script has the full-access flag, nothing is created
//!   ([`ScriptError::FullAccess`]): FileMaker would refuse the file;
//! - `05` (with `05/00`) is written only for a script that has steps;
//! - [`replace_steps`] keeps the numbers given, numbers 0 get new ones;
//!   [`add_steps`] always numbers anew;
//! - SCR-15 `06/05` (🔸 its meaning): written as observed, key `01` empty
//!   for one request, key `00` = `00000006` for more; not read back;
//! - SCR-13 v1.1 §2.1.1 Replace Field Contents' parts: `0004` « update
//!   entry options », `0005` « use entry options », `0006` « perform
//!   auto-enter options », `01` when on; `0006` is written off, as in the
//!   stored vector (V05);
//! - Insert From Index and Relookup flags were not read: chosen `1001`
//!   (« Sélectionner tout », like the other inserts) and `0080` (no
//!   dialog).

use std::collections::BTreeMap;
use std::fmt;

pub use fmfind::sort::stored::SortEntry;

use crate::stream::{EncodeError, FileError, FullKey, Key, SLICE_LEN};
use crate::tables::{
    Author, ENTRIES, HEADER, Items, Meta, NAME, NAME_INDEX, NameError, ORDER_INDEX, TableError,
    add_entry, check_name, collation_key, commit, get, get_text, id_value, items, items_under,
    join, key_number, marker, new_uid, parse_id_value, parse_key_number, read_cat, read_meta,
    remove_under, set_text, touch, under,
};
use crate::tree::{ItemKey, ItemKind};
use crate::update::{Layout, UpdateError};

/// The script catalog `11`.
pub const SCRIPTS: u8 = 0x11;

const NAMES: u8 = 0x07;
const FLAG: u8 = 0x20;
const STEPS: u8 = 0x04;
const CALCS: u8 = 0x05;
const K13: u8 = 0x13;
const F0: u8 = 0xF0;
const F1: u8 = 0xF1;
const PART_NAME: u8 = 0x01;
const PART_03: u8 = 0x03;
const PART_10: u8 = 0x10;
const PART_TABLE: u8 = 0x11;
/// SCR-17: a file path, as a SCH-05 path list.
const PART_PATH: u8 = 0x82;
const FORMULA: u8 = 0x05;
const CONTEXT: u8 = 0x04;
const SOURCE: u8 = 0x05;
const EXEC: u8 = 0x06;
const UID: u8 = 0xD8;
/// SCR-15: the stored sort in the step node.
const SORT: u8 = 0x0A;
/// SCR-15: the stored requests' node, and its `05` / `06` children.
const REQUESTS: u8 = 0x06;
/// SCH-05 v1.1: the data source of Open File / Close File in the step node.
const SOURCE_REF: u8 = 0x20;
/// IO-01 v1.1 §2.6: the Import / Export Records keys of the step node,
/// kept raw in [`Step::raw`]; PRN-02 v1.5 §2.1b: Print's [`PAGE_SETUP`]
/// and [`PRINT_JOB`] (cut in 1000-byte pieces when longer).
pub const RAW_KEYS: [u8; 6] = [0x84, 0x85, 0x86, PAGE_SETUP, PRINT_JOB, 0xF0];

/// `F0` bit: not shown in the Scripts menu.
pub const F0_HIDDEN: u64 = 0x08;
/// `F0` bit: a folder.
pub const F0_FOLDER: u64 = 0x01;
/// `F0` bit: a folder end.
pub const F0_END: u64 = 0x02;
/// `F1` bit: full access privileges.
pub const F1_FULL_ACCESS: u64 = 0x01;

/// Step codes (§1).
pub const SET_FIELD: u16 = 76;
pub const GO_TO_RECORD: u16 = 16;
pub const IF: u16 = 68;
pub const ELSE: u16 = 69;
pub const END_IF: u16 = 70;
pub const SET_VARIABLE: u16 = 141;
pub const COMMIT_RECORDS: u16 = 75;
pub const SET_NEXT_SERIAL: u16 = 116;
pub const PERFORM_SCRIPT: u16 = 1;
pub const EXIT_SCRIPT: u16 = 103;
pub const HALT_SCRIPT: u16 = 90;
pub const GO_TO_LAYOUT: u16 = 6;
pub const SET_ERROR_CAPTURE: u16 = 86;
/// Control steps (SCR-10 §2.1).
pub const ELSE_IF: u16 = 125;
pub const LOOP: u16 = 71;
pub const EXIT_LOOP_IF: u16 = 72;
pub const END_LOOP: u16 = 73;
pub const PAUSE: u16 = 62;
pub const ALLOW_USER_ABORT: u16 = 85;
pub const INSTALL_ONTIMER: u16 = 148;
/// Record and window steps (SCR-14 §2.1).
pub const NEW_RECORD: u16 = 7;
pub const DUPLICATE_RECORD: u16 = 8;
pub const DELETE_RECORD: u16 = 9;
pub const OPEN_RECORD: u16 = 133;
pub const REVERT_RECORD: u16 = 51;
pub const SET_FIELD_BY_NAME: u16 = 147;
pub const INSERT_CALC_RESULT: u16 = 77;
pub const NEW_WINDOW: u16 = 122;
pub const CLOSE_WINDOW: u16 = 121;
pub const ENTER_FIND_MODE: u16 = 22;
pub const ENTER_BROWSE_MODE: u16 = 55;
/// PRN-01 v1.2 §2.5.
pub const ENTER_PREVIEW_MODE: u16 = 41;
pub const PERFORM_FIND: u16 = 28;
/// Transaction steps (REC-07 v1.2 §2.6).
pub const OPEN_TRANSACTION: u16 = 205;
pub const COMMIT_TRANSACTION: u16 = 206;
pub const REVERT_TRANSACTION: u16 = 207;
pub const SET_REVERT_ON_ERROR: u16 = 223;
/// Found-set steps (SCR-15 §2.1).
pub const SHOW_ALL: u16 = 23;
pub const SHOW_OMITTED: u16 = 27;
pub const OMIT_RECORD: u16 = 25;
pub const OMIT_MULTIPLE: u16 = 26;
pub const SORT_RECORDS: u16 = 39;
pub const UNSORT: u16 = 21;
pub const MODIFY_LAST_FIND: u16 = 24;
pub const CONSTRAIN_FOUND_SET: u16 = 126;
pub const EXTEND_FOUND_SET: u16 = 127;
/// Field steps (SCR-13 §2.1).
pub const INSERT_TEXT: u16 = 61;
pub const INSERT_CURRENT_DATE: u16 = 13;
pub const INSERT_CURRENT_TIME: u16 = 14;
pub const INSERT_CURRENT_USER: u16 = 60;
pub const INSERT_FROM_INDEX: u16 = 11;
/// SCR-13 v1.3 §2.4.
pub const INSERT_FROM_URL: u16 = 160;
pub const INSERT_FROM_DEVICE: u16 = 161;
pub const INSERT_FROM_LAST_VISITED: u16 = 12;
pub const RELOOKUP: u16 = 40;
pub const REPLACE_FIELD_CONTENTS: u16 = 91;
/// Navigation steps (SCR-11 §1).
pub const GO_TO_FIELD: u16 = 17;
pub const GO_TO_PORTAL_ROW: u16 = 99;
pub const GO_TO_RELATED_RECORD: u16 = 74;
pub const GO_TO_OBJECT: u16 = 145;
/// *Sauvegarder en PDF* (PRN-02 v1.4 §2.1a): bytes 22–23 ([`Step::param`])
/// hold the source and appearance, [`PDF_SOURCES`].
pub const SAVE_RECORDS_AS_PDF: u16 = 144;
/// PRN-02 v1.4 §2.1a: the stored value 1–6 at index − 1, as the XML's
/// `source` and `appearance` (written with `BlankRecord` only).
pub const PDF_SOURCES: [(&str, Option<&str>); 6] = [
    ("RecordsBeingBrowsed", None),
    ("CurrentRecord", None),
    ("BlankRecord", Some("AsFormatted")),
    ("BlankRecord", Some("WithBoxes")),
    ("BlankRecord", Some("WithUnderlines")),
    ("BlankRecord", Some("WithPlaceholderText")),
];

/// The stored value of `source` / `appearance` (PRN-02 v1.4 §2.1a): an
/// unknown source is `RecordsBeingBrowsed` (1), an unknown or missing
/// appearance of a blank record `AsFormatted` (3).
pub fn pdf_source_param(source: &str, appearance: Option<&str>) -> u16 {
    match source {
        "CurrentRecord" => 2,
        "BlankRecord" => PDF_SOURCES
            .iter()
            .position(|(s, a)| *s == source && *a == appearance)
            .map_or(3, |i| i as u16 + 1),
        _ => 1,
    }
}

/// [`PDF_SOURCES`]' entry for a stored value (0 or out of range: 1).
pub fn pdf_source(param: u16) -> (&'static str, Option<&'static str>) {
    PDF_SOURCES[usize::from(param).clamp(1, 6) - 1]
}

/// PRN-02 v1.5 §2.1b: step 144's parts. `0000` key `82` holds the output
/// path list; `0001` key `03` « Toutes les pages » (`01` / `00`); `0004`,
/// `0005`, `0006` the formulas of *NumberFrom* and the page range's
/// *From* / *To* (no part formula when absent).
pub const PDF_ALL_PAGES: u16 = 1;
pub const PDF_NUMBER_FROM: u16 = 4;
pub const PDF_FROM: u16 = 5;
pub const PDF_TO: u16 = 6;
/// Step 144's flags (§2.1b): `00A0`, with [`HAS_CALC`] when one of the
/// three formulas is there (the path alone does not set it).
pub const PDF_FLAGS: u16 = 0x00A0;
/// Its « Append to existing PDF » (PRN-02 v1.10 §2.1c).
pub const PDF_APPEND: u16 = 0x0100;

/// PRN-02 v1.5 §2.1b: Print's values under the step node, each a
/// sequence of tagged blocks ([`print_blocks`]): `87` the page setup
/// ([`PageComm`]), `88` the print job.
pub const PAGE_SETUP: u8 = 0x87;
pub const PRINT_JOB: u8 = 0x88;
/// Print with stored options: parameter `0001`, flags `8080`; without,
/// parameter `0000`, flags [`NO_DIALOG`] and no part.
pub const PRINT_SET_FLAGS: u16 = 0x8080;
/// [`PrintJob::to`] for all pages.
pub const ALL_PAGES_TO: u16 = 0x7FFF;

/// A tagged-block value (§2.1b): a 4-character ASCII tag, a 4-byte
/// big-endian length, the data; `None` when it does not parse to the end.
pub fn print_blocks(mut v: &[u8]) -> Option<Vec<([u8; 4], Vec<u8>)>> {
    let mut out = vec![];
    while !v.is_empty() {
        let (tag, r) = v.split_first_chunk::<4>()?;
        let (len, r) = r.split_first_chunk::<4>()?;
        let (data, r) = r.split_at_checked(usize::try_from(u32::from_be_bytes(*len)).ok()?)?;
        out.push((*tag, data.to_vec()));
        v = r;
    }
    Some(out)
}

/// [`print_blocks`]' value.
pub fn encode_print_blocks(blocks: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut v = vec![];
    for (tag, data) in blocks {
        v.extend(tag);
        v.extend((data.len() as u32).to_be_bytes());
        v.extend(data);
    }
    v
}

/// The `Comm` block of Print's value `88` (§2.1b), 11 bytes big-endian.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintJob {
    /// `PageNumberingOffset`: « Numéroter les pages à partir de » − 1.
    pub offset: u16,
    /// `FromPage` (1 with all pages).
    pub from: u16,
    /// `ToPage` ([`ALL_PAGES_TO`] with all pages).
    pub to: u16,
    pub copies: u16,
    pub all_pages: bool,
    /// Bytes 9–10 (🔸 collated, to file, print type), kept as read.
    pub rest: [u8; 2],
}

impl PrintJob {
    pub const TAG: [u8; 4] = *b"Comm";

    pub fn parse(b: &[u8]) -> Option<Self> {
        let b: &[u8; 11] = b.try_into().ok()?;
        let n = |i: usize| u16::from_be_bytes([b[i], b[i + 1]]);
        Some(Self {
            offset: n(0),
            from: n(2),
            to: n(4),
            copies: n(6),
            all_pages: b[8] != 0,
            rest: [b[9], b[10]],
        })
    }

    pub fn encode(&self) -> Vec<u8> {
        [self.offset, self.from, self.to, self.copies]
            .iter()
            .flat_map(|n| n.to_be_bytes())
            .chain([u8::from(self.all_pages)])
            .chain(self.rest)
            .collect()
    }

    /// The job of a value `88`: its `Comm` block.
    pub fn of_value(v: &[u8]) -> Option<Self> {
        let blocks = print_blocks(v)?;
        let (_, b) = blocks.iter().find(|(t, _)| *t == Self::TAG)?;
        Self::parse(b)
    }
}

/// The sides a stored paper may have, in points: an inch to a PDF page's
/// 200 inches. Any other is taken as damage.
const PAPER_SIDES: std::ops::RangeInclusive<f32> = 72.0..=14_400.0;

/// The `Comm` block of a value [`PAGE_SETUP`] (PRN-01 v1.12 §2.8.1), a
/// step's or the file's ([`crate::file_options::read_page_setup`]): 29
/// bytes, the orientation (`0` portrait, `2` landscape), then big-endian
/// floats: the scale (🔸 only `1.0` seen), [`Self::paper`] and
/// [`Self::printable`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageComm {
    pub landscape: bool,
    /// The paper's left, top, right and bottom from the printable area's
    /// corner, in points, always upright.
    pub paper: [f32; 4],
    /// The printable width and height in the current orientation.
    pub printable: [f32; 2],
}

impl Default for PageComm {
    /// A4, portrait, 12-point margins (PR35).
    fn default() -> Self {
        Self {
            landscape: false,
            paper: [-12.0, -12.0, 583.0, 830.0],
            printable: [571.0, 818.0],
        }
    }
}

impl PageComm {
    /// `None` for another form, an orientation or scale not seen, a paper
    /// out of `PAPER_SIDES` or a printable area that is not on it.
    pub fn parse(b: &[u8]) -> Option<Self> {
        let b: &[u8; 29] = b.try_into().ok()?;
        let f = |i: usize| f32::from_be_bytes(std::array::from_fn(|k| b[1 + 4 * i + k]));
        let landscape = match b[0] {
            0 => false,
            2 => true,
            _ => return None,
        };
        let c = Self {
            landscape,
            paper: std::array::from_fn(|i| f(1 + i)),
            printable: std::array::from_fn(|i| f(5 + i)),
        };
        let ((w, h), (pw, ph)) = (c.size(), c.upright());
        let fits = |side: f32, p: f32| PAPER_SIDES.contains(&side) && p > 0.0 && p <= side + 1.0;
        (f(0) == 1.0 && fits(w, pw) && fits(h, ph)).then_some(c)
    }

    pub fn encode(&self) -> Vec<u8> {
        let mut v = vec![if self.landscape { 2 } else { 0 }];
        for f in [1.0].iter().chain(&self.paper).chain(&self.printable) {
            v.extend(f.to_be_bytes());
        }
        v
    }

    /// Whether a Mac wrote a value `87`: beside `Comm` it has the page
    /// format of macOS. FileMaker on a Mac reads `Comm` in no other.
    pub fn of_mac(v: &[u8]) -> bool {
        print_blocks(v).is_some_and(|b| b.iter().any(|(t, _)| t == b"M_PM"))
    }

    /// The setup of a value `87`: its `Comm` block.
    pub fn of_value(v: &[u8]) -> Option<Self> {
        let blocks = print_blocks(v)?;
        let (_, b) = blocks.iter().find(|(t, _)| *t == PrintJob::TAG)?;
        Self::parse(b)
    }

    /// The upright paper's width and height.
    pub fn size(&self) -> (f32, f32) {
        let [l, t, r, b] = self.paper;
        (r - l, b - t)
    }

    /// The printable width and height on the upright paper.
    fn upright(&self) -> (f32, f32) {
        let [w, h] = self.printable;
        if self.landscape { (h, w) } else { (w, h) }
    }

    /// The margins around the printable area: top, right, bottom and left
    /// of the upright paper, in points.
    pub fn margins(&self) -> [f32; 4] {
        let ([l, t, r, b], (w, h)) = (self.paper, self.upright());
        [-t, r - w, b - h, -l]
    }

    /// This setup with other [`Self::margins`]. `None`: they leave no room.
    pub fn with_margins(&self, [t, r, b, l]: [f32; 4]) -> Option<Self> {
        let (w, h) = self.size();
        let (pw, ph) = (w - l - r, h - t - b);
        let c = Self {
            paper: [-l, -t, w - l, h - t],
            printable: if self.landscape { [ph, pw] } else { [pw, ph] },
            ..*self
        };
        Self::parse(&c.encode())
    }

    /// This setup on an upright paper `w` × `h`, its margins kept, or 12
    /// points when they do not fit there. `None`: no such paper.
    pub fn with(&self, w: f32, h: f32, landscape: bool) -> Option<Self> {
        [*self, Self::default()].iter().find_map(|c| {
            let ((cw, ch), (pw, ph)) = (c.size(), c.upright());
            let [l, t, ..] = c.paper;
            let (pw, ph) = (pw + w - cw, ph + h - ch);
            let c = Self {
                landscape,
                paper: [l, t, l + w, t + h],
                printable: if landscape { [ph, pw] } else { [pw, ph] },
            };
            Self::parse(&c.encode())
        })
    }
}

/// Window steps (SCR-16 §2.1); [`NEW_WINDOW`] and [`CLOSE_WINDOW`] above.
pub const ADJUST_WINDOW: u16 = 31;
pub const ARRANGE_ALL_WINDOWS: u16 = 120;
pub const FREEZE_WINDOW: u16 = 79;
pub const MOVE_RESIZE_WINDOW: u16 = 119;
pub const REFRESH_WINDOW: u16 = 80;
pub const SCROLL_WINDOW: u16 = 81;
pub const SELECT_WINDOW: u16 = 123;
pub const SET_WINDOW_TITLE: u16 = 124;
pub const SET_ZOOM_LEVEL: u16 = 97;
pub const SHOW_HIDE_MENUBAR: u16 = 166;
pub const SHOW_HIDE_TEXT_RULER: u16 = 92;
pub const SHOW_HIDE_TOOLBARS: u16 = 29;
pub const VIEW_AS: u16 = 30;
/// Open Menu Item steps (SCR-20 §2.1): code and English name, the
/// 16 of the category, then Open Starter Solution.
pub const OPEN_MENU_ITEMS: [(u16, &str); 17] = [
    (149, "Open Edit Saved Finds"),
    (183, "Open Favorites"),
    (114, "Open File Options"),
    (129, "Open Find/Replace"),
    (32, "Open Help"),
    (118, "Open Hosts"),
    (156, "Open Manage Containers"),
    (140, "Open Manage Data Sources"),
    (38, "Open Manage Database"),
    (151, "Open Manage Layouts"),
    (165, "Open Manage Themes"),
    (112, "Open Manage Value Lists"),
    (88, "Open Script Workspace"),
    (105, "Open Settings"),
    (113, "Open Sharing"),
    (172, "Open Upload To Host"),
    (184, "Open Starter Solution"),
];
pub const OPEN_MANAGE_DATABASE: u16 = 38;
pub const OPEN_SCRIPT_WORKSPACE: u16 = 88;
pub const OPEN_STARTER_SOLUTION: u16 = 184;
/// Miscellaneous steps (SCR-21 §2.1).
pub const COMMENT: u16 = 89;
pub const ALLOW_FORMATTING_BAR: u16 = 115;
pub const AVPLAYER_PLAY: u16 = 177;
pub const AVPLAYER_SET_PLAYBACK_STATE: u16 = 178;
pub const AVPLAYER_SET_OPTIONS: u16 = 179;
pub const BEEP: u16 = 93;
pub const DIAL_PHONE: u16 = 65;
pub const ENABLE_TOUCH_KEYBOARD: u16 = 174;
pub const EXECUTE_DATA_API: u16 = 203;
pub const EXECUTE_SQL: u16 = 117;
pub const EXIT_APPLICATION: u16 = 44;
pub const FLUSH_CACHE_TO_DISK: u16 = 102;
pub const GET_FOLDER_PATH: u16 = 181;
pub const INSTALL_MENU_SET: u16 = 142;
pub const INSTALL_PLUGIN_FILE: u16 = 157;
pub const OPEN_URL: u16 = 111;
pub const PERFORM_APPLESCRIPT: u16 = 67;
pub const PERFORM_JAVASCRIPT: u16 = 175;
pub const REFRESH_OBJECT: u16 = 167;
pub const REFRESH_PORTAL: u16 = 180;
pub const SAVE_AS_ADDON: u16 = 96;
pub const SEND_DDE_EXECUTE: u16 = 64;
pub const SEND_EVENT: u16 = 57;
pub const SEND_MAIL: u16 = 63;
pub const SET_SESSION_IDENTIFIER: u16 = 208;
pub const SET_WEB_VIEWER: u16 = 146;
pub const SHOW_CUSTOM_DIALOG: u16 = 87;
pub const SPEAK: u16 = 66;
/// The 28 codes found of SCR-21's 29 steps (Flush Web Viewer Cookies was
/// not found among codes 1–230).
pub const MISC_CODES: [u16; 28] = [
    COMMENT,
    ALLOW_FORMATTING_BAR,
    AVPLAYER_PLAY,
    AVPLAYER_SET_PLAYBACK_STATE,
    AVPLAYER_SET_OPTIONS,
    BEEP,
    DIAL_PHONE,
    ENABLE_TOUCH_KEYBOARD,
    EXECUTE_DATA_API,
    EXECUTE_SQL,
    EXIT_APPLICATION,
    FLUSH_CACHE_TO_DISK,
    GET_FOLDER_PATH,
    INSTALL_MENU_SET,
    INSTALL_PLUGIN_FILE,
    OPEN_URL,
    PERFORM_APPLESCRIPT,
    PERFORM_JAVASCRIPT,
    REFRESH_OBJECT,
    REFRESH_PORTAL,
    SAVE_AS_ADDON,
    SEND_DDE_EXECUTE,
    SEND_EVENT,
    SEND_MAIL,
    SET_SESSION_IDENTIFIER,
    SET_WEB_VIEWER,
    SHOW_CUSTOM_DIALOG,
    SPEAK,
];
/// File steps naming a data source (SCH-05 §2.3).
pub const OPEN_FILE: u16 = 33;
pub const CLOSE_FILE: u16 = 34;
/// IO-01 §2.1: the text import and export steps.
pub const IMPORT_RECORDS: u16 = 35;
pub const EXPORT_RECORDS: u16 = 36;
/// IO-02 v1.1 §2.5: *Sauvegarder en Excel*.
pub const SAVE_RECORDS_AS_EXCEL: u16 = 143;
/// Data file steps (SCR-17 §2.1).
pub const GET_FILE_EXISTS: u16 = 188;
pub const GET_FILE_SIZE: u16 = 189;
pub const CREATE_DATA_FILE: u16 = 190;
pub const OPEN_DATA_FILE: u16 = 191;
pub const WRITE_TO_DATA_FILE: u16 = 192;
pub const READ_FROM_DATA_FILE: u16 = 193;
pub const GET_DATA_FILE_POSITION: u16 = 194;
pub const SET_DATA_FILE_POSITION: u16 = 195;
pub const CLOSE_DATA_FILE: u16 = 196;
pub const DELETE_FILE: u16 = 197;
pub const RENAME_FILE: u16 = 199;
/// The other Files steps (SCR-17 §2.1): codes only.
pub const NEW_FILE: u16 = 82;
pub const CONVERT_FILE: u16 = 139;
pub const RECOVER_FILE: u16 = 95;
pub const SAVE_A_COPY_AS: u16 = 37;
pub const SAVE_A_COPY_AS_XML: u16 = 3;
pub const PRINT: u16 = 43;
pub const PRINT_SETUP: u16 = 42;
pub const SET_MULTI_USER: u16 = 84;
pub const SET_USE_SYSTEM_FORMATS: u16 = 94;
/// SCR-17 §2.2 flags: Write « Ajouter un saut de ligne », Create
/// « Créer des dossiers ».
pub const NEWLINE_OR_FOLDERS: u16 = 0x0200;
/// SCR-17 §2.2: Read from Data File with an amount.
pub const HAS_AMOUNT: u16 = 0x8000;
/// SCR-17 §2.2: the part holding a variable target's name (key `01`).
pub const TARGET_PART: u16 = 0x0020;

/// Flag bits of a step record (bytes 26–27).
pub const HAS_CALC: u16 = 0x4000;
pub const NO_DIALOG: u16 = 0x0080;
/// Commit Records « Ignorer la validation lors de la saisie » (SCR-14).
pub const SKIP_VALIDATION: u16 = 0x0100;
/// « Rétablir »: a stored sort order or stored requests (SCR-15 §2.1),
/// with bytes 24–25 = [`RESTORE_PARAM`].
pub const RESTORE: u16 = 0x8000;
pub const RESTORE_PARAM: u16 = 0x0200;
/// « Sélectionner tout » of the insert steps (SCR-13 §2.1).
pub const SELECT_ALL: u16 = 0x1000;

/// Length of one step record.
pub const STEP_LEN: usize = 28;

/// Why a script operation failed. The file is unchanged except for
/// [`TableError::Update`] inside [`ScriptError::Table`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ScriptError {
    /// A step record or object reference that is not in the §2.3 form.
    Malformed(&'static str),
    /// The folder a new entry goes into is not a folder.
    NotFolder(u32),
    /// A script of the catalog runs with full access: the set of scripts
    /// and their flags cannot change.
    FullAccess,
    Table(TableError),
}

impl fmt::Display for ScriptError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed(w) => write!(f, "malformed {w}"),
            Self::NotFolder(id) => write!(f, "{id} is not a folder"),
            Self::FullAccess => f.write_str(FULL_ACCESS_REFUSED),
            Self::Table(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for ScriptError {}

/// [`ScriptError::FullAccess`] in words.
pub const FULL_ACCESS_REFUSED: &str = "A script of this file runs with full access privileges. Scripts, folders and separators cannot be added, renamed or deleted in it, and that option cannot be changed. Nothing was written.";

macro_rules! from {
    ($($t:ty),*) => {$(
        impl From<$t> for ScriptError {
            fn from(e: $t) -> Self {
                Self::Table(e.into())
            }
        }
    )*};
}
from!(TableError, NameError, FileError, EncodeError, UpdateError);

/// A field of a step: the occurrence and the field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FieldRef {
    /// The table occurrence id (1 065 089 = `D00001`).
    pub occurrence: u32,
    /// The field id.
    pub field: u32,
}

/// The object a step names (bytes 6–15, §2.3 v1.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjRef {
    /// `04 03 D00001`, a leftover byte, `02 01 06`, zeros.
    Field(FieldRef),
    /// A script (Perform Script) or a layout (Go to Layout): `02 01 <id>`,
    /// a leftover byte, zeros.
    Object(u32),
    /// A variable target (SCR-17 §2.2): [`VARIABLE_REF`], the name in
    /// part [`TARGET_PART`].
    Variable,
}

/// The reference of a variable target, kept as observed (🔸 its `20`).
pub const VARIABLE_REF: [u8; 10] = [0x02, 0x01, 0x00, 0x00, 0xF9, 0x7F, 0x02, 0x01, 0x20, 0x00];

/// An identifier with its outer length byte (SCH-04 §2.1): `02 01 06`.
pub(crate) fn length_prefixed(n: u32) -> Option<Vec<u8>> {
    let v = id_value(n)?;
    Some([&[v.len() as u8][..], &v].concat())
}

/// The 10 bytes of `r`; `leftover` follows the first identifier (byte 11
/// of a field, byte 9 of a script or layout). Too long: refused.
pub fn encode_ref(r: Option<ObjRef>, leftover: u8) -> Result<[u8; 10], ScriptError> {
    let bad = ScriptError::Malformed("object reference");
    let b = match r {
        None if leftover == 0 => vec![],
        None => return Err(bad),
        Some(ObjRef::Variable) if leftover == 0 => return Ok(VARIABLE_REF),
        Some(ObjRef::Variable) => return Err(bad),
        Some(ObjRef::Field(f)) => {
            let (o, f) = length_prefixed(f.occurrence)
                .zip(length_prefixed(f.field))
                .ok_or(bad.clone())?;
            [o, vec![leftover], f].concat()
        }
        Some(ObjRef::Object(id)) => {
            [length_prefixed(id).ok_or(bad.clone())?, vec![leftover]].concat()
        }
    };
    let mut out = [0; 10];
    out.get_mut(..b.len()).ok_or(bad)?.copy_from_slice(&b);
    Ok(out)
}

/// The reference in bytes 6–15 and its leftover byte; `None` when its
/// length is 0 (SCR-D8 R4).
/// The bytes after the reference are fillers and are not checked
/// (v1.2 §2.3.1: `BE BF EF` in FileMaker's own files).
pub fn decode_ref(b: &[u8; 10]) -> Result<(Option<ObjRef>, u8), ScriptError> {
    if b[0] == 0 {
        return Ok((None, 0));
    }
    let lp = |at: usize| -> Option<(u32, usize)> {
        let n = usize::from(*b.get(at)?);
        Some((parse_id_value(b.get(at + 1..at + 1 + n)?)?, at + 1 + n))
    };
    let (first, at) = lp(0).ok_or(ScriptError::Malformed("object reference"))?;
    // A variable target (SCR-17 §2.2): object 0, then `02 01 20` at byte
    // 12, the bytes between being fillers.
    if first == 0 && b[6..9] == VARIABLE_REF[6..9] {
        return Ok((Some(ObjRef::Variable), 0));
    }
    let leftover = b[at.min(9)];
    // Only an occurrence (`D0` hi lo) is followed by a field: after a
    // script or a layout come fillers, whatever they look like.
    let r = match lp(at + 1) {
        Some((field, _)) if b[1] == 3 && b[2] == 0xD0 => ObjRef::Field(FieldRef {
            occurrence: first,
            field,
        }),
        _ => ObjRef::Object(first),
    };
    Ok((Some(r), leftover))
}

/// A stored calculation: CAL-42a's two forms (`05`, `06`); `04` is always
/// `01 00` (no context).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Calc {
    pub source: Vec<u8>,
    pub exec: Vec<u8>,
}

/// One part `05/<step>/<part>` of a step's calculations (§2.5).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Part {
    /// `01`: a name (Set Variable's variable).
    pub name: Option<String>,
    /// `03`, raw (Go to Record: `FFFFFFFF`).
    pub k03: Option<Vec<u8>>,
    /// `10` (SCR-21 v1.1 §2.3.1): Show Custom Dialog's input field 2 or 3
    /// target, the 14 bytes of record bytes 6–19.
    pub k10: Option<Vec<u8>>,
    /// `05`: the formula node.
    pub calc: Option<Calc>,
    /// `11` (SCR-11 §2.5): Go to Related Record's table occurrence,
    /// stored as `03` + the occurrence key.
    pub table: Option<u32>,
    /// `82` (SCR-17 §2.2): a file path, as a SCH-05 path list.
    pub paths: Option<Vec<crate::occurrences::SourcePath>>,
}

/// One step: its 28-byte record (§2.3) and its calculation parts.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Step {
    /// Bytes 0–3 (SCR-11 §2.6), the number its calculations are filed
    /// under; 0 = not yet numbered (assigned on write).
    pub number: u16,
    /// Bytes 20–21 as a positive code.
    pub code: u16,
    /// `false` when bytes 20–21 hold the negative code.
    pub enabled: bool,
    /// Bytes 22–23 (Go to Record 1 / 2 / 5, If / Else positions, Go to
    /// Layout 5).
    pub param: u16,
    /// Byte 25 bit `10`: a breakpoint (SCR-02 v1.3.1 §2.6.1).
    pub breakpoint: bool,
    /// Bytes 24–25 (Set Error Capture On: 3), without [`BREAKPOINT`].
    pub param2: u16,
    /// Bytes 6–15.
    pub reference: Option<ObjRef>,
    /// Bytes 18–19 (🔸 probably the repetition: 1 for Set Field).
    pub repetition: u16,
    /// Bytes 26–27.
    pub flags: u16,
    /// Leftovers (v1.1): bytes 4–5, 16–17, and the byte after the
    /// reference's first identifier (11 for a field, 9 for a script or
    /// layout). Kept as read; zero when built.
    pub leftovers: [u8; 5],
    /// `05/<number>/D8`, 16 bytes, with the parts (v1.1); a new one is
    /// made on write when `None`.
    pub uid: Option<Vec<u8>>,
    /// `05/<number>/<part>`, by part number.
    pub parts: BTreeMap<u16, Part>,
    /// `05/<number>/0A` (SCR-15 §2.2): a stored sort order.
    pub sort: Option<Vec<SortEntry>>,
    /// The options of that sort order, kept as read (FND-D2 R1): `0001`
    /// the order is not kept, `0002` blanks go last.
    pub sort_options: u16,
    /// `05/<number>/06` (SCR-15 §2.3): stored find requests, in order.
    pub requests: Option<Vec<StoredRequest>>,
    /// `05/<number>/20` (SCH-05 v1.1 §2.3): Open File / Close File's data
    /// source, stored `01` + the source id.
    pub source: Option<u32>,
    /// `05/<number>/<key>` for the keys of [`RAW_KEYS`] (IO-01 v1.1 §2.6),
    /// raw, kept as read.
    pub raw: BTreeMap<u8, Vec<u8>>,
    /// Everything else under `05/<number>` (the PDF steps' key `00 0B`,
    /// Go to Layout's animation…), keys from there on, kept as read.
    pub kept: BTreeMap<ItemKey, Vec<u8>>,
}

/// [`Step::breakpoint`] in bytes 24–25.
const BREAKPOINT: u16 = 0x0010;

/// One stored find request (SCR-15 §2.3): criteria combined with AND.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StoredRequest {
    /// Key `00` (empty) is present.
    pub omit: bool,
    /// Field → criterion text, in key order.
    pub criteria: Vec<(FieldRef, String)>,
}

/// One 28-byte record. The parts are not part of it.
pub fn encode_step(s: &Step) -> Result<[u8; STEP_LEN], ScriptError> {
    let bad = || ScriptError::Malformed("step number or code");
    let num = id_value(u32::from(s.number)).ok_or_else(bad)?;
    if s.code > 0x7FFF {
        return Err(bad());
    }
    let code = if s.enabled {
        s.code
    } else {
        s.code.wrapping_neg()
    };
    let l = s.leftovers;
    let mut r = [0; STEP_LEN];
    r[4..6].copy_from_slice(&l[..2]);
    // Up to byte 4 from 16 512 on.
    r[0] = num.len() as u8;
    r[1..=num.len()].copy_from_slice(&num);
    r[6..16].copy_from_slice(&encode_ref(s.reference, l[4])?);
    r[16..18].copy_from_slice(&l[2..4]);
    r[18..20].copy_from_slice(&s.repetition.to_be_bytes());
    r[20..22].copy_from_slice(&code.to_be_bytes());
    r[22..24].copy_from_slice(&s.param.to_be_bytes());
    let param2 = s.param2 | if s.breakpoint { BREAKPOINT } else { 0 };
    r[24..26].copy_from_slice(&param2.to_be_bytes());
    r[26..].copy_from_slice(&s.flags.to_be_bytes());
    Ok(r)
}

/// The records of `04`, in script order, with no parts.
pub fn decode_steps(b: &[u8]) -> Result<Vec<Step>, ScriptError> {
    let (recs, rest) = b.as_chunks::<STEP_LEN>();
    // Older files leave out the last record's trailing zeros.
    let mut last = [0; STEP_LEN];
    last[..rest.len()].copy_from_slice(rest);
    recs.iter()
        .chain((!rest.is_empty()).then_some(&last))
        .map(|r| {
            let bad = || ScriptError::Malformed("step record");
            let n = usize::from(r[0]);
            // A step with no parts may carry no number at all (`00 00 00
            // 00`, seen in older files); it reads as 0, which
            // `write_steps` numbers on the next save.
            if r[..4] == [0; 4] {
                return step_of_record(r, 0);
            }
            let number = r
                .get(1..1 + n)
                // (The byte after a 2-byte number may be a leftover in older
                // files, issue #2.)
                .filter(|_| (2..=4).contains(&n))
                .and_then(parse_id_value)
                .and_then(|v| u16::try_from(v).ok())
                .ok_or_else(bad)?;
            if id_value(u32::from(number)).map(|v| v.len()) != Some(n) {
                return Err(bad());
            }
            step_of_record(r, number)
        })
        .collect()
}

fn step_of_record(r: &[u8; STEP_LEN], number: u16) -> Result<Step, ScriptError> {
    let u = |i: usize| u16::from_be_bytes([r[i], r[i + 1]]);
    let bytes: [u8; 10] = r[6..16].try_into().unwrap_or_default();
    let (reference, left) = decode_ref(&bytes)?;
    let code = u(20) as i16;
    Ok(Step {
        number,
        code: code.unsigned_abs(),
        enabled: code >= 0,
        param: u(22),
        breakpoint: u(24) & BREAKPOINT != 0,
        param2: u(24) & !BREAKPOINT,
        reference,
        repetition: u(18),
        flags: u(26),
        leftovers: [r[4], r[5], r[16], r[17], left],
        uid: None,
        parts: BTreeMap::new(),
        sort: None,
        sort_options: 0,
        requests: None,
        source: None,
        raw: BTreeMap::new(),
        kept: BTreeMap::new(),
    })
}

fn step(code: u16, param: u16, flags: u16) -> Step {
    Step {
        code,
        enabled: true,
        param,
        flags,
        ..Step::default()
    }
}

fn calc_part(calc: Calc) -> Part {
    Part {
        calc: Some(calc),
        ..Part::default()
    }
}

/// Set Field [`field`; `calc`] (§2.4).
pub fn set_field(field: FieldRef, calc: Calc) -> Step {
    Step {
        reference: Some(ObjRef::Field(field)),
        repetition: 1,
        parts: BTreeMap::from([(0, calc_part(calc))]),
        ..step(SET_FIELD, 0, HAS_CALC | 1)
    }
}

/// Set Next Serial Value [`field`; `calc`].
pub fn set_next_serial(field: FieldRef, calc: Calc) -> Step {
    Step {
        code: SET_NEXT_SERIAL,
        ..set_field(field, calc)
    }
}

/// Go to Record's target.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GoTo {
    First,
    Last,
    /// SCR-11 v1.1 §2.8: parameter 3, with « Sortie après dernière ».
    Previous {
        exit_after_last: bool,
    },
    /// Parameter 4, with « Sortie après dernière ».
    Next {
        exit_after_last: bool,
    },
    ByCalc(Calc),
}

/// Go to Record [`to`] (no dialog: `0082`, `+2000` exit after last).
pub fn go_to_record(to: GoTo) -> Step {
    let (param, calc, exit) = match to {
        GoTo::First => (1, None, false),
        GoTo::Last => (2, None, false),
        GoTo::Previous { exit_after_last } => (3, None, exit_after_last),
        GoTo::Next { exit_after_last } => (4, None, exit_after_last),
        GoTo::ByCalc(c) => (5, Some(c), false),
    };
    let flags = if calc.is_some() { HAS_CALC } else { 0 }
        | if exit { EXIT_AFTER_LAST } else { 0 }
        | NO_DIALOG
        | 2;
    let part = Part {
        k03: Some(vec![0xFF; 4]),
        calc,
        ..Part::default()
    };
    Step {
        parts: BTreeMap::from([(0, part)]),
        ..step(GO_TO_RECORD, param, flags)
    }
}

/// Set Variable [`name`; `value`; repetition `rep`].
pub fn set_variable(name: &str, value: Calc, rep: Calc) -> Step {
    let named = Part {
        name: Some(name.into()),
        ..Part::default()
    };
    Step {
        parts: BTreeMap::from([(0, named), (1, calc_part(value)), (2, calc_part(rep))]),
        ..step(SET_VARIABLE, 0, HAS_CALC | 4)
    }
}

/// Commit Records, with or without its dialog.
pub fn commit_records(dialog: bool) -> Step {
    step(COMMIT_RECORDS, 0, if dialog { 0 } else { NO_DIALOG })
}

/// If [`cond`]; its parameter is set by [`link_branches`].
pub fn if_(cond: Calc) -> Step {
    Step {
        parts: BTreeMap::from([(0, calc_part(cond))]),
        ..step(IF, 0, HAS_CALC)
    }
}

/// Else; its parameter is set by [`link_branches`].
pub fn else_() -> Step {
    step(ELSE, 0, 0)
}

/// End If.
pub fn end_if() -> Step {
    step(END_IF, 0, 0)
}

/// Perform Script [`script`; `param`] (v1.1): `0040`, `4040` with a
/// parameter (part `0000`).
pub fn perform_script(script: u32, param: Option<Calc>) -> Step {
    let flags = if param.is_some() { HAS_CALC } else { 0 } | 0x40;
    Step {
        reference: Some(ObjRef::Object(script)),
        parts: param.map(|c| (0, calc_part(c))).into_iter().collect(),
        ..step(PERFORM_SCRIPT, 0, flags)
    }
}

/// Exit Script [`result`] (v1.1): `4000` with a result (part `0000`);
/// 🔸 `0000` without one (not observed).
pub fn exit_script(result: Option<Calc>) -> Step {
    let flags = if result.is_some() { HAS_CALC } else { 0 };
    Step {
        parts: result.map(|c| (0, calc_part(c))).into_iter().collect(),
        ..step(EXIT_SCRIPT, 0, flags)
    }
}

/// Halt Script (v1.1).
pub fn halt_script() -> Step {
    step(HALT_SCRIPT, 0, 0)
}

/// Go to Layout [`layout`] (v1.1): parameter 5, flags `000A`.
pub fn go_to_layout(layout: u32) -> Step {
    Step {
        reference: Some(ObjRef::Object(layout)),
        ..step(GO_TO_LAYOUT, 5, 0x0A)
    }
}

/// Go to Layout [original layout] (SCR-11 §2.1): `0001 0000`, `0002`.
pub fn go_to_original_layout() -> Step {
    step(GO_TO_LAYOUT, 1, 2)
}

/// Go to Layout [name by calculation] (SCR-11 §2.1): `0003 0000`, `400A`,
/// reference `02 01 00`, the calculation under `0005`.
pub fn go_to_layout_by_name(name: Calc) -> Step {
    by_calc_layout(3, name)
}

/// Go to Layout [number by calculation]: as [`go_to_layout_by_name`] with
/// parameter 4.
pub fn go_to_layout_by_number(number: Calc) -> Step {
    by_calc_layout(4, number)
}

fn by_calc_layout(param: u16, c: Calc) -> Step {
    Step {
        reference: Some(ObjRef::Object(0)),
        parts: BTreeMap::from([(5, calc_part(c))]),
        ..step(GO_TO_LAYOUT, param, HAS_CALC | 0x0A)
    }
}

/// Go to Field [`field`, repetition `rep`] (SCR-11 §2.2): flags `0001`,
/// `+1000` select all, `+4000` with `rep_calc` (part `000A`); `None` is
/// the step with no field (all zero).
pub fn go_to_field(
    field: Option<(FieldRef, u16)>,
    select_all: bool,
    rep_calc: Option<Calc>,
) -> Step {
    let Some((f, rep)) = field else {
        return step(GO_TO_FIELD, 0, 0);
    };
    let mut flags = 1;
    if select_all {
        flags |= SELECT_ALL;
    }
    if rep_calc.is_some() {
        flags |= HAS_CALC;
    }
    Step {
        reference: Some(ObjRef::Field(f)),
        repetition: rep,
        parts: rep_calc.map(|c| (10, calc_part(c))).into_iter().collect(),
        ..step(GO_TO_FIELD, 0, flags)
    }
}

/// Go to Portal Row's target (SCR-11 §2.3): parameters 1–5.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortalRow {
    First,
    Last,
    Previous,
    Next,
    ByCalc(Calc),
}

/// « Sortie après dernière » of Go to Portal Row.
pub const EXIT_AFTER_LAST: u16 = 0x2000;

/// Go to Portal Row [`to`] (SCR-11 §2.3): flags `0002`, `+0080` without
/// dialog, `+2000` exit after last, `+4000` by calculation; part `0000`
/// holds `03` = `FFFFFFFF` and the calculation, as Go to Record.
pub fn go_to_portal_row(to: PortalRow, exit_after_last: bool, dialog: bool) -> Step {
    let (param, calc) = match to {
        PortalRow::First => (1, None),
        PortalRow::Last => (2, None),
        PortalRow::Previous => (3, None),
        PortalRow::Next => (4, None),
        PortalRow::ByCalc(c) => (5, Some(c)),
    };
    let mut flags = 2 | if dialog { 0 } else { NO_DIALOG };
    if exit_after_last {
        flags |= EXIT_AFTER_LAST;
    }
    if calc.is_some() {
        flags |= HAS_CALC;
    }
    let part = Part {
        k03: Some(vec![0xFF; 4]),
        calc,
        ..Part::default()
    };
    Step {
        parts: BTreeMap::from([(0, part)]),
        ..step(GO_TO_PORTAL_ROW, param, flags)
    }
}

/// The options of Go to Related Record (SCR-11 §2.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Related {
    /// The related table occurrence (part `0000` key `11`).
    pub table: u32,
    /// A chosen layout; `None` = the current layout.
    pub layout: Option<u32>,
    /// « Afficher uniquement enreg. liés » (byte 24 = `02`).
    pub show_only: bool,
    /// « Afficher dans une autre fenêtre » (byte 25 = `02`).
    pub new_window: bool,
    /// « Faire correspondre tous les enregistrements du jeu trouvé »
    /// (`+0200`).
    pub match_all: bool,
    /// « Utiliser les modèles de table externe » (`+0100`).
    pub external_layouts: bool,
    /// The new window's style value (SCR-16 v1.4 §2.4.1: part `0000` key
    /// `03`, as New Window's); `None` = never set, no key.
    pub style: Option<u32>,
}

/// Flag of Go to Related Record: match all records in the found set.
pub const MATCH_ALL: u16 = 0x0200;
/// Flag of Go to Related Record: use external table's layouts.
pub const EXTERNAL_LAYOUTS: u16 = 0x0100;

/// Go to Related Record [`r`] (SCR-11 §2.5).
pub fn go_to_related_record(r: Related) -> Step {
    let (param, mut flags) = if r.layout.is_some() {
        (5, 0x0A)
    } else {
        (1, 2)
    };
    if r.match_all {
        flags |= MATCH_ALL;
    }
    if r.external_layouts {
        flags |= EXTERNAL_LAYOUTS;
    }
    let part = Part {
        table: Some(r.table),
        k03: r.style.map(|v| v.to_be_bytes().to_vec()),
        ..Part::default()
    };
    Step {
        reference: r.layout.map(ObjRef::Object),
        param2: u16::from(r.show_only) << 9 | u16::from(r.new_window) << 1,
        parts: BTreeMap::from([(0, part)]),
        ..step(GO_TO_RELATED_RECORD, param, flags)
    }
}

/// The [`Related`] options of a Go to Related Record step.
pub fn related_of(s: &Step) -> Related {
    Related {
        table: s.parts.get(&0).and_then(|p| p.table).unwrap_or(0),
        layout: match (s.param, s.reference) {
            (5, Some(ObjRef::Object(id))) => Some(id),
            _ => None,
        },
        show_only: s.param2 >> 8 == 2,
        new_window: s.param2 & 0xFF == 2,
        match_all: s.flags & MATCH_ALL != 0,
        external_layouts: s.flags & EXTERNAL_LAYOUTS != 0,
        style: s
            .parts
            .get(&0)
            .and_then(|p| <[u8; 4]>::try_from(p.k03.as_deref()?).ok())
            .map(u32::from_be_bytes),
    }
}

/// Go to Object [`name`; repetition `rep`] (SCR-11 §2.4): flags `4000`,
/// the name under `0000`, the repetition under `0001`.
pub fn go_to_object(name: Calc, rep: Option<Calc>) -> Step {
    let mut parts = BTreeMap::from([(0, calc_part(name))]);
    if let Some(r) = rep {
        parts.insert(1, calc_part(r));
    }
    Step {
        parts,
        ..step(GO_TO_OBJECT, 0, HAS_CALC)
    }
}

/// `[Oui]` / `[Non]` in bytes 24–25: `3` / `1` (REC-07 v1.2 §2.6).
fn on_off(code: u16, on: bool) -> Step {
    Step {
        param2: if on { 3 } else { 1 },
        ..step(code, 0, 0)
    }
}

/// Whether an `[Oui]` / `[Non]` step says `[Oui]`: bit 2 of bytes 24–25
/// (`0000` read as `[Non]` too).
pub fn is_on(s: &Step) -> bool {
    s.param2 & 2 != 0
}

/// Set Error Capture [`on`] (v1.1): On = `0000 0003`; Off = `0000 0001`,
/// the `[Non]` of REC-07 v1.2 §2.6.
pub fn set_error_capture(on: bool) -> Step {
    on_off(SET_ERROR_CAPTURE, on)
}

/// Else If [`cond`] (SCR-10); its parameter is set by [`link_branches`].
pub fn else_if(cond: Calc) -> Step {
    Step {
        code: ELSE_IF,
        ..if_(cond)
    }
}

/// Loop (« Rafraîchir » *Toujours*: `0100`); see [`link_branches`].
pub fn loop_() -> Step {
    step(LOOP, 0, 0x0100)
}

/// Exit Loop If [`cond`]; see [`link_branches`].
pub fn exit_loop_if(cond: Calc) -> Step {
    Step {
        code: EXIT_LOOP_IF,
        ..if_(cond)
    }
}

/// End Loop; see [`link_branches`].
pub fn end_loop() -> Step {
    step(END_LOOP, 0, 0)
}

/// Pause/Resume Script: [Duration (seconds): calc] = `0001 0000`, `4002`
/// (🔸 the calculation filed as part `0000`); [Indefinitely] = `0002`.
pub fn pause(duration: Option<Calc>) -> Step {
    match duration {
        Some(c) => Step {
            parts: BTreeMap::from([(0, calc_part(c))]),
            ..step(PAUSE, 1, HAS_CALC | 2)
        },
        None => step(PAUSE, 0, 2),
    }
}

/// Allow User Abort [`on`]: Off = `0000 0001`; 🔸 On not observed,
/// chosen `0000 0003` like Set Error Capture.
pub fn allow_user_abort(on: bool) -> Step {
    on_off(ALLOW_USER_ABORT, on)
}

/// Install OnTimer Script [`script`; `param`]: the reference as Perform
/// Script, `4040`; nothing chosen = `0000`. 🔸 The interval option was not
/// observed; script without parameter chosen `0040`.
pub fn install_ontimer(script: Option<u32>, param: Option<Calc>) -> Step {
    let flags =
        if param.is_some() { HAS_CALC } else { 0 } | if script.is_some() { 0x40 } else { 0 };
    Step {
        reference: script.map(ObjRef::Object),
        parts: param.map(|c| (0, calc_part(c))).into_iter().collect(),
        ..step(INSTALL_ONTIMER, 0, flags)
    }
}

/// New Record/Request.
pub fn new_record() -> Step {
    step(NEW_RECORD, 0, 0)
}

/// Duplicate Record/Request.
pub fn duplicate_record() -> Step {
    step(DUPLICATE_RECORD, 0, 0)
}

/// Delete Record/Request, with or without its dialog.
pub fn delete_record(dialog: bool) -> Step {
    step(DELETE_RECORD, 0, if dialog { 0 } else { NO_DIALOG })
}

/// Open Record/Request.
pub fn open_record() -> Step {
    step(OPEN_RECORD, 0, 0)
}

/// Revert Record/Request; 🔸 with dialog (`0000`) not observed.
pub fn revert_record(dialog: bool) -> Step {
    step(REVERT_RECORD, 0, if dialog { 0 } else { NO_DIALOG })
}

/// Commit Records/Requests with « Ignorer la validation lors de la
/// saisie » (`0100`).
pub fn commit_records_skip_validation(dialog: bool) -> Step {
    let c = commit_records(dialog);
    Step {
        flags: c.flags | SKIP_VALIDATION,
        ..c
    }
}

/// Set Field By Name [`target`; `value`]: `0000 0800`, `4000`. 🔸 The
/// parts are not in the spec: chosen `0000` the target name, `0001` the
/// value.
pub fn set_field_by_name(target: Calc, value: Calc) -> Step {
    Step {
        param2: 0x0800,
        parts: BTreeMap::from([(0, calc_part(target)), (1, calc_part(value))]),
        ..step(SET_FIELD_BY_NAME, 0, HAS_CALC)
    }
}

/// Insert Calculated Result [`field`; `calc`], « Sélectionner tout » on:
/// `5001`, the reference (and 🔸 repetition) as Set Field.
pub fn insert_calculated_result(field: FieldRef, calc: Calc) -> Step {
    Step {
        code: INSERT_CALC_RESULT,
        flags: 0x5001,
        ..set_field(field, calc)
    }
}

/// New Window (current layout, default style): `0001 0000`, `0002`.
pub fn new_window() -> Step {
    step(NEW_WINDOW, 1, 2)
}

/// Close Window [Current]: `0000 8000`, `0002`.
pub fn close_window() -> Step {
    Step {
        param2: 0x8000,
        ..step(CLOSE_WINDOW, 0, 2)
    }
}

// ---- SCR-16: window steps ----

/// The flag every window step had (SCR-16 §2.2, 🔸).
pub const WINDOW_FLAG: u16 = 0x0002;
/// Param byte 24 (bytes 24–25 = `8000`): « Limiter aux fenêtres du
/// fichier actif ».
pub const THIS_FILE: u16 = 0x8000;
/// New Window's style, part `0000` key `03`: Document's default
/// (SCR-16 v1.2 §2.4, [`crate::windows::DEFAULTS`]).
pub const DOCUMENT_STYLE: [u8; 4] = [0x40, 0x27, 0x06, 0x02];
/// Set Zoom Level's index (param) → percent (🔸 all but 150 = 5 by the
/// menu order).
pub const ZOOM_LEVELS: [u16; 8] = [25, 50, 75, 100, 150, 200, 300, 400];
/// View As (🔸 Form and Table by the dialog order).
pub const VIEW_FORM: u16 = 1;
pub const VIEW_LIST: u16 = 2;
pub const VIEW_TABLE: u16 = 3;
/// View As « Répéter » (LAY-07 §2.3; 🔸 4 by the dialog order).
pub const VIEW_CYCLE: u16 = 4;
/// Show/Hide Toolbars, Text Ruler, Menubar (🔸 Toggle by order).
pub const SHOW: u16 = 1;
pub const HIDE: u16 = 2;
pub const TOGGLE: u16 = 3;
/// Adjust Window « Resize to Fit », Scroll Window « Home ».
pub const RESIZE_TO_FIT: u16 = 1;
/// Adjust Window's other options (SCR-16 v1.1, W09).
pub const ADJUST_MAXIMIZE: u16 = 2;
pub const ADJUST_MINIMIZE: u16 = 3;
pub const ADJUST_RESTORE: u16 = 4;
pub const ADJUST_HIDE: u16 = 5;
pub const SCROLL_HOME: u16 = 1;
/// Scroll Window's other options and Arrange All Windows' (SCR-16 v1.4
/// §2.5.1): the param (bytes 22–23), with flags [`WINDOW_FLAG`]; 0 and
/// flags `0000` for a new step, with no option.
pub const SCROLL_END: u16 = 2;
pub const SCROLL_PAGE_UP: u16 = 3;
pub const SCROLL_PAGE_DOWN: u16 = 4;
pub const SCROLL_TO_SELECTION: u16 = 5;
pub const ARRANGE_TILE_H: u16 = 1;
pub const ARRANGE_TILE_V: u16 = 2;
pub const ARRANGE_CASCADE: u16 = 3;
pub const ARRANGE_TO_FRONT: u16 = 4;

/// Set Zoom Level's param for `percent`.
pub fn zoom_index(percent: u16) -> Option<u16> {
    let i = ZOOM_LEVELS.iter().position(|&z| z == percent)?;
    Some(i as u16 + 1)
}

/// The window a step acts on (SCR-16 §2.2): the current one (`name`
/// `None`, param byte 23 = `00`) or one by name (`01`, the name in part
/// `0000`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Target {
    pub name: Option<Calc>,
    /// « Limiter aux fenêtres du fichier actif ».
    pub this_file: bool,
}

impl Target {
    /// The current window, limited to this file (as the dialog makes it).
    pub fn current() -> Self {
        Self {
            name: None,
            this_file: true,
        }
    }
    /// The window `name`, limited to this file.
    pub fn named(name: Calc) -> Self {
        Self {
            name: Some(name),
            this_file: true,
        }
    }
}

/// A step's [`Target`].
pub fn target_of(s: &Step) -> Target {
    Target {
        name: (s.param == 1)
            .then(|| s.parts.get(&0).and_then(|p| p.calc.clone()))
            .flatten(),
        this_file: s.param2 & THIS_FILE != 0,
    }
}

/// A window step on `t` with calculation parts `calcs` (part → calc);
/// flags `4002` with calculations, else `0002`.
fn window_step(code: u16, t: Target, calcs: Vec<(u16, Option<Calc>)>) -> Step {
    let by_name = t.name.is_some();
    let parts: BTreeMap<u16, Part> = std::iter::once((0, t.name))
        .chain(calcs)
        .filter_map(|(n, c)| Some((n, calc_part(c?))))
        .collect();
    let flags = if parts.is_empty() {
        WINDOW_FLAG
    } else {
        HAS_CALC | WINDOW_FLAG
    };
    Step {
        param2: if t.this_file { THIS_FILE } else { 0 },
        parts,
        ..step(code, u16::from(by_name), flags)
    }
}

/// The geometry of New Window and Move/Resize Window, parts `0001`–`0004`.
/// `None` = not set (the value is kept).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Geometry {
    pub height: Option<Calc>,
    pub width: Option<Calc>,
    pub top: Option<Calc>,
    pub left: Option<Calc>,
}

impl Geometry {
    fn parts(self) -> Vec<(u16, Option<Calc>)> {
        vec![
            (1, self.height),
            (2, self.width),
            (3, self.top),
            (4, self.left),
        ]
    }
}

/// New Window [`name`; `g`; Document style]: `0001 0000`, `4002`, the
/// style [`DOCUMENT_STYLE`] in part `0000` key `03`.
pub fn new_window_with(name: Option<Calc>, g: Geometry) -> Step {
    let mut s = window_step(NEW_WINDOW, Target::default(), g.parts());
    let p = s.parts.entry(0).or_default();
    p.calc = name;
    p.k03 = Some(DOCUMENT_STYLE.to_vec());
    s.param = 1;
    s.flags = HAS_CALC | WINDOW_FLAG;
    s
}

/// Move/Resize Window [`t`; `g`].
pub fn move_resize_window(t: Target, g: Geometry) -> Step {
    window_step(MOVE_RESIZE_WINDOW, t, g.parts())
}

/// Set Window Title [`t`; `title`]: the title in part `0001`.
pub fn set_window_title(t: Target, title: Calc) -> Step {
    window_step(SET_WINDOW_TITLE, t, vec![(1, Some(title))])
}

/// Select Window [`t`].
pub fn select_window(t: Target) -> Step {
    window_step(SELECT_WINDOW, t, vec![])
}

/// Close Window [`t`].
pub fn close_window_target(t: Target) -> Step {
    window_step(CLOSE_WINDOW, t, vec![])
}

/// A window step with one option in the param (`000p 0000`, `0002`):
/// Set Zoom Level ([`zoom_index`]), View As, the Show/Hide steps, Adjust
/// Window, Scroll Window and Arrange All Windows (SCR-16 v1.4 §2.5.1; a
/// new one, with no option, is [`empty_step`]); param 0 for Freeze and
/// Refresh (🔸 not read).
pub fn window_option(code: u16, param: u16) -> Step {
    step(code, param, WINDOW_FLAG)
}

// ---- SCR-20, SCR-21: menu items and miscellaneous steps ----

/// A step with no options: param, reference and flags zero (SCR-20's
/// Open Menu Item steps, Beep, Flush Cache to Disk, and the steps whose
/// options are not specified).
pub fn empty_step(code: u16) -> Step {
    step(code, 0, 0)
}

/// Codes 191–195: FileMaker Pro quit when given them with empty options
/// (SCR-21 annex A).
pub const NEEDS_OPTIONS: std::ops::RangeInclusive<u16> = 191..=195;

/// A step whose required options are missing: a code of
/// [`NEEDS_OPTIONS`] with an all-zero record and no parts. Such a step is
/// not valid; the runtime refuses it.
pub fn options_missing(s: &Step) -> bool {
    NEEDS_OPTIONS.contains(&s.code)
        && s.param == 0
        && s.param2 == 0
        && s.flags == 0
        && s.reference.is_none()
        && s.parts.is_empty()
}

/// # (Comment) [`text`]: flags `0004`, the text in part `0000` key `01`.
pub fn comment(text: &str) -> Step {
    Step {
        parts: BTreeMap::from([(
            0,
            Part {
                name: Some(text.into()),
                ..Part::default()
            },
        )]),
        ..step(COMMENT, 0, 0x0004)
    }
}

/// A comment's text.
pub fn comment_text(s: &Step) -> Option<&str> {
    s.parts.get(&0)?.name.as_deref()
}

/// One button of Show Custom Dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DialogButton {
    /// The label as plain text (part key `01`).
    pub text: String,
    /// The label's calculation (parts `0005`–`0007`).
    pub label: Option<Calc>,
    /// « Valider »: the input fields are written back.
    pub commit: bool,
}

/// The target of a Show Custom Dialog input field (SCR-21 v1.1 §2.3.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InputTarget {
    Field(FieldRef),
    /// `$name` or `$$name`: occurrence 0, field 32, the name in part
    /// [`TARGET_PART`] + *n*.
    Variable(String),
}

/// One input field of Show Custom Dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DialogInput {
    pub target: InputTarget,
    /// Its label (parts `0002`–`0004`).
    pub label: Option<Calc>,
    /// « Utiliser le caractère de mot de passe » (key `03` of parts
    /// `0000`–`0002`).
    pub password: bool,
}

/// Show Custom Dialog's options (SCR-21 §2.3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CustomDialog {
    pub title: Option<Calc>,
    pub message: Option<Calc>,
    /// Buttons 1–3; button 1 is the default, at the right.
    pub buttons: [Option<DialogButton>; 3],
    /// Input fields 1–3; one without a target is not stored.
    pub inputs: [Option<DialogInput>; 3],
}

/// Key `10` of parts `0001`/`0002`: record bytes 6–19 for `t` (fillers
/// and leftovers zero, repetition 1).
fn input_ref(t: &InputTarget) -> Result<Vec<u8>, ScriptError> {
    let r = match t {
        InputTarget::Field(f) => ObjRef::Field(*f),
        InputTarget::Variable(_) => ObjRef::Variable,
    };
    Ok([&encode_ref(Some(r), 0)?[..], &[0, 0, 0, 1]].concat())
}

/// Show Custom Dialog: flags `4005`; input field 1's target as the
/// reference (repetition 1), 2 and 3 in key `10` of parts `0001` and
/// `0002`, a variable's name in part `0020` + *n* key `01`, « mot de
/// passe » in key `03` of parts `0000`–`0002`; title / message / input
/// labels in parts `0000`–`0004`, button texts in key `01` of parts
/// `0000`–`0002`, « valider » in key `03` of parts `0003`–`0005`, button
/// label calculations in parts `0005`–`0007` (§2.3, v1.1 §2.3.1).
pub fn show_custom_dialog(d: CustomDialog) -> Step {
    let mut parts: BTreeMap<u16, Part> = BTreeMap::new();
    let mut calc = |n: u16, c: Option<Calc>| {
        if let Some(c) = c {
            parts.entry(n).or_default().calc = Some(c);
        }
    };
    calc(0, d.title);
    calc(1, d.message);
    for (n, i) in (2u16..).zip(&d.inputs) {
        calc(n, i.as_ref().and_then(|i| i.label.clone()));
    }
    let mut s = step(SHOW_CUSTOM_DIALOG, 0, 0x4005);
    for (n, i) in (0u16..).zip(&d.inputs) {
        let Some(i) = i else { continue };
        parts.entry(n).or_default().k03 = Some(vec![u8::from(i.password)]);
        if let InputTarget::Variable(v) = &i.target {
            parts.entry(TARGET_PART + n).or_default().name = Some(v.clone());
        }
        if n == 0 {
            s.reference = Some(match &i.target {
                InputTarget::Field(f) => ObjRef::Field(*f),
                InputTarget::Variable(_) => ObjRef::Variable,
            });
            s.repetition = 1;
        } else {
            // An id too long for the 10 bytes is not stored.
            parts.entry(n).or_default().k10 = input_ref(&i.target).ok();
        }
    }
    for (i, b) in (0u16..).zip(&d.buttons) {
        // SCR-21 D05: `00` for a button not used too.
        let commit = b.as_ref().is_some_and(|b| b.commit);
        parts.entry(i + 3).or_default().k03 = Some(vec![u8::from(commit)]);
        let Some(b) = b else { continue };
        parts.entry(i).or_default().name = Some(b.text.clone());
        if let Some(c) = &b.label {
            parts.entry(i + 5).or_default().calc = Some(c.clone());
        }
    }
    s.parts = parts;
    s
}

/// The [`CustomDialog`] of a stored step (button `n` present when its
/// text or label is stored or it commits; input `n` when its target is).
pub fn custom_dialog_of(s: &Step) -> CustomDialog {
    let calc = |n: u16| s.parts.get(&n).and_then(|p| p.calc.clone());
    let buttons = [0u16, 1, 2].map(|i| {
        let text = s.parts.get(&i).and_then(|p| p.name.clone());
        let commit = s.parts.get(&(i + 3)).and_then(|p| p.k03.clone());
        let label = calc(i + 5);
        // An unused button has its « valider » too, off.
        let commit = commit.is_some_and(|v| v.iter().any(|&b| b != 0));
        (text.is_some() || commit || label.is_some()).then(|| DialogButton {
            text: text.unwrap_or_default(),
            label,
            commit,
        })
    });
    let inputs = [0u16, 1, 2].map(|n| {
        let r = match n {
            0 => s.reference,
            _ => {
                let b = s.parts.get(&n)?.k10.as_ref()?;
                let b: [u8; 10] = b.get(..10)?.try_into().ok()?;
                decode_ref(&b).ok()?.0
            }
        };
        let target = match r? {
            ObjRef::Field(f) => InputTarget::Field(f),
            ObjRef::Variable => {
                InputTarget::Variable(s.parts.get(&(TARGET_PART + n))?.name.clone()?)
            }
            ObjRef::Object(_) => return None,
        };
        let password = s.parts.get(&n).and_then(|p| p.k03.as_ref());
        Some(DialogInput {
            target,
            label: calc(2 + n),
            password: password.is_some_and(|v| v.iter().any(|&b| b != 0)),
        })
    });
    CustomDialog {
        title: calc(0),
        message: calc(1),
        buttons,
        inputs,
    }
}

/// Allow Formatting Bar: on is `0000 0003` (observed, 🔸 why 3), off
/// `0000 0000` (🔸).
pub fn allow_formatting_bar(on: bool) -> Step {
    Step {
        param2: if on { 3 } else { 0 },
        ..step(ALLOW_FORMATTING_BAR, 0, 0)
    }
}

/// Refresh Object / Refresh Portal / Set Session Identifier: flags `4000`,
/// the calculation (object name, identifier) in part `0000`.
pub fn named_step(code: u16, name: Calc) -> Step {
    Step {
        parts: BTreeMap::from([(0, calc_part(name))]),
        ..step(code, 0, HAS_CALC)
    }
}

/// Install Menu Set (SCH-08 v1.5 §2.7): flags `0008`, a new step names
/// no set (`02 01 00` at bytes 6–8).
pub fn install_menu_set() -> Step {
    Step {
        reference: Some(ObjRef::Object(0)),
        ..step(INSTALL_MENU_SET, 0, 0x0008)
    }
}

/// Install Menu Set's *UseAsFileDefault* flag (SCH-08 v1.5 §2.7).
pub const USE_AS_FILE_DEFAULT: u16 = 0x0200;

/// Open File / Close File's flag (SCH-05 v1.1 §2.3).
pub const FILE_FLAG: u16 = 0x0010;
/// Open File « ouvrir masqué ».
pub const OPEN_HIDDEN: u16 = 0x0100;

/// Open File [`source`] (SCH-05 v1.1 §2.3): an empty reference, flags
/// `0010` (`0110` hidden), the source in [`Step::source`] (`05/<step>`
/// key `20`).
pub fn open_file(source: u32, hidden: bool) -> Step {
    let flags = if hidden {
        FILE_FLAG | OPEN_HIDDEN
    } else {
        FILE_FLAG
    };
    Step {
        source: Some(source),
        ..step(OPEN_FILE, 0, flags)
    }
}

/// Close File [`source`]: flags `0010`, the source as [`open_file`].
pub fn close_file(source: u32) -> Step {
    Step {
        source: Some(source),
        ..step(CLOSE_FILE, 0, FILE_FLAG)
    }
}

/// Enter Find Mode, no pause.
pub fn enter_find_mode() -> Step {
    step(ENTER_FIND_MODE, 0, 0)
}

/// Enter Browse Mode [Pause] (SCR-11 v1.1 §2.8): bytes 24–25 `0100`
/// with pause, no flags.
pub fn enter_browse_mode(pause: bool) -> Step {
    Step {
        param2: if pause { 0x0100 } else { 0 },
        ..step(ENTER_BROWSE_MODE, 0, 0)
    }
}

/// Enter Preview Mode [Pause] (PRN-01 v1.2 §2.5): no pause = param
/// `00000000`, flags `0000`; 🔸 the pause as for [`enter_browse_mode`],
/// bytes 24–25 `0100`.
pub fn enter_preview_mode(pause: bool) -> Step {
    Step {
        param2: if pause { 0x0100 } else { 0 },
        ..step(ENTER_PREVIEW_MODE, 0, 0)
    }
}

/// Perform Find, no stored request.
pub fn perform_find() -> Step {
    step(PERFORM_FIND, 0, 0)
}

/// Open Transaction; its parameter is set by [`link_branches`].
pub fn open_transaction() -> Step {
    step(OPEN_TRANSACTION, 0, 0)
}

/// Commit Transaction; its parameter is set by [`link_branches`].
pub fn commit_transaction() -> Step {
    step(COMMIT_TRANSACTION, 0, 0)
}

/// Revert Transaction, no option: `0000 0000`.
pub fn revert_transaction() -> Step {
    step(REVERT_TRANSACTION, 0, 0)
}

/// Set Revert Transaction on Error [`on`]: `0000 0003` / `0000 0001`.
pub fn set_revert_on_error(on: bool) -> Step {
    on_off(SET_REVERT_ON_ERROR, on)
}

/// Show All Records (SCR-15).
pub fn show_all() -> Step {
    step(SHOW_ALL, 0, 0)
}

/// Show Omitted Only.
pub fn show_omitted() -> Step {
    step(SHOW_OMITTED, 0, 0)
}

/// Omit Record.
pub fn omit_record() -> Step {
    step(OMIT_RECORD, 0, 0)
}

/// Omit Multiple Records [`count`]: the count in part `0000`; without
/// dialog `4080`.
pub fn omit_multiple(count: Calc, dialog: bool) -> Step {
    Step {
        parts: BTreeMap::from([(0, calc_part(count))]),
        ..step(
            OMIT_MULTIPLE,
            0,
            HAS_CALC | if dialog { 0 } else { NO_DIALOG },
        )
    }
}

/// `step` with « Rétablir » when `restore`.
fn restoring(code: u16, restore: bool, flags: u16) -> Step {
    Step {
        param2: if restore { RESTORE_PARAM } else { 0 },
        ..step(code, 0, flags | if restore { RESTORE } else { 0 })
    }
}

/// Sort Records: a stored order (`0A`) when `order` is given; without
/// dialog `0080` (`8080` with the order).
pub fn sort_records(order: Option<Vec<SortEntry>>, dialog: bool) -> Step {
    Step {
        sort: order.clone(),
        ..restoring(
            SORT_RECORDS,
            order.is_some(),
            if dialog { 0 } else { NO_DIALOG },
        )
    }
}

/// Unsort Records.
pub fn unsort() -> Step {
    step(UNSORT, 0, 0)
}

/// Modify Last Find.
pub fn modify_last_find() -> Step {
    step(MODIFY_LAST_FIND, 0, 0)
}

fn with_requests(code: u16, requests: Vec<StoredRequest>) -> Step {
    let restore = !requests.is_empty();
    Step {
        requests: restore.then_some(requests),
        ..restoring(code, restore, 0)
    }
}

/// Perform Find [restore `requests`]; no request = [`perform_find`].
pub fn perform_find_with(requests: Vec<StoredRequest>) -> Step {
    with_requests(PERFORM_FIND, requests)
}

/// Constrain Found Set [restore `requests`].
pub fn constrain_found_set(requests: Vec<StoredRequest>) -> Step {
    with_requests(CONSTRAIN_FOUND_SET, requests)
}

/// Extend Found Set [restore `requests`].
pub fn extend_found_set(requests: Vec<StoredRequest>) -> Step {
    with_requests(EXTEND_FOUND_SET, requests)
}

/// A field step with « Sélectionner tout » (`1000`) and the low bits
/// `low`, on repetition 1.
fn insert(code: u16, field: FieldRef, low: u16) -> Step {
    Step {
        reference: Some(ObjRef::Field(field)),
        repetition: 1,
        ..step(code, 0, SELECT_ALL | low)
    }
}

/// Insert Text [Select; `field`; `text`] (SCR-13): `1005`, the text in
/// part `0000` key `01`.
pub fn insert_text(field: FieldRef, text: &str) -> Step {
    let named = Part {
        name: Some(text.into()),
        ..Part::default()
    };
    Step {
        parts: BTreeMap::from([(0, named)]),
        ..insert(INSERT_TEXT, field, 5)
    }
}

/// Insert Current Date [Select; `field`]: `1001`.
pub fn insert_current_date(field: FieldRef) -> Step {
    insert(INSERT_CURRENT_DATE, field, 1)
}

/// Insert Current Time [Select; `field`]: `1001`.
pub fn insert_current_time(field: FieldRef) -> Step {
    insert(INSERT_CURRENT_TIME, field, 1)
}

/// Insert Current User Name [Select; `field`]: `1001`.
pub fn insert_current_user_name(field: FieldRef) -> Step {
    insert(INSERT_CURRENT_USER, field, 1)
}

/// Insert From Index [Select; `field`] (storage only; 🔸 flags chosen).
pub fn insert_from_index(field: FieldRef) -> Step {
    insert(INSERT_FROM_INDEX, field, 1)
}

/// Relookup Field Contents [no dialog; `field`] (storage only; 🔸 flags
/// chosen).
pub fn relookup(field: FieldRef) -> Step {
    Step {
        reference: Some(ObjRef::Field(field)),
        repetition: 1,
        ..step(RELOOKUP, 0, NO_DIALOG)
    }
}

/// What Replace Field Contents writes (SCR-13 §2.1), the mode in part
/// `0001` key `03`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Replace {
    /// Mode 1: the current record's contents.
    Current,
    /// Mode 2: serial numbers.
    Serial {
        /// Part `0003` key `01` (custom start).
        start: String,
        /// Part `0002` key `03`.
        increment: u32,
        /// « use entry options » (part `0005`, SCR-13 v1.1 §2.1.1).
        entry_options: bool,
        /// « update entry options » (part `0004`).
        update: bool,
    },
    /// Mode 3: a calculation in part `0000`.
    Calc(Calc),
}

/// The parsed mode of a Replace Field Contents step.
pub fn replace_mode(s: &Step) -> Option<Replace> {
    let k03 = |p: u16| s.parts.get(&p)?.k03.clone();
    let word = |p: u16| {
        let v = k03(p)?;
        Some(u32::from_be_bytes(v.as_slice().try_into().ok()?))
    };
    let on = |p: u16| k03(p).is_some_and(|v| v.iter().any(|&b| b != 0));
    match word(1)? {
        1 => Some(Replace::Current),
        2 => Some(Replace::Serial {
            start: s.parts.get(&3)?.name.clone().unwrap_or_default(),
            increment: word(2).unwrap_or(1),
            entry_options: on(5),
            update: on(4),
        }),
        3 => Some(Replace::Calc(s.parts.get(&0)?.calc.clone()?)),
        _ => None,
    }
}

/// Replace Field Contents [no dialog; `field`; `how`]: flags `4081`
/// (calculation), `0085` (serial), `0081` (current contents).
pub fn replace_field_contents(field: FieldRef, how: Replace) -> Step {
    let k03 = |v: Vec<u8>| Part {
        k03: Some(v),
        ..Part::default()
    };
    let mode = |n: u32| (1, k03(n.to_be_bytes().to_vec()));
    let (flags, parts) = match how {
        Replace::Current => (0x0081, vec![mode(1)]),
        Replace::Calc(c) => (HAS_CALC | 0x0081, vec![(0, calc_part(c)), mode(3)]),
        Replace::Serial {
            start,
            increment,
            entry_options,
            update,
        } => {
            let start = Part {
                name: Some(start),
                ..Part::default()
            };
            let flag = |b: bool| k03(vec![u8::from(b)]);
            (
                0x0085,
                vec![
                    mode(2),
                    (2, k03(increment.to_be_bytes().to_vec())),
                    (3, start),
                    (4, flag(update)),
                    (5, flag(entry_options)),
                    (6, flag(false)),
                ],
            )
        }
    };
    Step {
        reference: Some(ObjRef::Field(field)),
        repetition: 1,
        parts: parts.into_iter().collect(),
        ..step(REPLACE_FIELD_CONTENTS, 0, flags)
    }
}

/// Fills the jump targets (positions from 0) of the block steps (SCR-10
/// §2.2, REC-07 v1.2 §2.6); a nested block is skipped whole:
/// - If / Else If: the next Else If, Else or End If of the same block;
///   Else: its End If; End If: 0;
/// - Loop: its End Loop; Exit Loop If: the End Loop of the innermost
///   loop; End Loop: its Loop;
/// - Open and Commit Transaction: the position of the Commit.
///
/// Unclosed blocks keep what they have.
pub fn link_branches(steps: &mut [Step]) {
    enum Open {
        If(usize),
        Loop(usize, Vec<usize>),
        Tx(usize),
    }
    let pos = |i: usize| u16::try_from(i).unwrap_or(u16::MAX);
    let mut stack: Vec<Open> = vec![];
    for i in 0..steps.len() {
        match (steps[i].code, stack.last_mut()) {
            (IF, _) => stack.push(Open::If(i)),
            (ELSE_IF | ELSE, Some(Open::If(last))) => {
                steps[*last].param = pos(i);
                *last = i;
            }
            (END_IF, Some(Open::If(last))) => {
                steps[*last].param = pos(i);
                steps[i].param = 0;
                stack.pop();
            }
            (LOOP, _) => stack.push(Open::Loop(i, vec![])),
            (EXIT_LOOP_IF, _) => {
                if let Some(Open::Loop(_, exits)) =
                    stack.iter_mut().rev().find(|o| matches!(o, Open::Loop(..)))
                {
                    exits.push(i);
                }
            }
            (END_LOOP, Some(Open::Loop(start, exits))) => {
                let start = *start;
                for &j in exits.iter().chain([&start]) {
                    steps[j].param = pos(i);
                }
                steps[i].param = pos(start);
                stack.pop();
            }
            (OPEN_TRANSACTION, _) => stack.push(Open::Tx(i)),
            (COMMIT_TRANSACTION, Some(Open::Tx(start))) => {
                steps[*start].param = pos(i);
                steps[i].param = pos(i);
                stack.pop();
            }
            _ => {}
        }
    }
}

/// What an entry of `11` is (§2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Script,
    Folder,
    FolderEnd,
    Separator,
}

/// One entry `11/05/<id>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScriptEntry {
    pub id: u32,
    /// `10`.
    pub name: String,
    /// `F0`, 0 when absent.
    pub f0: u64,
    /// `F1`, 0 when absent.
    pub f1: u64,
    /// `13`, raw (`00000000` for a script).
    pub k13: Option<Vec<u8>>,
    /// `04` decoded, with each step's parts.
    pub steps: Vec<Step>,
    /// `05/00`: the last step number used.
    pub last_step: Option<u32>,
    pub uid: Option<Vec<u8>>,
    pub meta: Meta,
}

impl ScriptEntry {
    pub fn kind(&self) -> Kind {
        if self.f0 & F0_FOLDER != 0 {
            Kind::Folder
        } else if self.f0 & F0_END != 0 {
            Kind::FolderEnd
        } else if self.name == "-" && self.k13.is_none() {
            Kind::Separator
        } else {
            Kind::Script
        }
    }

    pub fn in_menu(&self) -> bool {
        self.f0 & F0_HIDDEN == 0
    }

    pub fn full_access(&self) -> bool {
        self.f1 & F1_FULL_ACCESS != 0
    }
}

/// The header `11/01` (§2.1).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptHeader {
    /// `00`.
    pub last_id: Option<u32>,
    /// `04`.
    pub count: u32,
    /// `01`: name collation key → id.
    pub by_name: BTreeMap<Key, u32>,
    /// `03`: display position (from 1) → id.
    pub order: BTreeMap<u32, u32>,
    /// `07/<id>`: id → (name, `F0`, `F1`).
    pub names: BTreeMap<u32, (String, u64, u64)>,
    /// `08` (🔸 16 bytes).
    pub k08: Option<Vec<u8>>,
    /// `20` (🔸 `04`).
    pub flag: Option<Vec<u8>>,
    pub uid: Option<Vec<u8>>,
    pub meta: Meta,
}

/// The display tree of `11/01/03` (§4 "Listing scripts").
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TreeNode {
    Script(u32),
    Separator(u32),
    Folder {
        id: u32,
        /// The folder end's id; `None` when the order has none.
        end: Option<u32>,
        children: Vec<TreeNode>,
    },
}

fn base() -> Vec<Key> {
    vec![vec![SCRIPTS]]
}

fn header() -> Vec<Key> {
    join(&base(), &[&[HEADER]])
}

fn entry_path(id: u32) -> Result<FullKey, ScriptError> {
    let key = key_number(id).ok_or(TableError::NoId)?;
    Ok(join(&base(), &[&[ENTRIES], &key]))
}

pub(crate) fn flags(m: &Items, at: &[Key], k: u8) -> u64 {
    get(m, join(at, &[&[k]]))
        .and_then(|v| Some(u64::from_be_bytes(v.as_slice().try_into().ok()?)))
        .unwrap_or(0)
}

fn header_of(m: &Items) -> ScriptHeader {
    let c = read_cat(m, &base());
    let n = join(&header(), &[&[NAMES]]);
    let mut names = BTreeMap::new();
    for k in m.keys() {
        if k.full.len() == n.len() + 2 && k.full.starts_with(&n) && k.full[n.len() + 1] == [NAME] {
            let at = &k.full[..=n.len()];
            if let (Some(id), Some(name)) = (parse_key_number(&at[n.len()]), get_text(m, &k.full)) {
                names.insert(id, (name, flags(m, at, F0), flags(m, at, F1)));
            }
        }
    }
    ScriptHeader {
        last_id: c.last_id,
        count: c.count,
        by_name: c.names,
        order: c.order,
        names,
        k08: get(m, join(&header(), &[&[0x08]])).cloned(),
        flag: get(m, join(&header(), &[&[FLAG]])).cloned(),
        uid: c.uid,
        meta: c.meta,
    }
}

/// The parts under `<entry>/05`, by step number.
fn parts_of(m: &Items, e: &[Key]) -> BTreeMap<u32, BTreeMap<u16, Part>> {
    let c = join(e, &[&[CALCS]]);
    let mut out: BTreeMap<u32, BTreeMap<u16, Part>> = BTreeMap::new();
    for (k, _) in under(m, &c) {
        let (Some(s), Some(p)) = (k.full.get(c.len()), k.full.get(c.len() + 1)) else {
            continue;
        };
        // A value of the step itself under a 2-byte key, not a part.
        if k.kind == ItemKind::Value && k.full.len() == c.len() + 2 {
            continue;
        }
        let (Some(step), Ok(part)) = (parse_key_number(s), <[u8; 2]>::try_from(p.as_slice()))
        else {
            continue;
        };
        let part = u16::from_be_bytes(part);
        let parts = out.entry(step).or_default();
        if parts.contains_key(&part) {
            continue;
        }
        let at = &k.full[..c.len() + 2];
        let f = join(at, &[&[FORMULA]]);
        // Over 1 000 bytes, cut as every value (STO-03b).
        let form = |k: u8| read_cut(m, &join(&f, &[&[k]])).ok().flatten();
        let calc = form(EXEC).map(|exec| Calc {
            source: form(SOURCE).unwrap_or_default(),
            exec,
        });
        parts.insert(
            part,
            Part {
                name: get_text(m, &join(at, &[&[PART_NAME]])),
                k03: get(m, join(at, &[&[PART_03]])).cloned(),
                k10: get(m, join(at, &[&[PART_10]])).cloned(),
                calc,
                table: get(m, join(at, &[&[PART_TABLE]])).and_then(|v| parse_id_value(v)),
                paths: get(m, join(at, &[&[PART_PATH]]))
                    .and_then(|v| crate::occurrences::parse_paths(v)),
            },
        );
    }
    out
}

/// What is under each step node of `<entry>/05` that [`Step`] does not
/// model, or that did not read into `parts`, by step number, keys from the
/// step node on.
fn kept_of(
    m: &Items,
    e: &[Key],
    parts: &BTreeMap<u32, BTreeMap<u16, Part>>,
) -> BTreeMap<u32, Items> {
    let c = join(e, &[&[CALCS]]);
    let mut out: BTreeMap<u32, Items> = BTreeMap::new();
    for (k, v) in under(m, &c) {
        let Some(rel) = k.full.get(c.len() + 1..).filter(|r| !r.is_empty()) else {
            continue;
        };
        let Some(step) = parse_key_number(&k.full[c.len()]) else {
            continue;
        };
        let known = match *rel[0].as_slice() {
            [UID | SORT | SOURCE_REF] => true,
            [k] => RAW_KEYS.contains(&k),
            // A part: its marker and what [`Part`] holds.
            [a, b] => {
                let part = u16::from_be_bytes([a, b]);
                let part = parts.get(&step).and_then(|p| p.get(&part));
                match rel.get(1).map(Vec::as_slice) {
                    None => k.kind == ItemKind::Marker,
                    Some(&[PART_NAME | PART_03 | PART_10]) => true,
                    Some(&[FORMULA]) => part.is_some_and(|p| p.calc.is_some()),
                    Some(&[PART_TABLE]) => part.is_some_and(|p| p.table.is_some()),
                    Some(&[PART_PATH]) => part.is_some_and(|p| p.paths.is_some()),
                    _ => false,
                }
            }
            _ => false,
        };
        if known {
            continue;
        }
        let key = ItemKey {
            full: rel.to_vec(),
            kind: k.kind,
        };
        out.entry(step).or_default().insert(key, v.clone());
    }
    out
}

/// `0A`: 2 bytes of options ([`sort_options`]) and a 2-byte count
/// (FND-D2 R1), then that many SCH-04 §2.3 sort entries.
pub(crate) fn sort_of(v: &[u8]) -> Option<Vec<SortEntry>> {
    let (&[_, _, a, b], mut r) = v.split_first_chunk::<4>()?;
    let mut out = vec![];
    for _ in 0..u16::from_be_bytes([a, b]) {
        let (e, rest) = SortEntry::take(r)?;
        out.push(e);
        r = rest;
    }
    r.is_empty().then_some(out)
}

/// The options of a stored sort order `0A` ([`Step::sort_options`]).
fn sort_options(v: &[u8]) -> u16 {
    v.first_chunk().map_or(0, |b| u16::from_be_bytes(*b))
}

/// A criterion key: `00`, the occurrence and the field as [`id_value`]s.
fn criterion_key(f: FieldRef) -> Option<Key> {
    Some([vec![0], id_value(f.occurrence)?, id_value(f.field)?].concat())
}

fn parse_criterion_key(k: &[u8]) -> Option<FieldRef> {
    let (&0, r) = k.split_first()? else {
        return None;
    };
    let (o, r) = r.split_at_checked(usize::from(*r.first()?) + 1)?;
    Some(FieldRef {
        occurrence: parse_id_value(o)?,
        field: parse_id_value(r)?,
    })
}

/// `06/06` under step node `sp`: key `00` the count, `<n>` request n.
fn requests_of(m: &Items, sp: &[Key]) -> Option<Vec<StoredRequest>> {
    let base = join(sp, &[&[REQUESTS], &[REQUESTS]]);
    let n = parse_id_value(get(m, join(&base, &[&[0]]))?)?;
    // A damaged count: a request may be empty, so the items do not bound it.
    let n = usize::try_from(n).ok().filter(|n| *n <= 10_000)?;
    let mut out = vec![StoredRequest::default(); n];
    for k in m.keys().filter(|k| {
        k.kind == ItemKind::Value && k.full.len() == base.len() + 2 && k.full.starts_with(&base)
    }) {
        let Some(q) = parse_key_number(&k.full[base.len()])
            .and_then(|i| out.get_mut(usize::try_from(i).ok()?.checked_sub(1)?))
        else {
            continue;
        };
        let key = &k.full[base.len() + 1];
        if key.as_slice() == [0] {
            q.omit = true;
        } else if let (Some(f), Some(t)) = (parse_criterion_key(key), get_text(m, &k.full)) {
            q.criteria.push((f, t));
        }
    }
    Some(out)
}

/// Writes [`Step::sort`] and [`Step::requests`] under step node `sp`.
fn write_stored(m: &mut Items, sp: &[Key], s: &Step) -> Result<(), ScriptError> {
    let bad = ScriptError::Malformed("stored sort or request");
    if let Some(order) = &s.sort {
        let n = u16::try_from(order.len()).map_err(|_| bad.clone())?;
        let mut v = [s.sort_options.to_be_bytes(), n.to_be_bytes()].concat();
        for e in order {
            e.encode(&mut v).ok_or(bad.clone())?;
        }
        m.insert(ItemKey::value(join(sp, &[&[SORT]])), v);
    }
    let Some(reqs) = &s.requests else {
        return Ok(());
    };
    let r = join(sp, &[&[REQUESTS]]);
    let r5 = join(&r, &[&[0x05]]);
    let r6 = join(&r, &[&[REQUESTS]]);
    for at in [&r, &r5, &r6] {
        marker(m, at);
    }
    let n = u32::try_from(reqs.len()).map_err(|_| bad.clone())?;
    // The numbers of the requests, as a set of records (SCR-15 §2.4).
    for (k, v) in crate::postings::set_entries(&(1..=n).collect()) {
        m.insert(ItemKey::value(join(&r5, &[&k])), v);
    }
    m.insert(
        ItemKey::value(join(&r6, &[&[0]])),
        id_value(n).ok_or(TableError::NoId)?,
    );
    for (i, q) in (1u32..).zip(reqs) {
        let rp = join(&r6, &[&key_number(i).ok_or(TableError::NoId)?]);
        marker(m, &rp);
        if q.omit {
            m.insert(ItemKey::value(join(&rp, &[&[0]])), vec![]);
        }
        for (f, text) in &q.criteria {
            let key = criterion_key(*f).ok_or(bad.clone())?;
            set_text(m, &join(&rp, &[&key]), text)?;
        }
    }
    Ok(())
}

fn scripts_of(m: &Items) -> Result<BTreeMap<u32, ScriptEntry>, ScriptError> {
    let mut out = BTreeMap::new();
    for e in read_cat(m, &base()).entries.into_values() {
        let at = entry_path(e.id)?;
        let mut parts = parts_of(m, &at);
        let mut kept = kept_of(m, &at, &parts);
        let mut steps = decode_steps(&read_cut(m, &join(&at, &[&[STEPS]]))?.unwrap_or_default())?;
        // `05/00` is the last step number, not a step.
        for s in steps.iter_mut().filter(|s| s.number != 0) {
            s.parts = parts.remove(&u32::from(s.number)).unwrap_or_default();
            s.kept = kept.remove(&u32::from(s.number)).unwrap_or_default();
            let sk = key_number(u32::from(s.number)).ok_or(TableError::NoId)?;
            let sp = join(&at, &[&[CALCS], &sk]);
            s.uid = get(m, join(&sp, &[&[UID]])).cloned();
            let sort = get(m, join(&sp, &[&[SORT]]));
            s.sort = sort.and_then(|v| sort_of(v));
            s.sort_options = sort.map_or(0, |v| sort_options(v));
            s.requests = requests_of(m, &sp);
            // Requests that do not read are kept as they are.
            if s.requests.is_some() {
                s.kept.retain(|k, _| k.full[0] != [REQUESTS]);
            }
            s.source = get(m, join(&sp, &[&[SOURCE_REF]])).and_then(|v| parse_id_value(v));
            s.raw = RAW_KEYS
                .iter()
                .filter_map(|&k| Some((k, read_cut(m, &join(&sp, &[&[k]])).ok()??)))
                // A sort order that does not read is kept as it is.
                .chain(sort.filter(|_| s.sort.is_none()).map(|v| (SORT, v.clone())))
                .collect();
        }
        let s = ScriptEntry {
            id: e.id,
            name: e.name,
            f0: flags(m, &at, F0),
            f1: flags(m, &at, F1),
            k13: get(m, join(&at, &[&[K13]])).cloned(),
            steps,
            last_step: get(m, join(&at, &[&[CALCS], &[0]])).and_then(|v| parse_id_value(v)),
            uid: e.uid,
            meta: read_meta(m, &at),
        };
        out.insert(e.id, s);
    }
    Ok(out)
}

/// The header of the catalog `11`.
pub fn read_script_header(file: &[u8]) -> Result<ScriptHeader, FileError> {
    Ok(header_of(&crate::tables::items_under(file, &base())?))
}

/// Every entry of `11` (scripts, folders, folder ends, separators), by id,
/// with decoded steps and their parts.
pub fn read_scripts(file: &[u8]) -> Result<BTreeMap<u32, ScriptEntry>, ScriptError> {
    scripts_of(&crate::tables::items_under(file, &base())?)
}

/// The display tree (§4): `11/01/03` in position order, folders opened by
/// `F0` & 1 and closed by `F0` & 2.
pub fn read_script_tree(file: &[u8]) -> Result<Vec<TreeNode>, ScriptError> {
    let m = crate::tables::items_under(file, &base())?;
    let all = scripts_of(&m)?;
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
            Kind::Script => TreeNode::Script(id),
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

pub(crate) fn put_flags(m: &mut Items, at: &[Key], k: u8, v: u64) {
    let key = ItemKey::value(join(at, &[&[k]]));
    if v == 0 {
        m.remove(&key);
    } else {
        m.insert(key, v.to_be_bytes().to_vec());
    }
}

/// Writes `04` and the `05` subtree of entry `e`: numbers 0 get numbers
/// after the last one used, `05/00` is the highest number.
/// A value stored whole up to 1 000 bytes, else cut (LAY-02 v1.2 §2.1):
/// `<at>/00` = the total length (4 bytes), then 1 000-byte pieces under
/// `<at>/01`, `<at>/02`… (the last shorter). Used by the step list `04`,
/// a layout's object block `07`, its parts' object lists `07` and the runs
/// of a layout's styled text.
pub(crate) fn read_cut(m: &Items, at: &[Key]) -> Result<Option<Vec<u8>>, ScriptError> {
    let bad = |w| ScriptError::Malformed(w);
    if let Some(v) = get(m, at.to_vec()) {
        return Ok(Some(v.clone()));
    }
    let Some(head) = get(m, join(at, &[&[0]])) else {
        return Ok(None);
    };
    let total = <[u8; 4]>::try_from(head.as_slice()).map_err(|_| bad("cut length"))?;
    let total = u32::from_be_bytes(total) as usize;
    let mut out = vec![];
    let mut n = 1;
    while out.len() < total {
        let k = key_number(n).ok_or(bad("cut piece"))?;
        let piece = get(m, join(at, &[&k])).ok_or(bad("cut piece"))?;
        if piece.is_empty() {
            return Err(bad("cut piece"));
        }
        out.extend_from_slice(piece);
        n += 1;
    }
    (out.len() == total)
        .then_some(Some(out))
        .ok_or(bad("cut length"))
}

/// Writes `b` at `at` in [`read_cut`]'s form.
pub(crate) fn write_cut(m: &mut Items, at: &[Key], b: &[u8]) -> Result<(), ScriptError> {
    remove_under(m, at);
    if b.len() <= SLICE_LEN {
        m.insert(ItemKey::value(at.to_vec()), b.to_vec());
        return Ok(());
    }
    marker(m, at);
    let len = u32::try_from(b.len()).map_err(|_| ScriptError::Malformed("cut length"))?;
    m.insert(
        ItemKey::value(join(at, &[&[0]])),
        len.to_be_bytes().to_vec(),
    );
    for (n, piece) in (1u32..).zip(b.chunks(SLICE_LEN)) {
        let k = key_number(n).ok_or(TableError::NoId)?;
        m.insert(ItemKey::value(join(at, &[&k])), piece.to_vec());
    }
    Ok(())
}

fn write_steps(m: &mut Items, e: &[Key], steps: &[Step]) -> Result<(), ScriptError> {
    let c = join(e, &[&[CALCS]]);
    let old = get(m, join(&c, &[&[0]])).and_then(|v| parse_id_value(v));
    let mut last = steps
        .iter()
        .map(|s| u32::from(s.number))
        .chain(old)
        .max()
        .unwrap_or(0);
    let mut seen = std::collections::BTreeSet::new();
    let mut steps = steps.to_vec();
    for s in &mut steps {
        if s.number == 0 {
            last += 1;
            s.number = u16::try_from(last).map_err(|_| TableError::NoId)?;
        }
        if !seen.insert(s.number) {
            return Err(ScriptError::Malformed("duplicate step number"));
        }
    }
    let mut rec = Vec::with_capacity(steps.len() * STEP_LEN);
    for s in &steps {
        rec.extend(encode_step(s)?);
    }
    write_cut(m, &join(e, &[&[STEPS]]), &rec)?;
    remove_under(m, &c);
    if last == 0 {
        return Ok(());
    }
    marker(m, &c);
    m.insert(
        ItemKey::value(join(&c, &[&[0]])),
        id_value(last).ok_or(TableError::NoId)?,
    );
    for s in steps.iter().filter(|s| {
        !s.parts.is_empty()
            || s.sort.is_some()
            || s.requests.is_some()
            || s.source.is_some()
            || !s.raw.is_empty()
            || !s.kept.is_empty()
    }) {
        let sk = key_number(u32::from(s.number)).ok_or(TableError::NoId)?;
        let sp = join(&c, &[&sk]);
        marker(m, &sp);
        let uid = s.uid.clone().unwrap_or_else(new_uid);
        m.insert(ItemKey::value(join(&sp, &[&[UID]])), uid);
        for (k, v) in &s.kept {
            let full = sp.iter().chain(&k.full).cloned().collect();
            m.insert(ItemKey { full, kind: k.kind }, v.clone());
        }
        write_stored(m, &sp, s)?;
        if let Some(src) = s.source {
            let v = id_value(src).ok_or(TableError::NoId)?;
            m.insert(ItemKey::value(join(&sp, &[&[SOURCE_REF]])), v);
        }
        for (k, v) in (s.raw.iter()).filter(|(k, _)| **k != SORT || s.sort.is_none()) {
            write_cut(m, &join(&sp, &[&[*k]]), v)?;
        }
        for (n, p) in &s.parts {
            let pp = join(&sp, &[&n.to_be_bytes()]);
            marker(m, &pp);
            if let Some(name) = &p.name {
                set_text(m, &join(&pp, &[&[PART_NAME]]), name)?;
            }
            if let Some(v) = &p.k03 {
                m.insert(ItemKey::value(join(&pp, &[&[PART_03]])), v.clone());
            }
            if let Some(v) = &p.k10 {
                m.insert(ItemKey::value(join(&pp, &[&[PART_10]])), v.clone());
            }
            if let Some(t) = p.table {
                let v = id_value(t).ok_or(TableError::NoId)?;
                m.insert(ItemKey::value(join(&pp, &[&[PART_TABLE]])), v);
            }
            if let Some(paths) = &p.paths {
                let v = crate::occurrences::encode_paths(paths).ok_or(TableError::NoId)?;
                m.insert(ItemKey::value(join(&pp, &[&[PART_PATH]])), v);
            }
            if let Some(calc) = &p.calc {
                let f = join(&pp, &[&[FORMULA]]);
                marker(m, &f);
                m.insert(ItemKey::value(join(&f, &[&[CONTEXT]])), vec![0x01, 0x00]);
                write_cut(m, &join(&f, &[&[SOURCE]]), &calc.source)?;
                write_cut(m, &join(&f, &[&[EXEC]]), &calc.exec)?;
            }
        }
    }
    Ok(())
}

fn place(m: &mut Items, new: &[u32], parent: Option<u32>) -> Result<(), ScriptError> {
    let all = scripts_of(m)?;
    place_in(m, &base(), new, parent, |id| {
        all.get(&id).map(ScriptEntry::kind)
    })
}

/// The display order of catalog `cat` (`11`, layouts `04`) with `new`
/// inserted at the end of folder `parent` (before its end), or at the end
/// of the list. `kind` tells folders and folder ends.
pub(crate) fn place_in(
    m: &mut Items,
    cat: &[Key],
    new: &[u32],
    parent: Option<u32>,
    kind: impl Fn(u32) -> Option<Kind>,
) -> Result<(), ScriptError> {
    let order = join(cat, &[&[HEADER], &[ORDER_INDEX]]);
    let mut list: Vec<u32> = read_cat(m, cat)
        .order
        .into_values()
        .filter(|id| !new.contains(id))
        .collect();
    let at = match parent {
        None => list.len(),
        Some(p) => {
            let start = list
                .iter()
                .position(|&i| i == p)
                .filter(|_| kind(p) == Some(Kind::Folder))
                .ok_or(ScriptError::NotFolder(p))?;
            let mut depth = 0;
            let mut end = list.len();
            for (i, id) in list.iter().enumerate().skip(start) {
                match kind(*id) {
                    Some(Kind::Folder) => depth += 1,
                    Some(Kind::FolderEnd) => {
                        depth -= 1;
                        if depth == 0 {
                            end = i;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            end
        }
    };
    list.splice(at..at, new.iter().copied());
    m.retain(|k, _| {
        !(k.kind == ItemKind::Value
            && k.full.len() == order.len() + 1
            && k.full.starts_with(&order))
    });
    for (pos, id) in (1u32..).zip(list) {
        m.insert(
            ItemKey::value(join(&order, &[&pos.to_be_bytes()])),
            id_value(id).ok_or(TableError::NoId)?,
        );
    }
    Ok(())
}

/// Adds one entry, unless a script has full access: [`add_entry`], then
/// `F0` / `F1` in the entry and in header `07/<id>`, and `20`. A name index
/// key already taken is kept.
fn add(m: &mut Items, name: &str, f0: u64, f1: u64, who: Author<'_>) -> Result<u32, ScriptError> {
    if has_full_access(m) {
        return Err(ScriptError::FullAccess);
    }
    Ok(add_to(m, &base(), name, f0, f1, who)?.0)
}

/// The scripts of `file` that run with full access privileges, whatever
/// their steps are.
pub fn full_access_scripts(file: &[u8]) -> Result<std::collections::BTreeSet<u32>, ScriptError> {
    let m = items_under(file, &base())?;
    let mut out = std::collections::BTreeSet::new();
    for id in read_cat(&m, &base()).entries.into_keys() {
        if flags(&m, &entry_path(id)?, F1) & F1_FULL_ACCESS != 0 {
            out.insert(id);
        }
    }
    Ok(out)
}

/// Whether a script of `file` has the full-access flag: its list of
/// scripts cannot change ([`ScriptError::FullAccess`]).
pub fn any_full_access(file: &[u8]) -> Result<bool, FileError> {
    Ok(has_full_access(&items_under(file, &base())?))
}

/// Whether an entry of `11`, or its header copy `01/07/<id>`, has `F1`.
fn has_full_access(m: &Items) -> bool {
    let (e, n) = (join(&base(), &[&[ENTRIES]]), join(&header(), &[&[NAMES]]));
    m.iter().any(|(k, v)| {
        k.kind == ItemKind::Value
            && k.full.last().is_some_and(|x| x.as_slice() == [F1])
            && [&e, &n]
                .iter()
                .any(|b| k.full.len() == b.len() + 2 && k.full.starts_with(b))
            && v.iter().any(|&b| b != 0)
    })
}

/// [`add`] in catalog `cat`; returns the id, the entry path and the
/// header summary path `01/07/<id>`.
pub(crate) fn add_to(
    m: &mut Items,
    cat: &[Key],
    name: &str,
    f0: u64,
    f1: u64,
    who: Author<'_>,
) -> Result<(u32, FullKey, FullKey), ScriptError> {
    let header = || join(cat, &[&[HEADER]]);
    let nk = ItemKey::value(join(&header(), &[&[NAME_INDEX], &collation_key(name).0]));
    let held = m.get(&nk).cloned();
    let (id, e) = add_entry(m, cat, 1, name, None, who)?;
    if let Some(v) = held {
        m.insert(nk, v);
    }
    put_flags(m, &e, F0, f0);
    put_flags(m, &e, F1, f1);
    let key = key_number(id).ok_or(TableError::NoId)?;
    let n = join(&header(), &[&[NAMES]]);
    marker(m, &n);
    let at = join(&n, &[&key]);
    marker(m, &at);
    set_text(m, &join(&at, &[&[NAME]]), name)?;
    put_flags(m, &at, F0, f0);
    put_flags(m, &at, F1, f1);
    m.entry(ItemKey::value(join(&header(), &[&[FLAG]])))
        .or_insert_with(|| vec![0x04]);
    Ok((id, e, at))
}

fn checked(m: &Items, name: &str) -> Result<String, ScriptError> {
    let all = scripts_of(m)?;
    let taken = all
        .values()
        .filter(|s| matches!(s.kind(), Kind::Script | Kind::Folder));
    Ok(check_name(name, taken.map(|s| s.name.as_str()))?.name)
}

/// What a new script is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScriptDef {
    pub name: String,
    /// Cleared: `F0` = 8.
    pub in_menu: bool,
    /// `F1` = 1.
    pub full_access: bool,
    pub steps: Vec<Step>,
}

/// Creates a script (§2.1): the entry with `10`, `13` = `00000000`, the
/// flags, `04` and the step calculations; the header indexes, `07/<id>`,
/// `00` and `04`. It goes at the end of folder `parent`, or of the list.
pub fn create_script(
    file: &mut Vec<u8>,
    def: &ScriptDef,
    parent: Option<u32>,
    who: Author<'_>,
    layout: Layout,
) -> Result<u32, ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    let name = checked(&m, &def.name)?;
    let f0 = if def.in_menu { 0 } else { F0_HIDDEN };
    let id = add(&mut m, &name, f0, u64::from(def.full_access), who)?;
    let e = entry_path(id)?;
    m.insert(ItemKey::value(join(&e, &[&[K13]])), vec![0; 4]);
    write_steps(&mut m, &e, &def.steps)?;
    place(&mut m, &[id], parent)?;
    commit(file, &before, &m, layout).map_err(TableError::from)?;
    Ok(id)
}

/// Creates a folder and its end `--` (§2.2), at the end of folder `parent`
/// or of the list. Returns (folder id, end id).
pub fn create_folder(
    file: &mut Vec<u8>,
    name: &str,
    parent: Option<u32>,
    who: Author<'_>,
    layout: Layout,
) -> Result<(u32, u32), ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    let name = checked(&m, name)?;
    let id = add(&mut m, &name, F0_FOLDER, 0, who)?;
    let end = add(&mut m, "--", F0_END, 0, who)?;
    place(&mut m, &[id, end], parent)?;
    commit(file, &before, &m, layout).map_err(TableError::from)?;
    Ok((id, end))
}

/// Creates a separator `-` (§2.2) at the end of folder `parent` or of the
/// list.
pub fn create_separator(
    file: &mut Vec<u8>,
    parent: Option<u32>,
    who: Author<'_>,
    layout: Layout,
) -> Result<u32, ScriptError> {
    let before = items(file)?;
    let mut m = before.clone();
    let id = add(&mut m, "-", 0, 0, who)?;
    place(&mut m, &[id], parent)?;
    commit(file, &before, &m, layout).map_err(TableError::from)?;
    Ok(id)
}

fn script_items(file: &[u8], id: u32) -> Result<(Items, ScriptEntry), ScriptError> {
    let m = items(file)?;
    let s = scripts_of(&m)?
        .remove(&id)
        .filter(|s| s.kind() == Kind::Script)
        .ok_or(TableError::NotFound(id))?;
    Ok((m, s))
}

/// Replaces the steps of script `id` with `steps`. Numbers given are kept
/// (so unchanged steps keep their calculations' place); 0 gets a new one.
pub fn replace_steps(
    file: &mut Vec<u8>,
    id: u32,
    steps: &[Step],
    who: Author<'_>,
    layout: Layout,
) -> Result<(), ScriptError> {
    let (before, _) = script_items(file, id)?;
    let mut m = before.clone();
    let e = entry_path(id)?;
    write_steps(&mut m, &e, steps)?;
    if m != before {
        touch(&mut m, &e, who)?;
    }
    commit(file, &before, &m, layout).map_err(TableError::from)?;
    Ok(())
}

/// Appends `steps` to script `id`, each with a new number.
pub fn add_steps(
    file: &mut Vec<u8>,
    id: u32,
    steps: &[Step],
    who: Author<'_>,
    layout: Layout,
) -> Result<(), ScriptError> {
    let (_, s) = script_items(file, id)?;
    let new = steps.iter().map(|s| Step {
        number: 0,
        ..s.clone()
    });
    let all: Vec<Step> = s.steps.into_iter().chain(new).collect();
    replace_steps(file, id, &all, who, layout)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A damaged count of stored find requests makes no list of that size.
    #[test]
    fn damaged_request_count() {
        let of = |n: u32| {
            let at = vec![vec![1], vec![REQUESTS], vec![REQUESTS], vec![0]];
            let m = Items::from([(ItemKey::value(at), id_value(n).unwrap_or_default())]);
            requests_of(&m, &[vec![1]]).map(|r| r.len())
        };
        assert_eq!((of(2), of(4_000_000)), (Some(2), None));
    }
}
