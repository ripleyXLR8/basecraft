//! Layout mode (M6): the layout canvas with rulers, grid, guides and part
//! labels, the tools, selection, move and resize with snapping, the Arrange
//! commands (align, distribute, resize, z-order, group, lock), the
//! clipboard, parts, undo/redo, the Inspector (Position, Styles,
//! Appearance, Data) and the dialogs that place fields, portals, tab
//! controls and buttons. The Layouts menu (new, duplicate, delete) writes
//! to the file through `fmp12::schema_edit` ([`run_layout_op`]).
//!
//! The designer edits a copy of the layout. FileMaker asks whether to save
//! when the user leaves the layout; "Save" copies the edit into the open
//! document, and File › Save writes it to the `.fmp12` through
//! `fmp12::save::save_layouts`.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, StrokeKind, Vec2};
use fmp12::layouts::{Bounds, Layout, LayoutObject, Part, anchor, field_flags, part};
use fmp12::theme::{self, Length, NORMAL, ObjectStyle, PropsExt, Rgba, SELF, TEXT, Unit, prop};

use crate::Doc;
use crate::i18n::tr;
use crate::layout_setup::t as setup_t;
use crate::look::{self, Look};
use fmstore::undo::Action;

pub(crate) mod controls_ui;
#[cfg(test)]
mod fms_corpus;
#[cfg(test)]
mod lay09_tests;
#[cfg(test)]
mod lay14_tests;
pub(crate) mod objects;
pub(crate) mod panes;
pub(crate) mod parts_ui;
pub(crate) mod report;
#[cfg(test)]
mod sweep_tests;
pub(crate) mod themes;

const RULER: f32 = 18.0;
/// Left margin holding the part labels (VIS-02: 20 pt, vertical text).
const GUTTER: f32 = 20.0;
/// Grid spacing (points), FileMaker's default major grid / 6.
const GRID: f32 = 12.0;
const HANDLE: f32 = 8.0;
/// Distance (points) within which edges snap to guides.
const SNAP: f64 = 5.0;

/// Local style of a new object: `{1: local rules (613 = 0, as FileMaker
/// writes in every local style)}`, then field 3 = object type.
const LOCAL_613: [u8; 17] = [
    0x0a, 0x0f, 0x0a, 0x0d, 0x08, 0x01, 0x10, 0x01, 0x1a, 0x07, 0x0a, 0x05, 0x08, 0xe5, 0x04, 0x18,
    0x00,
];

/// A popover's "Show title bar" (its flag; the title calculation stays).
fn title_bar_shown(p: &LayoutObject) -> bool {
    p.flags & fmp12::layouts::popover::NO_TITLE_BAR == 0
}

/// Sets a popover's "Show title bar"; a shown bar with no title gets
/// `title`.
fn show_title_bar(p: &mut LayoutObject, shown: bool, title: &str) {
    if shown {
        p.flags &= !fmp12::layouts::popover::NO_TITLE_BAR;
        if p.label.is_none() {
            p.label = Some(fmp12::save::text_literal_tokens(title));
        }
    } else {
        p.flags |= fmp12::layouts::popover::NO_TITLE_BAR;
    }
}

/// The data formats FileMaker 26 gives a field object it places: the
/// file's own (FORMAT.md §10, "Data formatting").
fn new_field_format(doc: &Doc) -> fmp12::formats::Format {
    fmp12::formats::Format::for_new_object(&doc.db.locale.formats)
}

fn new_style(object_type: u8) -> Vec<u8> {
    let mut s = LOCAL_613.to_vec();
    s.extend([0x18, object_type]);
    s
}

/// Field control styles: display value (object field 8.5), style type.
/// Radio button sets (4, 65) were checked in FileMaker's XML; a concealed
/// edit box is an edit box with ield_flags::CONCEALED.
pub(crate) const CONTROLS: [(u64, u32, &str); 7] = [
    (0, 61, "Edit box"),
    (1, 62, "Drop-down list"),
    (2, 63, "Pop-up menu"),
    (3, 64, "Checkbox set"),
    (4, 65, "Radio button set"),
    (6, 66, "Drop-down calendar"),
    (0, 61, "Concealed edit box"),
];

/// LAY-13 §2.1: what *Insertion › Rubrique/Contrôle* gives each item of
/// [`CONTROLS`] (8.1, height; all 253 wide). 8.1 without `0x100000`,
/// which FileMaker sets on the edit box and the pop-up menu but whose
/// meaning is 🔸; `0x80000` with [`field_flags::ARROW`] is the arrow or
/// calendar icon option (🔸 which of the two bits).
const INSERTED: [(u64, f64); 7] = [
    (field_flags::FO_DEFAULT, 32.0),
    (
        0x8_0000 | field_flags::ARROW | field_flags::FO_DEFAULT,
        32.0,
    ),
    (
        0x8_0000 | field_flags::ARROW | field_flags::FO_DEFAULT,
        32.0,
    ),
    (field_flags::FO_DEFAULT, 21.0),
    (field_flags::FO_DEFAULT, 21.0),
    (
        0x8_0000 | field_flags::ARROW | field_flags::FO_DEFAULT,
        32.0,
    ),
    (field_flags::CONCEALED | field_flags::FO_DEFAULT, 32.0),
];

/// Object kinds (field 1). Oval 7 and group 8 were checked in FileMaker's
/// XML (FORMAT.md §10).
mod kind {
    pub const FIELD: u64 = 1;
    pub const TEXT: u64 = 2;
    pub const GRAPHIC: u64 = 3;
    pub const LINE: u64 = 4;
    pub const RECT: u64 = 5;
    /// LAY-14 §2.1: *Rectangle arrondi*.
    pub const ROUND_RECT: u64 = 6;
    pub const OVAL: u64 = 7;
    pub const GROUP: u64 = 8;
    pub const PORTAL: u64 = 9;
    pub const BUTTON: u64 = 10;
    pub const TAB_CONTROL: u64 = 11;
    pub const TAB_PANEL: u64 = 12;
    /// Web viewer or chart.
    pub const EXTERNAL: u64 = 13;
    pub const SLIDE_PANEL: u64 = 17;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tool {
    Select,
    Text,
    Field,
    Rect,
    /// LAY-14 v1.1 §2.7: the shape tool's *Rectangle arrondi*.
    RoundRect,
    Oval,
    Line,
    Button,
    Portal,
    TabControl,
    PopoverButton,
    SlideControl,
    ButtonBar,
    WebViewer,
    Chart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Position,
    Styles,
    Appearance,
    Data,
}

/// Layouts menu commands, run on the file by [`run_layout_op`].
#[derive(Debug, Clone, PartialEq)]
pub enum LayoutOp {
    New {
        name: String,
        to: u32,
    },
    /// LAY-11: a label or envelope layout (`fmstore::labels`).
    Wizard {
        name: String,
        to: u32,
        kind: NewKind,
    },
    /// LAY-12: the Report assistant's layout (and script).
    Report {
        name: String,
        def: report::ReportDef,
    },
    Duplicate,
    Delete,
}

/// What New Layout/Report makes (LAY-11 §2.1).
#[derive(Debug, Clone, PartialEq)]
pub enum NewKind {
    Standard,
    /// *Etiquettes*: the format (J8159 by default) and the merge text.
    Labels {
        format: fmstore::labels::LabelFormat,
        content: String,
    },
    /// *Enveloppes*: the merge text.
    Envelopes {
        content: String,
    },
}

/// What to do once the "save changes?" question is answered.
#[derive(Debug, Clone, PartialEq)]
pub enum Then {
    Exit,
    /// APP-01 §2.3: to Find or Preview mode, the same layout.
    Find,
    Preview,
    Switch(usize),
    Op(LayoutOp),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    HCenter,
    Right,
    Top,
    VCenter,
    Bottom,
}

/// A guide dragged from a ruler (layout coordinates, points), stored
/// with the layout (LAY-14 §2.5).
pub use fmp12::layouts::Guide;

enum Drag {
    Move {
        start: Pos2,
        /// The layout the drag starts from (with an Alt-drag's copies).
        orig: Layout,
        /// The layout before the press: the undo step's.
        before: Box<Layout>,
        /// LAY-14 §2.3: the group member under a press on the group
        /// already selected alone; a click (no move) selects it alone.
        member: Option<u64>,
    },
    Resize {
        id: u64,
        handle: usize,
        start: Pos2,
        orig: Layout,
    },
    Part {
        index: usize,
        start: Pos2,
        orig: Layout,
    },
    Marquee {
        start: Pos2,
        now: Pos2,
        add: bool,
    },
    Create {
        start: Pos2,
        now: Pos2,
    },
    Guide(usize),
}

enum Dialog {
    /// Specify Field: rectangle drawn, table occurrence, field, create a label.
    Field {
        rect: Bounds,
        to: u32,
        field: Option<u32>,
        label: bool,
        /// A field object double-clicked: OK changes its field.
        target: Option<u64>,
        /// LAY-13 §2.1: *Insertion › Rubrique/Contrôle*, the item (an
        /// index in [`CONTROLS`]); `rect` is then the field's box.
        control: Option<usize>,
        /// LAY-09 v1.10 §2.1.1: *Insertion › Rubrique de fusion…*, OK
        /// inserts a merge field (*Adjoindre le titre* greyed).
        merge: bool,
    },
    /// Portal Setup: related occurrence, rows, fields to place in the row.
    Portal {
        rect: Bounds,
        to: u32,
        rows: u32,
        fields: Vec<u32>,
        /// After OK: « Ajouter des rubriques à la table externe » (VIS-44)
        /// with the available field picked, if any.
        adding: Option<Option<u32>>,
    },
    /// Format › Portal Setup… on a portal: related occurrence, sort,
    /// filter (its calculation text), initial row and rows.
    PortalSetup {
        id: u64,
        to: u32,
        /// « Nombre de rangées » and « Rangée initiale » as typed.
        rows: String,
        first: String,
        sort: Vec<fmp12::graph::SortKey>,
        filter_on: bool,
        filter: String,
        /// Field 15.3 as edited (deletion, scroll bar bits); sort and
        /// filter are set from `sort` and `filter_on` at OK.
        flags: u64,
        /// Alternate and active row states (style 5.1.1.3).
        alt_row: bool,
        active_row: bool,
        error: Option<String>,
        /// Open over it: 1 the sort order, 2 the filter.
        sub: u8,
    },
    NewLayout {
        name: String,
        to: u32,
        kind: NewKind,
        /// The device picked (VIS-45): 0 computer, 1 touch device, 2
        /// printer (its kinds below).
        device: Option<u8>,
        /// The layout type picked in the device's row (LAY-12 §2.1).
        ty: Option<u8>,
        /// The Report assistant, open in the dialog's window (§2.2).
        report: Option<Box<report::Assistant>>,
    },
    DeleteLayout,
}

/// Objects of a layout-history step, with their places in the z-order.
type Objs = Vec<(usize, LayoutObject)>;

/// A layout-history state: the objects a step touched, or the whole
/// layout for the other edits (Redimensionner … Formatage).
#[derive(Clone, Debug, PartialEq)]
pub enum Snap {
    Objs(Objs),
    Layout(Box<Layout>),
}

/// The layout-mode undo history (APP-04).
pub type LayoutUndo = fmstore::undo::LayoutHistory<Snap>;

/// What an edit did to the layout.
enum Step {
    New(Objs),
    Delete(Objs),
    Move(Objs, Objs),
    /// A whole-layout step (APP-04 §2.3.1: Redimensionner … Formatage).
    Other(Action),
}

impl Step {
    /// Its label's action.
    fn action(&self) -> Action {
        match self {
            Step::New(_) => Action::New,
            Step::Delete(_) => Action::Delete,
            Step::Move(..) => Action::Move,
            Step::Other(a) => *a,
        }
    }
}

/// The width the Insert menu gives a one-line text (LAY-09 v1.10–v1.11).
// ponytail: Helvetica widths at 12 points + 12 (43 and 47 pt for `<<t>>`,
// `<<n>>` as in FileMaker; within a few points elsewhere).
/// APP-11 v1.1 §2.6: the faces Format › Style sets on a text object in
/// Layout mode (its style's, as the Inspector's B I U S).
pub(crate) const LAYOUT_FACES: [fmstore::styled::Attr; 4] = [
    fmstore::styled::attr::BOLD,
    fmstore::styled::attr::ITALIC,
    fmstore::styled::attr::UNDERLINE,
    fmstore::styled::attr::STRIKE,
];

fn text_width(t: &str) -> f64 {
    f64::from(print::chart::text_width(t, 12.0, false).round()) + 12.0
}

/// A history key for object `id`.
fn undo_key(id: u64) -> u32 {
    u32::try_from(id).unwrap_or(u32::MAX)
}

/// The Fields tab's drag payload: fields of occurrence `to`.
pub(crate) struct FieldDrag {
    pub to: u32,
    pub fields: Vec<u32>,
}

/// Layout objects copied (Edit › Copy), shared by every layout.
static CLIPBOARD: std::sync::Mutex<Vec<LayoutObject>> = std::sync::Mutex::new(Vec::new());

pub struct Designer {
    /// Index of the layout in `Doc::layouts`.
    pub index: usize,
    pub layout: Layout,
    saved: Layout,
    sel: BTreeSet<u64>,
    /// Part selected by a click on its label.
    sel_part: Option<usize>,
    /// APP-04: Nouveau, Déplacer, Supprimer and the other edits
    /// (`fmstore::undo`).
    history: LayoutUndo,
    /// The layout before the edit a checkpoint announced (recorded in
    /// `history` by [`Designer::settle`]).
    undo_from: Option<Layout>,
    /// APP-04 §2.3.1: the action that edit announced (`None`: a New,
    /// Delete or Move found by [`Designer::classify`], else Formatage).
    undo_as: Option<Action>,
    tool: Tool,
    drag: Option<Drag>,
    pub(crate) tab: Tab,
    /// APP-13 v1.1 §2.4: the New Inspector window's tab.
    pub(crate) extra_tab: Tab,
    text_edit: Option<(u64, String)>,
    /// LAY-13 §2.1: the point (layout coordinates) last clicked on the
    /// empty layout, where the Insert menu centres what it makes.
    place: Option<Pos2>,
    /// LAY-09 v1.10 §2.1.1 (P17): the text object last edited in place
    /// and its selection there (start, length in characters, as shown),
    /// until the next press on the canvas: *Rubrique de fusion…* inserts
    /// there (the menu click ends the edit before the command runs).
    caret: Option<(u64, usize, usize)>,
    /// LAY-09 v1.9 (P13): the click-made text being typed, growing across.
    grow: Option<u64>,
    /// LAY-14 v1.1 §2.7: the insertion point *Insertion › Objet graphique
    /// › Texte* placed (layout coordinates, the text's top-left corner);
    /// what is typed next makes the text object there.
    text_point: Option<Pos2>,
    /// LAY-14 v1.1 §2.7: the shape the shape tool draws, chosen in its
    /// menu (Rectangle at first).
    pub shape_tool: Tool,
    /// Merge fields of the text being edited: as shown (`<<Name>>`) and
    /// as stored (by reference), to store them back the same way.
    text_refs: Vec<(String, String)>,
    /// Text objects whose text was typed (or plain text pasted) in place
    /// since the last [`Designer::apply`]: their merge fields by name are
    /// stored by reference there (LAY-09 v1.2 §2.4).
    typed: BTreeSet<u64>,
    dialog: Option<Dialog>,
    /// Layout Setup dialog (`layout_setup.rs`).
    setup: Option<crate::layout_setup::Setup>,
    /// Pending "save changes?" question.
    pub ask: Option<Then>,
    /// Change Theme, Import Themes, Save as New Style (`themes`).
    themes: themes::Themes,
    /// A request for the app: leave the layout, or run a Layouts command.
    pub pending: Option<Then>,
    /// The Objects pane's + was clicked: the app opens the add-ons chooser.
    pub open_addons: bool,
    /// Inspector property last edited: consecutive edits make one undo step.
    touched: Option<&'static str>,
    /// Display names of the named styles seen in the file (CSS name → name).
    displays: BTreeMap<String, String>,
    /// Fonts of the file's font catalog: (index = id − 128, family).
    fonts: Vec<(i64, String)>,
    next_id: u64,
    pub show_grid: bool,
    pub snap_grid: bool,
    pub show_rulers: bool,
    /// View › Inspectors › Inspector.
    pub show_inspector: bool,
    /// The Objects pane, and its tab: 0 Fields, 1 Objects, 2 Add-ons.
    pub show_objects: bool,
    pub objects_tab: u8,
    /// The Fields tab: its occurrence (`None`: the layout's), the fields
    /// selected in its list and the last one clicked (Shift range).
    pub(crate) fields_to: Option<u32>,
    pub(crate) field_sel: BTreeSet<u32>,
    pub(crate) field_anchor: Option<u32>,
    /// A tool double-clicked: it stays after drawing.
    tool_locked: bool,
    /// LAY-14 §2.5: View › Guides › Show Guides (on by default).
    pub show_guides: bool,
    /// LAY-14 v1.2 §2.8: View › Guides › Snap to Guides and View ›
    /// Dynamic Guides, both on by default.
    pub snap_guides: bool,
    pub dynamic_guides: bool,
    /// LAY-14 §2.6: View › Page Breaks (off by default).
    pub show_page_breaks: bool,
    /// LAY-14 v1.3 §2.9: page breaks, rulers and grid as last written to
    /// the preferences (they survive a restart).
    kept_view: [bool; 3],
    /// LAY-14 §2.4: the local overrides Edit › Copy Object Style took
    /// (`Some(None)`: a source without any).
    style_clip: Option<Option<Vec<u8>>>,
    /// LAY-14 §2.4: Format › Format Painter armed with these overrides.
    painter: Option<Option<Vec<u8>>>,
    /// LAY-14 §2.3: a group member was just picked by a second click
    /// (the double-click of the same click does not open it).
    member_pick: bool,
    /// Screen position of the layout's (0, 0) in the last frame.
    pub canvas_origin: Pos2,
    /// Conditional formatting, tab order, web viewer dialogs (`objects.rs`).
    extra: objects::Extra,
    /// Part Setup and Part Definition (`parts_ui.rs`).
    pub(crate) parts_ui: Option<parts_ui::Parts>,
    /// Button, Script, Button Action and Tab Control dialogs (`controls_ui.rs`).
    pub(crate) controls: controls_ui::Controls,
}

fn rect_of(b: &Bounds) -> Rect {
    Rect::from_min_max(
        egui::pos2(b.left as f32, b.top as f32),
        egui::pos2(b.right as f32, b.bottom as f32),
    )
}

fn shift(b: &mut Bounds, dx: f64, dy: f64) {
    b.top += dy;
    b.bottom += dy;
    b.left += dx;
    b.right += dx;
}

fn union(bs: impl IntoIterator<Item = Bounds>) -> Option<Bounds> {
    bs.into_iter().reduce(|a, b| Bounds {
        top: a.top.min(b.top),
        left: a.left.min(b.left),
        bottom: a.bottom.max(b.bottom),
        right: a.right.max(b.right),
    })
}

pub fn part_name(kind: u64) -> &'static str {
    tr(match kind {
        1 => "Header",
        2 => "Leading Grand Summary",
        3 => "Sub-summary",
        4 => "Body",
        5 => "Trailing Sub-summary",
        6 => "Trailing Grand Summary",
        7 => "Footer",
        0 => "Title Header",
        8 => "Title Footer",
        12 => "Top Navigation",
        13 => "Bottom Navigation",
        _ => "Part",
    })
}

/// Ids of `o`'s containers, innermost first.
fn ancestors(l: &Layout, o: &LayoutObject) -> Vec<u64> {
    let mut v = Vec::new();
    let mut p = o.parent;
    while let Some(id) = p {
        if v.contains(&id) {
            break;
        }
        v.push(id);
        p = l.objects.iter().find(|x| x.id == id).and_then(|x| x.parent);
    }
    v
}

/// `id` and everything inside it.
fn subtree(l: &Layout, id: u64) -> BTreeSet<u64> {
    l.objects
        .iter()
        .filter(|o| o.id == id || ancestors(l, o).contains(&id))
        .map(|o| o.id)
        .collect()
}

/// Front panel of a tab control: field 6, else its first panel.
fn front_panel(l: &Layout, tc: &LayoutObject) -> Option<u64> {
    tc.active_child.or_else(|| {
        l.objects
            .iter()
            .filter(|x| {
                x.parent == Some(tc.id) && matches!(x.kind, kind::TAB_PANEL | kind::SLIDE_PANEL)
            })
            .map(|x| x.id)
            .min()
    })
}

/// False for objects on a tab panel that is not in front.
fn visible(l: &Layout, o: &LayoutObject) -> bool {
    ancestors(l, o).iter().all(|a| {
        let Some(p) = l.objects.iter().find(|x| x.id == *a) else {
            return true;
        };
        if !matches!(p.kind, kind::TAB_PANEL | kind::SLIDE_PANEL) {
            return true;
        }
        let tc = p.parent.and_then(|t| l.objects.iter().find(|x| x.id == t));
        tc.is_none_or(|tc| front_panel(l, tc) == Some(p.id))
    })
}

/// LAY-04 v1.2 §2.7: whether an object style has local changes of its
/// own (`.self` properties beyond the rotation 613), and any at all.
pub(crate) fn local_changes(style_raw: &[u8]) -> (bool, bool) {
    let style = ObjectStyle::parse(style_raw);
    let own = (style.local.get(&(SELF, NORMAL))).is_some_and(|p| p.keys().any(|&n| n != 613));
    let any = own || (style.local.iter()).any(|(k, p)| *k != (SELF, NORMAL) && !p.is_empty());
    (own, any)
}

fn handles(r: Rect) -> [Pos2; 8] {
    let (c, m) = (r.center(), r.min);
    let x = r.max;
    [
        m,
        egui::pos2(c.x, m.y),
        egui::pos2(x.x, m.y),
        egui::pos2(x.x, c.y),
        x,
        egui::pos2(c.x, x.y),
        egui::pos2(m.x, x.y),
        egui::pos2(m.x, c.y),
    ]
}

fn rgba(c: Color32) -> Rgba {
    let [r, g, b, a] = c.to_srgba_unmultiplied();
    let f = |x: u8| x as f32 / 255.0;
    Rgba {
        r: f(r),
        g: f(g),
        b: f(b),
        a: f(a),
    }
}

fn pt(v: f64) -> theme::Value {
    theme::Value::Length(Length {
        value: v,
        unit: Unit::Pt,
    })
}

/// Snaps `v` to the nearest of `lines` within [`SNAP`]; the offset to add.
fn snap_to(v: f64, lines: &[f64]) -> Option<f64> {
    lines
        .iter()
        .map(|g| g - v)
        .filter(|d| d.abs() <= SNAP)
        .min_by(|a, b| a.abs().total_cmp(&b.abs()))
}

impl Designer {
    pub fn new(doc: &Doc, index: usize) -> Self {
        let layout = doc.layouts[index].clone();
        let mut displays = BTreeMap::new();
        for l in &doc.db.layouts {
            for o in &l.objects {
                if let Some(m) = fmp12::pb::Msg::parse(&o.style_raw)
                    && let (Some(n), Some(d)) = (m.str(2), m.str(4))
                {
                    displays.insert(n.to_string(), d.to_string());
                }
            }
        }
        let fonts = fmp12::theme::fonts(&doc.file)
            .unwrap_or_default()
            .into_iter()
            .filter(|(id, _)| *id >= 128)
            .map(|(id, f)| (id as i64 - 128, f))
            .collect();
        // LAY-02 v1.9 §2.10: above the layout's last object id (`05/00`),
        // as the ids of deleted objects are not reused.
        let last = fmstore::layouts::read_objects(doc.file.bytes(), layout.id)
            .ok()
            .and_then(|o| o.last_id)
            .map_or(0, u64::from);
        let next_id = layout
            .objects
            .iter()
            .map(|o| o.id)
            .max()
            .unwrap_or(0)
            .max(last)
            + 1;
        let p = crate::prefs::get();
        let view = crate::prefs::LAYOUT_VIEW.map(|k| p.flag(k));
        Designer {
            index,
            saved: layout.clone(),
            layout,
            sel: BTreeSet::new(),
            sel_part: None,
            history: LayoutUndo::default(),
            undo_from: None,
            undo_as: None,
            tool: Tool::Select,
            drag: None,
            tab: Tab::Position,
            extra_tab: Tab::Position,
            text_edit: None,
            place: None,
            caret: None,
            text_point: None,
            shape_tool: Tool::Rect,
            grow: None,
            text_refs: Vec::new(),
            typed: BTreeSet::new(),
            dialog: None,
            setup: None,
            ask: None,
            themes: Default::default(),
            pending: None,
            open_addons: false,
            touched: None,
            displays,
            fonts,
            next_id,
            // FileMaker's defaults: no grid, no rulers (VIS-02), then
            // what was last chosen (LAY-14 v1.3 §2.9).
            show_grid: view[2],
            snap_grid: false,
            show_rulers: view[1],
            show_inspector: true,
            show_objects: true,
            objects_tab: 0,
            fields_to: None,
            field_sel: BTreeSet::new(),
            field_anchor: None,
            tool_locked: false,
            show_guides: true,
            snap_guides: true,
            dynamic_guides: true,
            show_page_breaks: view[0],
            kept_view: view,
            style_clip: None,
            painter: None,
            member_pick: false,
            canvas_origin: Pos2::ZERO,
            extra: Default::default(),
            parts_ui: None,
            controls: Default::default(),
        }
    }

    /// LAY-14 v1.3 §2.9: writes page breaks, rulers and grid to the
    /// preferences once changed (application-wide, 🔸 per file not ruled
    /// out).
    pub(crate) fn keep_view(&mut self) {
        let view = [self.show_page_breaks, self.show_rulers, self.show_grid];
        if view != self.kept_view {
            self.kept_view = view;
            for (k, on) in crate::prefs::LAYOUT_VIEW.into_iter().zip(view) {
                crate::prefs::set_flag(k, on);
            }
        }
    }

    /// Whether the layout differs from its saved state.
    pub fn changed(&self) -> bool {
        self.finish_text_preview() != self.saved
    }

    fn finish_text_preview(&self) -> Layout {
        let mut l = self.layout.clone();
        if let Some((id, t)) = &self.text_edit
            && let Some(o) = l.objects.iter_mut().find(|o| o.id == *id)
        {
            let t = self.stored_text(t);
            if o.text.as_deref() != Some(t.as_str()) {
                o.text = Some(t);
                o.text_runs.clear();
            }
        }
        l
    }

    /// Edited text with the merge fields it showed by name stored by
    /// reference again (fields typed by name stay by name, as FileMaker
    /// keeps pasted ones).
    fn stored_text(&self, shown: &str) -> String {
        self.text_refs
            .iter()
            .fold(shown.to_string(), |t, (name, stored)| {
                t.replace(name, stored)
            })
    }

    /// Starts editing text object `id` in place, its merge fields spelled
    /// by name.
    fn start_text_edit(&mut self, doc: &Doc, id: u64) {
        let to = (self.layout.table_occurrence & 0xFFF) as u32;
        let text = self
            .object(id)
            .and_then(|o| o.text.clone())
            .unwrap_or_default();
        self.text_refs.clear();
        let mut rest = text.as_str();
        while let Some(a) = rest.find("<<") {
            let Some(b) = rest[a..].find(">>") else { break };
            let stored = &rest[a..a + b + 2];
            let shown = doc.db.merge_names(stored, to);
            if shown != stored {
                self.text_refs.push((shown, stored.to_string()));
            }
            rest = &rest[a + b + 2..];
        }
        self.text_edit = Some((id, doc.db.merge_names(&text, to)));
    }

    /// Copies the edited layout into the document (FileMaker's "Save").
    pub fn apply(&mut self, doc: &mut Doc) {
        self.end_text_edit();
        // LAY-06 v1.7 (V24): saved from layout mode, bit 00400000 marks
        // the selected objects, and only them.
        let sel = fmstore::layouts::SELECTED_AT_SAVE;
        for o in &mut self.layout.objects {
            if self.sel.contains(&o.id) {
                o.options |= sel;
            } else {
                o.options &= !sel;
            }
        }
        let to = (self.layout.table_occurrence & 0xFFF) as u32;
        for id in std::mem::take(&mut self.typed) {
            if let Some(o) = self.layout.objects.iter_mut().find(|o| o.id == id)
                && let Some(t) = &o.text
            {
                o.text = Some(doc.db.merge_stored(t, to));
            }
        }
        doc.layouts[self.index] = self.layout.clone();
        let l = self.layout.id;
        doc.triggers.layouts.insert(l, self.layout.triggers.clone());
        doc.triggers.objects.retain(|k, _| k.0 != l);
        for o in self
            .layout
            .objects
            .iter()
            .filter(|o| !o.triggers.is_empty())
        {
            doc.triggers.objects.insert((l, o.id), o.triggers.clone());
        }
        doc.db.pictures.append(&mut self.extra.pictures);
        match doc.db.layouts.iter_mut().find(|l| l.id == self.layout.id) {
            Some(l) => *l = self.layout.clone(),
            None => doc.db.layouts.push(self.layout.clone()),
        }
        self.saved = self.layout.clone();
    }

    /// After the file was saved: the layout as re-read (new parts get
    /// their node keys). Edits made since stay.
    pub fn reloaded(&mut self, doc: &Doc) {
        if let Some(l) = doc.layouts.iter().position(|l| l.id == self.layout.id) {
            self.index = l;
            self.layout = doc.layouts[l].clone();
            self.saved = self.layout.clone();
            self.prune_selection();
        }
    }

    /// Before an edit: what it changes is recorded once it is done.
    fn checkpoint(&mut self) {
        self.checkpoint_for(None);
    }

    /// [`Designer::checkpoint`] for an edit APP-04 §2.3.1 names `a`.
    fn checkpoint_as(&mut self, a: Action) {
        self.checkpoint_for(Some(a));
    }

    fn checkpoint_for(&mut self, a: Option<Action>) {
        self.settle();
        self.undo_from = Some(self.layout.clone());
        self.undo_as = a;
        self.touched = None;
    }

    /// Records the edit announced by the last checkpoint.
    fn settle(&mut self) {
        if let Some(before) = self.undo_from.take() {
            self.record(before, self.undo_as);
        }
    }

    /// APP-04: an edit from layout `before` to the current one is the
    /// whole-layout step `named`, when given; else `Nouveau` (objects
    /// added), `Supprimer` (removed) or `Déplacer` (moved, same size), one
    /// step for all the objects it touches, or a whole-layout `Formatage`.
    /// `None`: no change.
    fn classify(&self, before: &Layout, named: Option<Action>) -> Option<Step> {
        if *before == self.layout {
            return None;
        }
        if let Some(a) = named {
            return Some(Step::Other(a));
        }
        let (b, after) = (&before.objects, &self.layout.objects);
        let pick = |from: &[LayoutObject], other: &[LayoutObject]| -> Objs {
            from.iter()
                .enumerate()
                .filter(|(_, o)| !other.iter().any(|x| x.id == o.id))
                .map(|(i, o)| (i, o.clone()))
                .collect()
        };
        let (gone, added) = (pick(b, after), pick(after, b));
        let (mut from, mut to) = (Objs::new(), Objs::new());
        for (i, o) in b.iter().enumerate() {
            if let Some(j) = after.iter().position(|x| x.id == o.id)
                && after[j] != *o
            {
                from.push((i, o.clone()));
                to.push((j, after[j].clone()));
            }
        }
        let moved = |(_, a): &(usize, LayoutObject), (_, b): &(usize, LayoutObject)| {
            let size = |o: &LayoutObject| {
                (
                    o.bounds.bottom - o.bounds.top,
                    o.bounds.right - o.bounds.left,
                )
            };
            let same = LayoutObject {
                bounds: b.bounds.clone(),
                ..a.clone()
            };
            same == *b && size(a) == size(b)
        };
        let rest_same = || {
            let mut l = before.clone();
            l.objects = after.clone();
            l == self.layout
        };
        Some(match (gone.is_empty(), added.is_empty(), from.is_empty()) {
            (true, false, true) if rest_same() => Step::New(added),
            (false, true, true) if rest_same() => Step::Delete(gone),
            (true, true, false)
                if rest_same() && from.iter().zip(&to).all(|(a, b)| moved(a, b)) =>
            {
                Step::Move(from, to)
            }
            _ => Step::Other(Action::Format),
        })
    }

    /// Records the edit from layout `before` to the current one
    /// ([`Designer::classify`]).
    fn record(&mut self, before: Layout, named: Option<Action>) {
        // ponytail: the step's key is its lowest object id, so moves of
        // two selections sharing it merge.
        let key = |v: &Objs| v.iter().map(|(_, o)| o.id).min().map_or(0, undo_key);
        match self.classify(&before, named) {
            None => {}
            Some(Step::New(o)) => self.history.created(key(&o), Snap::Objs(o)),
            Some(Step::Delete(o)) => self.history.deleted(key(&o), Snap::Objs(o)),
            Some(Step::Move(a, b)) => self.history.moved(key(&a), Snap::Objs(a), Snap::Objs(b)),
            Some(Step::Other(a)) => {
                let after = Snap::Layout(Box::new(self.layout.clone()));
                let before = Snap::Layout(Box::new(before));
                self.history.changed(a, 0, before, after);
            }
        }
    }

    /// Puts a state back: objects `out` leave, `back` return at their
    /// places; a whole-layout `back` replaces the layout.
    fn restore(&mut self, out: Option<Snap>, back: Option<Snap>) {
        if let Some(Snap::Layout(l)) = back {
            self.layout = *l;
            self.prune_selection();
            return;
        }
        let objs = |s: Option<Snap>| match s {
            Some(Snap::Objs(v)) => v,
            _ => Objs::new(),
        };
        let (out, back) = (objs(out), objs(back));
        let ids: BTreeSet<u64> = out.iter().chain(&back).map(|(_, o)| o.id).collect();
        self.layout.objects.retain(|o| !ids.contains(&o.id));
        for (i, o) in back {
            let i = i.min(self.layout.objects.len());
            self.layout.objects.insert(i, o);
        }
        self.prune_selection();
    }

    /// Checkpoint for an Inspector edit of `what` (coalesced: recorded
    /// when another edit, an undo or a redo comes).
    fn touch(&mut self, what: &'static str) {
        if self.touched != Some(what) {
            // APP-04 §2.3.1: every Inspector change is Formatage.
            self.checkpoint_as(Action::Format);
            self.touched = Some(what);
        }
    }

    pub fn undo(&mut self) {
        self.end_text_edit();
        self.settle();
        if let Some(e) = self.history.undo() {
            let (out, back) = (e.after.clone(), e.before.clone());
            self.restore(out, back);
        }
        self.touched = None;
    }

    pub fn redo(&mut self) {
        self.settle();
        if let Some(e) = self.history.redo() {
            let (out, back) = (e.before.clone(), e.after.clone());
            self.restore(out, back);
        }
        self.touched = None;
    }

    /// The actions of the next undo and redo for the Edit menu
    /// ([`crate::editing::undo_labels`]).
    pub fn undo_steps(&mut self) -> (Option<Action>, Option<Action>) {
        // An Inspector edit in progress stays one step.
        if self.touched.is_none() {
            self.settle();
        }
        if let Some(s) = (self.undo_from.as_ref()).and_then(|b| self.classify(b, self.undo_as)) {
            return (Some(s.action()), None);
        }
        self.history.next_actions()
    }

    /// The layout id and its history, kept over a trip to Browse mode
    /// (APP-04 §2.3).
    pub fn into_history(mut self) -> (u32, LayoutUndo) {
        self.settle();
        (self.layout.id, self.history)
    }

    /// Takes back the history kept for this layout.
    pub fn with_history(mut self, kept: Option<(u32, LayoutUndo)>) -> Self {
        if let Some((_, h)) = kept.filter(|(id, _)| *id == self.layout.id) {
            self.history = h;
        }
        self
    }

    fn prune_selection(&mut self) {
        let ids: BTreeSet<u64> = self.layout.objects.iter().map(|o| o.id).collect();
        self.sel.retain(|i| ids.contains(i));
        if self.sel_part.is_some_and(|p| p >= self.layout.parts.len()) {
            self.sel_part = None;
        }
    }

    pub fn select_all(&mut self) {
        self.sel_part = None;
        self.sel = self
            .layout
            .objects
            .iter()
            .filter(|o| o.parent.is_none())
            .map(|o| o.id)
            .collect();
    }

    /// Selects `ids` (the UI tests).
    #[cfg(test)]
    pub fn select(&mut self, ids: impl IntoIterator<Item = u64>) {
        self.sel = ids.into_iter().collect();
        self.sel_part = None;
    }

    pub fn selection(&self) -> Vec<u64> {
        self.sel.iter().copied().collect()
    }

    pub fn has_selection(&self) -> bool {
        !self.sel.is_empty()
    }

    /// APP-12 §2.4: Find/Replace in Layout mode selects the next text
    /// object after the selection (layout order, from the first after the
    /// last one) whose text holds a match; false when none does.
    /// ponytail: FileMaker was seen re-measuring the labels it found
    /// (🔸, not done); text in other objects (buttons) is not searched.
    pub(crate) fn find_text(&mut self, fr: &engine::replace::FindReplace) -> bool {
        let objs = &self.layout.objects;
        let n = objs.len();
        let from = objs
            .iter()
            .rposition(|o| self.sel.contains(&o.id))
            .map_or(0, |i| i + 1);
        let hit = (0..n)
            .map(|k| &objs[(from + k) % n])
            .find(|o| {
                o.kind == fmp12::layouts::kind::TEXT
                    && o.text.as_deref().is_some_and(|t| !fr.matches(t).is_empty())
            })
            .map(|o| o.id);
        if let Some(id) = hit {
            self.sel = [id].into();
            self.sel_part = None;
        }
        hit.is_some()
    }

    fn locked(o: &LayoutObject) -> bool {
        o.options & fmp12::layouts::LOCKED != 0
    }

    /// Deletes the selected objects and everything inside them (locked
    /// objects stay), or the selected part (APP-08 v1.1 §2.3: one with
    /// objects asks first).
    pub fn delete_selection(&mut self) {
        if self.sel.is_empty() {
            if let Some(p) = self.sel_part {
                self.delete_selected_part(p);
            }
            return;
        }
        let l = &self.layout;
        let picked: Vec<u64> = l
            .objects
            .iter()
            .filter(|o| self.sel.contains(&o.id) && !Self::locked(o))
            .map(|o| o.id)
            .collect();
        if picked.is_empty() {
            return;
        }
        let gone: BTreeSet<u64> = picked.iter().flat_map(|id| subtree(l, *id)).collect();
        self.checkpoint();
        self.layout.objects.retain(|o| !gone.contains(&o.id));
        self.sel.retain(|i| !gone.contains(i));
    }

    /// Selected objects not inside another selected object: moving a
    /// container moves its contents (their bounds are relative). Locked
    /// objects do not move.
    fn movable(&self) -> BTreeSet<u64> {
        let l = &self.layout;
        l.objects
            .iter()
            .filter(|o| self.sel.contains(&o.id) && !Self::locked(o))
            .filter(|o| !ancestors(l, o).iter().any(|a| self.sel.contains(a)))
            .map(|o| o.id)
            .collect()
    }

    pub fn nudge(&mut self, dx: f64, dy: f64) {
        let ids = self.movable();
        if ids.is_empty() {
            return;
        }
        // Consecutive moves merge into one step (APP-04).
        self.checkpoint();
        for o in self
            .layout
            .objects
            .iter_mut()
            .filter(|o| ids.contains(&o.id))
        {
            shift(&mut o.bounds, dx, dy);
        }
    }

    /// Keyboard: arrows move (Shift = 10 pt), Delete, Escape, undo/redo,
    /// clipboard, duplicate.
    pub fn keys(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some()
            || self.setup.is_some()
            || self.ask.is_some()
            || self.tab_order_open()
        {
            return;
        }
        if self.text_edit.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.end_text_edit();
            }
            return;
        }
        if ctx.memory(|m| m.focused()).is_some() {
            return;
        }
        use egui::{Key, Modifiers};
        let cmd = Modifiers::COMMAND;
        let (redo, undo, all, dup) = ctx.input_mut(|i| {
            let r = i.consume_key(cmd | Modifiers::SHIFT, Key::Z) || i.consume_key(cmd, Key::Y);
            (
                r,
                i.consume_key(cmd, Key::Z),
                i.consume_key(cmd, Key::A),
                i.consume_key(cmd, Key::D),
            )
        });
        // Copy, cut and paste arrive as events (egui turns the shortcuts into them).
        let (copy, cut, paste) = ctx.input(|i| {
            let mut c = (false, false, false);
            for e in &i.events {
                match e {
                    egui::Event::Copy => c.0 = true,
                    egui::Event::Cut => c.1 = true,
                    egui::Event::Paste(_) => c.2 = true,
                    egui::Event::Key {
                        key: Key::V,
                        pressed: true,
                        modifiers,
                        ..
                    } if modifiers.command => c.2 = true,
                    _ => {}
                }
            }
            c
        });
        if redo {
            self.redo();
        } else if undo {
            self.undo();
        }
        if all {
            self.select_all();
        }
        // The system clipboard gets the objects' XML (`fmclip::layout_keys`).
        if copy || cut {
            self.copy();
        }
        // APP-08 v1.1 §2.3: Cut leaves a selected part alone.
        if cut && !self.sel.is_empty() {
            self.delete_selection();
        }
        if paste {
            self.paste();
        }
        if dup {
            self.duplicate();
        }
        let (step, del, esc, arrows) = ctx.input_mut(|i| {
            let step = if i.modifiers.shift { 10.0 } else { 1.0 };
            let del = i.consume_key(Modifiers::NONE, Key::Delete)
                || i.consume_key(Modifiers::NONE, Key::Backspace);
            let esc = i.consume_key(Modifiers::NONE, Key::Escape);
            let mut a = (0.0, 0.0);
            for (k, d) in [
                (Key::ArrowLeft, (-1.0, 0.0)),
                (Key::ArrowRight, (1.0, 0.0)),
                (Key::ArrowUp, (0.0, -1.0)),
                (Key::ArrowDown, (0.0, 1.0)),
            ] {
                for m in [Modifiers::NONE, Modifiers::SHIFT] {
                    while i.consume_key(m, k) {
                        a.0 += d.0;
                        a.1 += d.1;
                    }
                }
            }
            (step, del, esc, a)
        });
        if arrows != (0.0, 0.0) {
            self.nudge(arrows.0 * step, arrows.1 * step);
        }
        if del {
            self.delete_selection();
        }
        if esc {
            self.sel.clear();
            self.sel_part = None;
            self.tool = Tool::Select;
            self.tool_locked = false;
        }
    }

    /// LAY-09 v1.9 §2.5 (P13): the click-made text being typed is as
    /// wide as its text at `size` points, from the point clicked.
    // ponytail: Helvetica widths (`print::chart::text_width`), within a
    // few points of Arial's; the font's own advances when a sheet needs it.
    pub fn grow_text(&mut self, size: f32) {
        let Some((id, buf)) = &self.text_edit else {
            return;
        };
        if self.grow != Some(*id) {
            return;
        }
        let w = f64::from(print::chart::text_width(buf, size, false).ceil()).max(1.0);
        let id = *id;
        if let Some(o) = self.layout.objects.iter_mut().find(|o| o.id == id) {
            o.bounds.right = o.bounds.left + w;
        }
    }

    fn end_text_edit(&mut self) {
        self.grow = None;
        if let Some((id, t)) = self.text_edit.take() {
            let t = self.stored_text(&t);
            // A text made in this session keeps the bit `02` its gesture
            // gave (LAY-09 v1.8–v1.9); one read from a file keeps its own
            // 7.1 when written.
            let new = !self.saved.objects.iter().any(|o| o.id == id);
            let placeholders = fmstore::layouts::text_flags_for(&t);
            self.text_refs.clear();
            let cur = self
                .layout
                .objects
                .iter()
                .find(|o| o.id == id)
                .and_then(|o| o.text.clone());
            if cur.as_deref() != Some(t.as_str()) {
                self.checkpoint();
                if let Some(o) = self.layout.objects.iter_mut().find(|o| o.id == id) {
                    // LAY-09 v1.11 §2.1.4: one layout calculation per
                    // `<<ƒ:…>>` left in the text (A8 with one).
                    o.text_calcs.truncate(t.matches("<<ƒ").count());
                    let calc = if o.text_calcs.is_empty() {
                        0
                    } else {
                        fmstore::layouts::TEXT_CALC
                    };
                    o.text = Some(t);
                    // LAY-09 v1.5 §2.5: typed text sets the placeholder
                    // bit by what it holds.
                    o.text_flags = o
                        .text_flags
                        .filter(|_| new)
                        .map(|f| f & fmstore::layouts::TEXT_WRAP | placeholders | calc);
                    self.typed.insert(id);
                    // ponytail: style runs index the old text; an edited
                    // text loses them (FileMaker keeps them per character).
                    o.text_runs.clear();
                }
            }
        }
    }

    pub fn set_tool(&mut self, t: Tool) {
        self.end_text_edit();
        self.caret = None;
        self.text_point = None;
        self.tool = t;
        self.tool_locked = false;
    }

    /// A tool double-clicked: it stays selected after drawing.
    pub fn lock_tool(&mut self, t: Tool) {
        self.set_tool(t);
        self.tool_locked = t != Tool::Select;
    }

    /// The tool in use.
    pub fn current_tool(&self) -> Tool {
        self.tool
    }

    pub fn open_setup(&mut self) {
        self.setup = Some(crate::layout_setup::Setup::new(&self.layout));
    }

    /// Layouts › New Layout/Report…: asks for a name and an occurrence.
    pub fn open_new_layout(&mut self, doc: &Doc) {
        let to = (self.layout.table_occurrence & 0xFFF) as u32;
        // FileMaker's « Modèle n°3 » (VIS-45): the next number not taken.
        let name = (doc.db.layouts.len() + 1..)
            .map(|n| {
                if crate::i18n::french() {
                    format!("Modèle n°{n}")
                } else {
                    format!("Layout #{n}")
                }
            })
            .find(|n| doc.db.layouts.iter().all(|l| &l.name != n))
            .unwrap_or_default();
        self.dialog = Some(Dialog::NewLayout {
            name,
            to,
            kind: NewKind::Standard,
            device: None,
            ty: None,
            report: None,
        });
    }

    /// Layouts › Delete Layout…: asks first.
    pub fn open_delete_layout(&mut self) {
        self.dialog = Some(Dialog::DeleteLayout);
    }

    fn alloc_id(&mut self) -> u64 {
        let max = self.layout.objects.iter().map(|o| o.id).max().unwrap_or(0);
        self.next_id = self.next_id.max(max + 1);
        self.next_id += 1;
        self.next_id - 1
    }

    /// Adds a new object on top of the others and selects it. New objects
    /// are anchored left and top, FileMaker's default.
    fn add(&mut self, mut o: LayoutObject) -> u64 {
        o.id = self.alloc_id();
        if o.options == 0 {
            o.options = anchor::LEFT | anchor::TOP;
        }
        let id = o.id;
        self.layout.objects.insert(0, o);
        self.sel = BTreeSet::from([id]);
        id
    }

    fn object(&self, id: u64) -> Option<&LayoutObject> {
        self.layout.objects.iter().find(|o| o.id == id)
    }

    fn object_mut(&mut self, id: u64) -> Option<&mut LayoutObject> {
        self.layout.objects.iter_mut().find(|o| o.id == id)
    }

    /// Topmost visible object under `p` (layout coordinates), preferring
    /// the innermost one (a field in a portal rather than the portal); a
    /// click inside a group picks the group.
    fn hit(&self, p: Pos2) -> Option<u64> {
        Some(self.outer_group(self.hit_inner(p)?))
    }

    /// Specify Field for field object `id`: the field it shows changed
    /// (a double-click, APP-10's *Rubrique…*).
    fn specify_field(&mut self, id: u64) {
        let Some(o) = self.object(id).filter(|o| o.kind == kind::FIELD) else {
            return;
        };
        let (to, field) = o
            .field
            .map_or(((self.layout.table_occurrence & 0xFFF) as u32, None), |f| {
                ((f.0 & 0xFFF) as u32, Some(f.1 as u32))
            });
        self.dialog = Some(Dialog::Field {
            rect: o.bounds.clone(),
            to,
            field,
            label: false,
            target: Some(id),
            control: None,
            merge: false,
        });
    }

    /// [`Designer::specify_field`] for the one object selected.
    pub fn specify_selected_field(&mut self) {
        if let (1, Some(&id)) = (self.sel.len(), self.sel.first()) {
            self.specify_field(id);
        }
    }

    /// [`Designer::hit`] without going up to the group.
    fn hit_inner(&self, p: Pos2) -> Option<u64> {
        let l = &self.layout;
        l.objects
            .iter()
            // A panel is not picked: a click in it is its control's (a
            // slide panel dragged alone came out of its control).
            .filter(|o| {
                !matches!(o.kind, kind::TAB_PANEL | kind::SLIDE_PANEL | kind::GROUP)
                    && visible(l, o)
            })
            .filter(|o| rect_of(&l.absolute(o)).expand(3.0).contains(p))
            .max_by_key(|o| {
                let depth = ancestors(l, o).len();
                // Earlier in the list = more in front; max_by_key keeps the last max.
                let pos = l.objects.iter().position(|x| x.id == o.id).unwrap_or(0);
                (depth, usize::MAX - pos)
            })
            .map(|o| o.id)
    }

    /// What a double-click at `p` opens. Inside a group, the first
    /// double-click selects the object under the pointer (then dragged,
    /// formatted or double-clicked on its own); the group is not opened.
    // ponytail: a member dragged outside its group leaves the group's
    // bounds as they were; refit them if that shows up.
    fn dbl_target(&mut self, p: Pos2) -> Option<u64> {
        if std::mem::take(&mut self.member_pick) {
            return None;
        }
        let (outer, inner) = (self.hit(p)?, self.hit_inner(p)?);
        if outer == inner || self.sel.contains(&inner) {
            return Some(inner);
        }
        self.sel = BTreeSet::from([inner]);
        None
    }

    /// The outermost group containing `id`, or `id`.
    fn outer_group(&self, id: u64) -> u64 {
        let l = &self.layout;
        let Some(o) = self.object(id) else { return id };
        ancestors(l, o)
            .into_iter()
            .rfind(|a| self.object(*a).is_some_and(|x| x.kind == kind::GROUP))
            .unwrap_or(id)
    }

    fn handle_at(&self, p: Pos2) -> Option<(u64, usize)> {
        for id in &self.sel {
            let Some(o) = self.object(*id) else { continue };
            if Self::locked(o) {
                continue;
            }
            let r = rect_of(&self.layout.absolute(o));
            if let Some(h) = handles(r).iter().position(|h| h.distance(p) <= HANDLE) {
                return Some((*id, h));
            }
        }
        None
    }

    /// Part whose bottom boundary is at `y`.
    fn boundary_at(&self, y: f32) -> Option<usize> {
        self.layout
            .parts
            .iter()
            .position(|p| ((p.top + p.height) as f32 - y).abs() <= 3.0)
    }

    /// Part that contains `y`.
    fn part_at(&self, y: f32) -> Option<usize> {
        self.layout
            .parts
            .iter()
            .position(|p| (p.top as f32..(p.top + p.height) as f32).contains(&y))
    }

    fn guide_at(&self, p: Pos2) -> Option<usize> {
        if !self.show_guides {
            return None;
        }
        self.layout.guides.iter().position(|g| {
            let v = if g.vertical { p.x } else { p.y };
            (v as f64 - g.at).abs() <= 3.0
        })
    }

    /// A press on the canvas. `ruler` is `Some(vertical)` when it starts
    /// on a ruler (a new guide).
    /// `dup`: an Alt- or Ctrl-drag, which drags copies of the selection.
    fn press(&mut self, p: Pos2, shift: bool, dup: bool, in_gutter: bool, ruler: Option<bool>) {
        self.end_text_edit();
        self.caret = None;
        self.text_point = None;
        self.touched = None;
        if let Some(vertical) = ruler {
            let at = if vertical { p.x } else { p.y } as f64;
            self.layout.guides.push(Guide { vertical, at });
            self.drag = Some(Drag::Guide(self.layout.guides.len() - 1));
            return;
        }
        if self.tool != Tool::Select {
            self.drag = Some(Drag::Create { start: p, now: p });
            return;
        }
        if let Some((id, handle)) = self.handle_at(p) {
            self.drag = Some(Drag::Resize {
                id,
                handle,
                start: p,
                orig: self.layout.clone(),
            });
            return;
        }
        if let Some(index) = self
            .boundary_at(p.y)
            .filter(|_| in_gutter || self.hit(p).is_none())
        {
            self.drag = Some(Drag::Part {
                index,
                start: p,
                orig: self.layout.clone(),
            });
            return;
        }
        if in_gutter {
            // A click on a part label selects the part.
            self.sel.clear();
            self.sel_part = self.part_at(p.y);
            return;
        }
        if let Some(g) = self.guide_at(p).filter(|_| self.hit(p).is_none()) {
            self.drag = Some(Drag::Guide(g));
            return;
        }
        self.sel_part = None;
        self.member_pick = false;
        // LAY-14 §2.4: the armed Format Painter gives the object clicked
        // the copied overrides, once.
        if let Some(rules) = self.painter.take() {
            if let Some(id) = self
                .hit_inner(p)
                .filter(|i| self.sel.contains(i))
                .or_else(|| self.hit(p))
            {
                self.set_styles(&[id], "painter", |s| {
                    theme::with_local_rules(s, rules.as_deref())
                });
                self.sel = BTreeSet::from([id]);
            }
            return;
        }
        // An object selected inside its group (double-click) stays picked.
        let hit = self
            .hit_inner(p)
            .filter(|i| self.sel.contains(i))
            .or_else(|| self.hit(p));
        // LAY-14 §2.3: a second click on a member of the group selected
        // alone picks the member.
        let member = self
            .hit_inner(p)
            .filter(|i| {
                !shift && hit != Some(*i) && hit.is_some_and(|h| self.sel == BTreeSet::from([h]))
            })
            .filter(|i| self.object(*i).and_then(|o| o.parent) == hit);
        match hit {
            Some(id) => {
                if shift {
                    if !self.sel.remove(&id) {
                        self.sel.insert(id);
                    }
                } else if !self.sel.contains(&id) {
                    self.sel = BTreeSet::from([id]);
                }
                let before = self.layout.clone();
                if dup {
                    // The copies, in place and selected: the drag moves them,
                    // one « Nouveau » step (the originals stay).
                    let objs = self.copies();
                    self.place_copies(objs, 0.0);
                }
                self.drag = Some(Drag::Move {
                    start: p,
                    orig: self.layout.clone(),
                    before: Box::new(before),
                    member,
                });
            }
            None => {
                if !shift {
                    self.sel.clear();
                }
                self.place = Some(p);
                self.drag = Some(Drag::Marquee {
                    start: p,
                    now: p,
                    add: shift,
                });
            }
        }
    }

    /// Vertical (x) and horizontal (y) snap lines: the guides, when Snap
    /// to Guides is on.
    fn snap_lines(&self) -> (Vec<f64>, Vec<f64>) {
        if !self.snap_guides {
            return Default::default();
        }
        let xs = self
            .layout
            .guides
            .iter()
            .filter(|g| g.vertical)
            .map(|g| g.at)
            .collect();
        let ys = self
            .layout
            .guides
            .iter()
            .filter(|g| !g.vertical)
            .map(|g| g.at)
            .collect();
        (xs, ys)
    }

    /// The move (dx, dy) adjusted so that the moved box snaps: its
    /// left/top corner to the grid, its edges to the guides.
    fn snapped(&self, b: &Bounds, dx: f64, dy: f64) -> (f64, f64) {
        let (mut dx, mut dy) = (dx, dy);
        let g = GRID as f64;
        if self.snap_grid {
            dx = ((b.left + dx) / g).round() * g - b.left;
            dy = ((b.top + dy) / g).round() * g - b.top;
        }
        let (xs, ys) = self.snap_lines();
        let sx = [b.left + dx, b.right + dx]
            .iter()
            .filter_map(|v| snap_to(*v, &xs))
            .min_by(|a, b| a.abs().total_cmp(&b.abs()));
        let sy = [b.top + dy, b.bottom + dy]
            .iter()
            .filter_map(|v| snap_to(*v, &ys))
            .min_by(|a, b| a.abs().total_cmp(&b.abs()));
        (dx + sx.unwrap_or(0.0), dy + sy.unwrap_or(0.0))
    }

    /// A point snapped to the grid and the guides (creation, resizing).
    fn snap_point(&self, x: f64, y: f64) -> (f64, f64) {
        let g = GRID as f64;
        let (mut x, mut y) = (x, y);
        if self.snap_grid {
            x = (x / g).round() * g;
            y = (y / g).round() * g;
        }
        let (xs, ys) = self.snap_lines();
        (
            x + snap_to(x, &xs).unwrap_or(0.0),
            y + snap_to(y, &ys).unwrap_or(0.0),
        )
    }

    fn drag_to(&mut self, p: Pos2) {
        let movable = self.movable();
        match &self.drag {
            Some(Drag::Move { start, orig, .. }) => {
                let d = (p - *start).round();
                let mut l = orig.clone();
                // Snap the selection's bounding box.
                let bb = union(
                    l.objects
                        .iter()
                        .filter(|o| movable.contains(&o.id))
                        .map(|o| l.absolute(o)),
                );
                let (dx, dy) = match bb {
                    Some(b) => self.snapped(&b, d.x as f64, d.y as f64),
                    None => (d.x as f64, d.y as f64),
                };
                for o in l.objects.iter_mut().filter(|o| movable.contains(&o.id)) {
                    shift(&mut o.bounds, dx, dy);
                }
                self.layout = l;
            }
            Some(Drag::Resize {
                id,
                handle,
                start,
                orig,
            }) => {
                let (id, handle) = (*id, *handle);
                let d = (p - *start).round();
                let mut l = orig.clone();
                let Some(o) = l.objects.iter().find(|o| o.id == id) else {
                    return;
                };
                let abs = l.absolute(o);
                let (ox, oy) = (abs.left - o.bounds.left, abs.top - o.bounds.top);
                let mut b = abs;
                let (x, y) = self.snap_point(
                    if matches!(handle, 0 | 6 | 7) {
                        b.left
                    } else {
                        b.right
                    } + d.x as f64,
                    if matches!(handle, 0..=2) {
                        b.top
                    } else {
                        b.bottom
                    } + d.y as f64,
                );
                if matches!(handle, 0 | 6 | 7) {
                    b.left = x.min(b.right - 1.0);
                }
                if matches!(handle, 2..=4) {
                    b.right = x.max(b.left + 1.0);
                }
                if matches!(handle, 0..=2) {
                    b.top = y.min(b.bottom);
                }
                if matches!(handle, 4..=6) {
                    b.bottom = y.max(b.top);
                }
                if let Some(o) = l.objects.iter_mut().find(|o| o.id == id) {
                    shift(&mut b, -ox, -oy);
                    o.bounds = b;
                }
                self.layout = l;
            }
            Some(Drag::Part { index, start, orig }) => {
                let p0 = &orig.parts[*index];
                let dy = ((p.y - start.y).round() as f64).max(1.0 - p0.height);
                let mut l = orig.clone();
                resize_part(&mut l, *index, dy);
                self.layout = l;
            }
            Some(Drag::Guide(i)) => {
                let i = *i;
                if let Some(g) = self.layout.guides.get_mut(i) {
                    g.at = if g.vertical { p.x } else { p.y }.round() as f64;
                }
            }
            Some(Drag::Marquee { .. }) | Some(Drag::Create { .. }) => {
                if let Some(Drag::Marquee { now, .. } | Drag::Create { now, .. }) = &mut self.drag {
                    *now = p;
                }
            }
            None => {}
        }
    }

    fn release(&mut self) {
        match self.drag.take() {
            Some(Drag::Move { before, member, .. }) => {
                if let Some(m) = member.filter(|_| *before == self.layout) {
                    self.sel = BTreeSet::from([m]);
                    self.member_pick = true;
                }
                if *before != self.layout {
                    self.reparent_moved();
                    self.settle();
                    self.record(*before, None);
                }
            }
            // A handle resize and a part-height drag are both
            // Redimensionner (APP-04 v1.2 §2.3.1).
            Some(Drag::Resize { orig, .. } | Drag::Part { orig, .. }) => {
                if orig != self.layout {
                    self.settle();
                    self.record(orig, Some(Action::Resize));
                }
            }
            Some(Drag::Guide(i)) => {
                // A guide dragged back onto its ruler goes away.
                if self.layout.guides.get(i).is_some_and(|g| g.at < 0.0) {
                    self.layout.guides.remove(i);
                }
            }
            Some(Drag::Marquee { start, now, add }) => {
                let m = Rect::from_two_pos(start, now);
                if m.area() < 4.0 {
                    return;
                }
                let l = &self.layout;
                let inside: Vec<u64> = l
                    .objects
                    .iter()
                    .filter(|o| {
                        !matches!(o.kind, kind::TAB_PANEL | kind::SLIDE_PANEL) && visible(l, o)
                    })
                    .filter(|o| m.contains_rect(rect_of(&l.absolute(o))))
                    .map(|o| self.outer_group(o.id))
                    .collect();
                if !add {
                    self.sel.clear();
                }
                self.sel.extend(inside);
            }
            Some(Drag::Create { start, now }) => {
                let (x0, y0) = self.snap_point(start.x as f64, start.y as f64);
                let (x1, y1) = self.snap_point(now.x as f64, now.y as f64);
                self.create(
                    egui::pos2(x0 as f32, y0 as f32),
                    egui::pos2(x1 as f32, y1 as f32),
                );
            }
            None => {}
        }
    }

    /// The innermost container (portal, front tab panel) that holds `b`
    /// (absolute), other than the objects in `not`.
    fn container_for(&self, b: &Bounds, not: &BTreeSet<u64>) -> Option<u64> {
        let l = &self.layout;
        let r = rect_of(b);
        l.objects
            .iter()
            .filter(|c| {
                matches!(
                    c.kind,
                    kind::PORTAL | kind::TAB_PANEL | kind::SLIDE_PANEL | 15
                )
            })
            .filter(|c| !not.contains(&c.id) && visible(l, c))
            .filter(|c| rect_of(&l.absolute(c)).expand(0.5).contains_rect(r))
            // The innermost, then the frontmost (first in the list).
            .max_by_key(|c| {
                let pos = l.objects.iter().position(|x| x.id == c.id).unwrap_or(0);
                (ancestors(l, c).len(), usize::MAX - pos)
            })
            .map(|c| c.id)
    }

    /// Puts `id` inside `parent` (or at the top level), keeping its place
    /// on the layout.
    fn set_parent(&mut self, id: u64, parent: Option<u64>) {
        let Some(o) = self.object(id) else { return };
        if o.parent == parent {
            return;
        }
        let abs = self.layout.absolute(o);
        let origin = parent
            .and_then(|p| self.object(p))
            .map(|p| self.layout.absolute(p))
            .map_or((0.0, 0.0), |b| (b.left, b.top));
        if let Some(o) = self.object_mut(id) {
            o.bounds = abs;
            shift(&mut o.bounds, -origin.0, -origin.1);
            o.parent = parent;
        }
    }

    /// Objects dropped into a portal or tab panel go inside it; dragged out,
    /// they come back to the top level. Group members stay in their group.
    fn reparent_moved(&mut self) {
        for id in self.movable() {
            let Some(o) = self.object(id) else { continue };
            if o.parent
                .and_then(|p| self.object(p))
                .is_some_and(|p| p.kind == kind::GROUP)
            {
                continue;
            }
            let b = self.layout.absolute(o);
            let not = subtree(&self.layout, id);
            let mut parent = self.container_for(&b, &not);
            // No portals or tab controls inside a portal.
            if matches!(o.kind, kind::PORTAL | kind::TAB_CONTROL)
                && parent
                    .and_then(|p| self.object(p))
                    .is_some_and(|p| p.kind == kind::PORTAL)
            {
                parent = None;
            }
            self.set_parent(id, parent);
        }
    }

    /// Places a new object with the current tool over the dragged
    /// rectangle (a click gives the tool's default size).
    fn create(&mut self, start: Pos2, now: Pos2) {
        let tool = self.tool;
        // Preferences › Layout › Always lock layout tools, or a tool
        // double-clicked: the tool stays.
        if !self.tool_locked && !crate::prefs::get().flag("lock_tools") {
            self.tool = Tool::Select;
        }
        let r0 = Rect::from_two_pos(start, now);
        let mut r = Rect::from_min_max(r0.min.round(), r0.max.round());
        let (w, h) = match tool {
            // LAY-09 v1.9 (P13): one line, 23 points high (default font);
            // it grows across as the text is typed ([`Self::grow_text`]).
            // ponytail: 23 whatever the font; scale with it when measured.
            Tool::Text => (80.0, 23.0),
            Tool::Field => (200.0, 44.0),
            Tool::Button => (100.0, 30.0),
            Tool::Line => (100.0, 0.0),
            Tool::Portal => (320.0, 150.0),
            Tool::TabControl => (360.0, 220.0),
            // APP-09 v1.2 §2.6: the inserted sizes.
            Tool::PopoverButton => (20.0, 30.0),
            Tool::SlideControl => (290.0, 170.0),
            Tool::ButtonBar => (300.0, 44.0),
            Tool::WebViewer => (300.0, 150.0),
            Tool::Chart => (360.0, 240.0),
            _ => (100.0, 60.0),
        };
        let click = r.width() < 3.0 && r.height() < 3.0;
        if click {
            r = Rect::from_min_size(start.round(), Vec2::new(w, h));
        }
        if tool == Tool::Line {
            // Mostly horizontal or vertical lines, like FileMaker's constrained drag.
            if r.height() < r.width() / 4.0 {
                r.max.y = r.min.y;
            } else if r.width() < r.height() / 4.0 {
                r.max.x = r.min.x;
            }
        }
        let rect = Bounds {
            top: r.top() as f64,
            left: r.left() as f64,
            bottom: r.bottom() as f64,
            right: r.right() as f64,
        };
        let base = LayoutObject {
            bounds: rect.clone(),
            ..Default::default()
        };
        let layout_to = (self.layout.table_occurrence & 0xFFF) as u32;
        match tool {
            Tool::Text => {
                self.checkpoint();
                let text = tr("Text").to_string();
                // LAY-09 v1.9 §2.5 (P13–P14): a click stores 7.1 = 0 (one
                // line, growing across), a dragged box 02 (wraps in it).
                let id = self.add(LayoutObject {
                    kind: kind::TEXT,
                    style_raw: new_style(70),
                    text: Some(text.clone()),
                    text_flags: Some(if click {
                        0
                    } else {
                        fmstore::layouts::TEXT_WRAP
                    }),
                    ..base
                });
                self.place_inside(id);
                self.text_edit = Some((id, text));
                self.grow = click.then_some(id);
            }
            Tool::Rect | Tool::RoundRect | Tool::Oval | Tool::Line => {
                self.checkpoint();
                let (k, ty) = match tool {
                    Tool::Rect => (kind::RECT, 51),
                    Tool::RoundRect => (kind::ROUND_RECT, 52),
                    Tool::Oval => (kind::OVAL, 53),
                    _ => (kind::LINE, 50),
                };
                let id = self.add(LayoutObject {
                    kind: k,
                    style_raw: new_style(ty),
                    ..base
                });
                self.place_inside(id);
            }
            Tool::Field => {
                self.dialog = Some(Dialog::Field {
                    rect,
                    to: layout_to,
                    field: None,
                    label: true,
                    target: None,
                    control: None,
                    merge: false,
                })
            }
            Tool::Button => self.insert_button(rect),
            Tool::Portal => {
                self.dialog = Some(Dialog::Portal {
                    rect,
                    to: 0,
                    rows: 3,
                    fields: Vec::new(),
                    adding: None,
                })
            }
            Tool::TabControl => self.open_tab_setup(None, rect),
            Tool::PopoverButton => self.insert_popover_button(rect),
            Tool::SlideControl => self.insert_slide_control(rect),
            Tool::ButtonBar => self.insert_button_bar(rect),
            Tool::WebViewer => self.new_web_setup(rect),
            Tool::Chart => self.new_chart_setup(rect),
            Tool::Select => {}
        }
    }

    /// APP-09 v1.1 §2.5 (B11, B14): *Insertion › Bouton popover* and
    /// *Barre de boutons* (and VIS-77's *Panneau à volets*) make the
    /// object at once, with no drag, at the
    /// point last clicked, its setup panel open. APP-09 v1.2 §2.6: a
    /// popover button 20 × 30, a button bar 300 × 44; with no click yet,
    /// right of the layout ([`Self::no_click_corner`]).
    pub fn insert_now(&mut self, tool: Tool) {
        let p = self.place.unwrap_or(egui::pos2(20.0, 20.0));
        let (left, top) = self
            .no_click_corner(tool)
            .unwrap_or((f64::from(p.x), f64::from(p.y)));
        let (w, h) = match tool {
            Tool::ButtonBar => (300.0, 44.0),
            Tool::SlideControl => (290.0, 170.0),
            _ => (20.0, 30.0),
        };
        let rect = Bounds {
            top,
            left,
            bottom: top + h,
            right: left + w,
        };
        match tool {
            Tool::ButtonBar => self.insert_button_bar(rect),
            Tool::SlideControl => self.insert_slide_control(rect),
            _ => self.insert_popover_button(rect),
        }
    }

    /// A new object drawn inside a portal or tab panel goes into it.
    fn place_inside(&mut self, id: u64) {
        let Some(o) = self.object(id) else { return };
        let b = self.layout.absolute(o);
        // Not into itself or its own panels.
        let parent = self.container_for(&b, &subtree(&self.layout, id));
        self.set_parent(id, parent);
    }

    /// LAY-09 v1.4 §2.4, v1.8 §2.5 (P10), v1.11 §2.1.2–§2.1.3:
    /// *Insertion › Symbole …* and *Autre symbole…*: `{{n}}` (n = 1000 +
    /// the `Get` code, §2.3; `{{1015}}` prints the page number, PRN-02
    /// F23) at the insertion point of the text being edited, else in a new
    /// text object, 7.1 = 8 (v1.5 P01).
    pub fn insert_symbol(&mut self, doc: &Doc, sym: u32) {
        let s = format!("{{{{{sym}}}}}");
        self.insert_layout_text(
            doc,
            &s,
            s.clone(),
            fmstore::layouts::TEXT_PLACEHOLDERS,
            None,
        );
    }

    /// LAY-09 v1.11 §2.1.2–§2.1.4: what the Insert menu puts in a text:
    /// `shown` (stored as `stored`) at the insertion point of the text
    /// being edited ([`Self::insert_at_caret`]); else a new text object
    /// holding it alone, 7.1 = `flags`, at the placement point
    /// ([`Self::insert_new_text`]), as wide as `shown`; the selection is
    /// not changed. `calc`: the layout calculation `<<ƒ:…>>` stands for.
    pub fn insert_layout_text(
        &mut self,
        doc: &Doc,
        shown: &str,
        stored: String,
        flags: u64,
        calc: Option<Vec<u8>>,
    ) {
        if self.insert_at_caret(doc, shown, &stored, calc.clone()) {
            return;
        }
        let sel = self.sel.clone();
        let id = self.insert_new_text(stored, flags);
        self.sel = sel;
        let w = text_width(shown);
        if let Some(o) = self.object_mut(id) {
            o.bounds.right = o.bounds.left + w;
            o.text_calcs = calc.into_iter().collect();
        }
    }

    /// LAY-09 v1.11 §2.1.2: the top-left corner of a text object the
    /// Insert menu makes: the point last clicked on the empty layout,
    /// 11 pt to the left and 7 pt up. 🔸 With no click yet, (20, 20).
    fn text_corner(&self) -> (f64, f64) {
        self.place.map_or((20.0, 20.0), |p| {
            (f64::from(p.x) - 11.0, f64::from(p.y) - 7.0)
        })
    }

    /// LAY-09 v1.8 §2.5 (P10–P11), v1.11 §2.1.2: a new text object made
    /// with nothing being edited (Insert menu, plain text pasted) with 7.1
    /// = `flags`; these gestures never set bit `02`, so the text stays on
    /// one line and runs past the box. Line breaks are stored as CR. At
    /// [`Self::text_corner`], 23 pt a line, as wide as its longest line.
    pub fn insert_new_text(&mut self, text: String, flags: u64) -> u64 {
        let text = text.replace("\r\n", "\r").replace('\n', "\r");
        let lines = text.split('\r').count() as f64;
        let w = text.split('\r').map(text_width).fold(1.0, f64::max);
        let (left, top) = self.text_corner();
        self.checkpoint();
        self.add(LayoutObject {
            kind: kind::TEXT,
            style_raw: new_style(70),
            text: Some(text),
            text_flags: Some(flags),
            bounds: Bounds {
                top,
                left,
                bottom: top + 23.0 * lines,
                right: left + w,
            },
            ..Default::default()
        })
    }

    /// LAY-14 v1.1 §2.7 (G16): *Insertion › Objet graphique › Texte*
    /// arms the text tool and places an insertion point 50 pt left of the
    /// last click and 7 pt above it; no object until something is typed
    /// ([`Self::type_at_point`]).
    pub fn insert_text_point(&mut self) {
        self.set_tool(Tool::Text);
        let (x, y) = self.place.map_or((20.0, 20.0), |p| (p.x - 50.0, p.y - 7.0));
        self.text_point = Some(egui::pos2(x, y));
    }

    /// G16: `typed` at the insertion point makes a text object there,
    /// 7.1 = 0, one line growing across, selected and being typed in; the
    /// pointer is the tool again.
    pub fn type_at_point(&mut self, typed: &str) {
        let Some(p) = self.text_point.take() else {
            return;
        };
        let (left, top) = (f64::from(p.x), f64::from(p.y));
        self.checkpoint();
        let id = self.add(LayoutObject {
            kind: kind::TEXT,
            style_raw: new_style(70),
            text: Some(typed.to_string()),
            text_flags: Some(0),
            bounds: Bounds {
                top,
                left,
                bottom: top + 23.0,
                right: left + text_width(typed),
            },
            ..Default::default()
        });
        self.place_inside(id);
        self.text_edit = Some((id, typed.to_string()));
        self.grow = Some(id);
        self.sel = BTreeSet::from([id]);
        self.tool = Tool::Select;
    }

    /// LAY-09 v1.8 §2.5 (P11): plain text pasted on the layout, nothing
    /// selected: a new text object, 7.1 = 0 (8 when it holds a placeholder,
    /// MF05; merge fields by name stored by reference as typed ones).
    pub fn paste_plain_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        let id = self.insert_new_text(text.to_string(), fmstore::layouts::text_flags_for(text));
        self.typed.insert(id);
    }

    // ---- Arrange -------------------------------------------------------

    /// Absolute bounds of the movable selection.
    fn selected_boxes(&self) -> Vec<(u64, Bounds)> {
        let m = self.movable();
        self.layout
            .objects
            .iter()
            .filter(|o| m.contains(&o.id))
            .map(|o| (o.id, self.layout.absolute(o)))
            .collect()
    }

    fn move_by(&mut self, id: u64, dx: f64, dy: f64) {
        if let Some(o) = self.object_mut(id) {
            shift(&mut o.bounds, dx, dy);
        }
    }

    /// Arrange › Align: to the selection's extreme edge or centre.
    pub fn align(&mut self, a: Align) {
        let boxes = self.selected_boxes();
        if boxes.len() < 2 {
            return;
        }
        let Some(bb) = union(boxes.iter().map(|b| b.1.clone())) else {
            return;
        };
        self.checkpoint_as(Action::Align);
        for (id, b) in boxes {
            let (dx, dy) = match a {
                Align::Left => (bb.left - b.left, 0.0),
                Align::Right => (bb.right - b.right, 0.0),
                Align::HCenter => ((bb.left + bb.right - b.left - b.right) / 2.0, 0.0),
                Align::Top => (0.0, bb.top - b.top),
                Align::Bottom => (0.0, bb.bottom - b.bottom),
                Align::VCenter => (0.0, (bb.top + bb.bottom - b.top - b.bottom) / 2.0),
            };
            self.move_by(id, dx.round(), dy.round());
        }
    }

    /// Arrange › Distribute: equal space between three or more objects,
    /// the first and last staying.
    pub fn distribute(&mut self, horizontal: bool) {
        let mut boxes = self.selected_boxes();
        if boxes.len() < 3 {
            return;
        }
        let key = |b: &Bounds| if horizontal { b.left } else { b.top };
        let size = |b: &Bounds| {
            if horizontal {
                b.right - b.left
            } else {
                b.bottom - b.top
            }
        };
        boxes.sort_by(|a, b| key(&a.1).total_cmp(&key(&b.1)));
        let (first, last) = (&boxes[0].1, &boxes[boxes.len() - 1].1);
        let span = key(last) + size(last) - key(first);
        let used: f64 = boxes.iter().map(|b| size(&b.1)).sum();
        let gap = (span - used) / (boxes.len() - 1) as f64;
        self.checkpoint_as(Action::Align);
        let mut at = key(first);
        for (id, b) in boxes {
            let d = (at - key(&b)).round();
            if horizontal {
                self.move_by(id, d, 0.0);
            } else {
                self.move_by(id, 0.0, d);
            }
            at += size(&b) + gap;
        }
    }

    /// Arrange › Resize To: the smallest or largest width and/or height
    /// of the selection.
    pub fn resize_to(&mut self, largest: bool, width: bool, height: bool) {
        let boxes = self.selected_boxes();
        if boxes.len() < 2 {
            return;
        }
        let pick = |v: Vec<f64>| -> f64 {
            v.into_iter()
                .reduce(|a, b| if largest { a.max(b) } else { a.min(b) })
                .unwrap_or(0.0)
        };
        let w = pick(boxes.iter().map(|b| b.1.right - b.1.left).collect());
        let h = pick(boxes.iter().map(|b| b.1.bottom - b.1.top).collect());
        self.checkpoint_as(Action::Resize);
        for (id, _) in boxes {
            if let Some(o) = self.object_mut(id) {
                if width {
                    o.bounds.right = o.bounds.left + w;
                }
                if height {
                    o.bounds.bottom = o.bounds.top + h;
                }
            }
        }
    }

    /// Arrange › Bring to Front / Send to Back / Forward / Backward. The
    /// object list is front to back; an object keeps its contents just in
    /// front of it.
    pub fn arrange_z(&mut self, to_front: bool, all_the_way: bool) {
        let ids = self.movable();
        if ids.is_empty() {
            return;
        }
        self.checkpoint_as(Action::Arrange);
        for id in ids {
            let block = subtree(&self.layout, id);
            let pos = |objs: &[LayoutObject]| objs.iter().position(|o| block.contains(&o.id));
            let (moved, rest): (Vec<LayoutObject>, Vec<LayoutObject>) = self
                .layout
                .objects
                .iter()
                .cloned()
                .partition(|o| block.contains(&o.id));
            let at = pos(&self.layout.objects).unwrap_or(0);
            let at = match (to_front, all_the_way) {
                (true, true) => 0,
                (false, true) => rest.len(),
                (true, false) => at.saturating_sub(1),
                (false, false) => (at + 1).min(rest.len()),
            };
            let mut objs = rest;
            for (i, o) in moved.into_iter().enumerate() {
                objs.insert(at + i, o);
            }
            self.layout.objects = objs;
        }
    }

    /// Arrange › Group: the selected objects (two or more, in the same
    /// container) become one group object (kind 8) holding them.
    pub fn group(&mut self) {
        let ids = self.movable();
        if ids.len() < 2 {
            return;
        }
        let parents: BTreeSet<Option<u64>> = ids
            .iter()
            .filter_map(|i| self.object(*i))
            .map(|o| o.parent)
            .collect();
        let [parent] = parents.into_iter().collect::<Vec<_>>()[..] else {
            return;
        };
        let Some(bb) = union(
            ids.iter()
                .filter_map(|i| self.object(*i))
                .map(|o| o.bounds.clone()),
        ) else {
            return;
        };
        self.checkpoint_as(Action::Group);
        let front = self
            .layout
            .objects
            .iter()
            .position(|o| ids.contains(&o.id))
            .unwrap_or(0);
        let gid = self.alloc_id();
        for o in self
            .layout
            .objects
            .iter_mut()
            .filter(|o| ids.contains(&o.id))
        {
            shift(&mut o.bounds, -bb.left, -bb.top);
            o.parent = Some(gid);
        }
        self.layout.objects.insert(
            front,
            LayoutObject {
                id: gid,
                kind: kind::GROUP,
                options: anchor::LEFT | anchor::TOP,
                bounds: bb,
                // LAY-14 §2.3: style 87, only the rotation.
                style_raw: new_style(87),
                parent,
                ..Default::default()
            },
        );
        self.sel = BTreeSet::from([gid]);
    }

    /// Arrange › Ungroup.
    pub fn ungroup(&mut self) {
        let groups: Vec<u64> = self
            .sel
            .iter()
            .copied()
            .filter(|i| self.object(*i).is_some_and(|o| o.kind == kind::GROUP))
            .collect();
        if groups.is_empty() {
            return;
        }
        self.checkpoint_as(Action::Group);
        for g in groups {
            let Some(go) = self.object(g).cloned() else {
                continue;
            };
            let mut members = BTreeSet::new();
            for o in self
                .layout
                .objects
                .iter_mut()
                .filter(|o| o.parent == Some(g))
            {
                shift(&mut o.bounds, go.bounds.left, go.bounds.top);
                o.parent = go.parent;
                members.insert(o.id);
            }
            self.layout.objects.retain(|o| o.id != g);
            self.sel.remove(&g);
            self.sel.extend(members);
        }
    }

    /// LAY-14 §2.3: the group of the selection when it is one group plus
    /// one or more objects outside it (Arrange › Add to Group).
    fn group_to_add(&self) -> Option<u64> {
        let ids = self.movable();
        let groups: Vec<u64> = (ids.iter().copied())
            .filter(|i| self.object(*i).is_some_and(|o| o.kind == kind::GROUP))
            .collect();
        let ([g], true) = (groups.as_slice(), ids.len() > 1) else {
            return None;
        };
        let parent = self.object(*g)?.parent;
        ids.iter()
            .all(|i| self.object(*i).is_some_and(|o| o.parent == parent))
            .then_some(*g)
    }

    /// LAY-14 §2.3: one object inside a group selected on its own (Arrange
    /// › Remove from Group): the object.
    fn member_selected(&self) -> Option<u64> {
        let [id] = self.sel.iter().copied().collect::<Vec<_>>()[..] else {
            return None;
        };
        let p = self.object(id)?.parent?;
        (self.object(p)?.kind == kind::GROUP).then_some(id)
    }

    pub fn can_add_to_group(&self) -> bool {
        self.group_to_add().is_some()
    }

    pub fn can_remove_from_group(&self) -> bool {
        self.member_selected().is_some()
    }

    /// LAY-14 §2.3: group `g`'s bounds become the union of its members'
    /// (layout coordinates), the members' relative to it again.
    fn refit_group(&mut self, g: u64) {
        let l = &self.layout;
        let members: Vec<(u64, Bounds)> = (l.objects.iter())
            .filter(|o| o.parent == Some(g))
            .map(|o| (o.id, l.absolute(o)))
            .collect();
        let Some(u) = union(members.iter().map(|m| m.1.clone())) else {
            return;
        };
        let origin = (self.object(g).and_then(|o| o.parent))
            .and_then(|p| self.object(p))
            .map(|p| self.layout.absolute(p))
            .map_or((0.0, 0.0), |b| (b.left, b.top));
        for (id, mut b) in members {
            shift(&mut b, -u.left, -u.top);
            if let Some(o) = self.object_mut(id) {
                o.bounds = b;
            }
        }
        if let Some(o) = self.object_mut(g) {
            let mut b = u;
            shift(&mut b, -origin.0, -origin.1);
            o.bounds = b;
        }
    }

    /// LAY-14 §2.3, Arrange › Add to Group: the objects selected beside
    /// the group join it; its bounds grow to hold them.
    pub fn add_to_group(&mut self) {
        let Some(g) = self.group_to_add() else { return };
        self.checkpoint_as(Action::Group);
        for id in self.movable().into_iter().filter(|i| *i != g) {
            self.set_parent(id, Some(g));
        }
        self.refit_group(g);
        self.sel = BTreeSet::from([g]);
    }

    /// LAY-14 §2.3, Arrange › Remove from Group: the member selected alone
    /// leaves its group, absolute again; the group fits the others.
    pub fn remove_from_group(&mut self) {
        let Some(id) = self.member_selected() else {
            return;
        };
        let Some(g) = self.object(id).and_then(|o| o.parent) else {
            return;
        };
        self.checkpoint_as(Action::Group);
        let up = self.object(g).and_then(|o| o.parent);
        self.set_parent(id, up);
        // Just before (behind) the group in the stacking order.
        if let (Some(i), Some(at)) = (
            self.layout.objects.iter().position(|o| o.id == id),
            self.layout.objects.iter().position(|o| o.id == g),
        ) {
            let o = self.layout.objects.remove(i);
            let at = if i < at { at - 1 } else { at };
            self.layout.objects.insert(at + 1, o);
        }
        self.refit_group(g);
    }

    /// LAY-14 §2.4: Edit › Copy Object Style is enabled with one object
    /// (not a group) or nothing selected.
    pub fn can_copy_style(&self) -> bool {
        match self.sel.len() {
            0 => true,
            1 => self
                .sel
                .first()
                .and_then(|i| self.object(*i))
                .is_some_and(|o| o.kind != kind::GROUP),
            _ => false,
        }
    }

    /// The local overrides of the selection's first object, or the layout's.
    fn selection_rules(&self) -> Option<Vec<u8>> {
        let raw = match self.sel.first().and_then(|i| self.object(*i)) {
            Some(o) => &o.style_raw,
            None => &self.layout.style_raw,
        };
        theme::local_rules(raw)
    }

    /// LAY-14 §2.4: Edit › Copy Object Style.
    pub fn copy_style(&mut self) {
        if self.can_copy_style() {
            self.style_clip = Some(self.selection_rules());
        }
    }

    pub fn can_paste_style(&self) -> bool {
        self.style_clip.is_some()
    }

    /// LAY-14 §2.4: Edit › Paste Object Style: the copied overrides on the
    /// selected objects; their kind, bounds and style are kept.
    // ponytail: with nothing selected it does nothing (the layout's own
    // style is not saved by BaseCraft).
    pub fn paste_style(&mut self) {
        let (Some(rules), false) = (self.style_clip.clone(), self.sel.is_empty()) else {
            return;
        };
        let ids: Vec<u64> = self.sel.iter().copied().collect();
        self.touched = None;
        self.set_styles(&ids, "paste style", |s| {
            theme::with_local_rules(s, rules.as_deref())
        });
    }

    /// LAY-14 §2.4 (LAY-04 §2.7): Edit › Revert Style Changes, with one
    /// object with local overrides selected (not while the painter is armed).
    pub fn can_revert_style(&self) -> bool {
        self.painter.is_none()
            && self.sel.len() == 1
            && (self.sel.first().and_then(|i| self.object(*i)))
                .is_some_and(|o| o.kind != kind::GROUP && local_changes(&o.style_raw).1)
    }

    pub fn revert_style(&mut self) {
        if self.can_revert_style() {
            let ids: Vec<u64> = self.sel.iter().copied().collect();
            self.touched = None;
            self.set_styles(&ids, "revert", fmstore::themes::without_local);
        }
    }

    /// LAY-14 §2.4: Format › Format Painter is checked while armed.
    pub fn painter_armed(&self) -> bool {
        self.painter.is_some()
    }

    /// LAY-14 §2.4: Format › Format Painter arms with the selection's
    /// overrides (🔸 the first object's with several), or disarms.
    pub fn toggle_painter(&mut self) {
        self.painter = match self.painter {
            Some(_) => None,
            None => Some(self.selection_rules()),
        };
    }

    /// Arrange › Lock / Unlock.
    pub fn set_locked(&mut self, lock: bool) {
        let ids = self.sel.clone();
        if ids.is_empty() {
            return;
        }
        self.checkpoint_as(Action::Lock);
        for o in self
            .layout
            .objects
            .iter_mut()
            .filter(|o| ids.contains(&o.id))
        {
            if lock {
                o.options |= fmp12::layouts::LOCKED;
            } else {
                o.options &= !fmp12::layouts::LOCKED;
            }
        }
    }

    /// LAY-06 v1.8 (V31): *Organiser › Rotation* is greyed for a portal,
    /// a tab control, a web viewer and a chart; active for other objects.
    fn rotatable(o: &LayoutObject) -> bool {
        !matches!(o.kind, kind::PORTAL | kind::TAB_CONTROL | kind::EXTERNAL)
    }

    /// The selected objects *Organiser › Rotation* turns.
    fn rotatable_selection(&self) -> BTreeSet<u64> {
        let ids = self.movable_or_locked();
        self.layout
            .objects
            .iter()
            .filter(|o| ids.contains(&o.id) && Self::rotatable(o))
            .map(|o| o.id)
            .collect()
    }

    /// Whether *Organiser › Rotation* is enabled (V31).
    pub fn can_rotate(&self) -> bool {
        !self.rotatable_selection().is_empty()
    }

    /// *Organiser › Rotation* (LAY-06 v1.7 §2.5): each selected object
    /// turns a quarter clockwise about its centre: 270° more in style
    /// entry 613 (modulo 360°, any angle, v1.8 V29), its bounds turned by
    /// [`fmstore::layouts::Bounds::quarter_turn`]. Portals, tab controls,
    /// web viewers and charts are left as they are (V31). One
    /// « Formatage » step.
    pub fn rotate(&mut self) {
        let ids = self.rotatable_selection();
        if ids.is_empty() {
            return;
        }
        self.checkpoint_as(Action::Format);
        for o in self
            .layout
            .objects
            .iter_mut()
            .filter(|o| ids.contains(&o.id))
        {
            let r = fmstore::themes::style_rotation(&o.style_raw);
            o.style_raw = fmstore::themes::with_rotation(
                &o.style_raw,
                (r + fmstore::layouts::ROTATE_STEP) % 3600,
            );
            let b = fmstore::layouts::Bounds {
                top: o.bounds.top,
                left: o.bounds.left,
                bottom: o.bounds.bottom,
                right: o.bounds.right,
            }
            .quarter_turn();
            (o.bounds.top, o.bounds.left, o.bounds.bottom, o.bounds.right) =
                (b.top, b.left, b.bottom, b.right);
        }
    }

    // ---- Clipboard -------------------------------------------------------

    /// Edit › Copy: the selected objects with their contents.
    pub fn copy(&self) {
        let objs = self.copies();
        if !objs.is_empty()
            && let Ok(mut c) = CLIPBOARD.lock()
        {
            *c = objs;
        }
    }

    /// The selected objects with their contents, top ones at their place
    /// on the layout.
    fn copies(&self) -> Vec<LayoutObject> {
        let l = &self.layout;
        let top = self.movable_or_locked();
        let ids: BTreeSet<u64> = top.iter().flat_map(|id| subtree(l, *id)).collect();
        l.objects
            .iter()
            .filter(|o| ids.contains(&o.id))
            .map(|o| {
                let mut o = o.clone();
                // Copied objects keep their place on the layout.
                if top.contains(&o.id) {
                    o.bounds = l.absolute(&o);
                    o.parent = None;
                }
                o
            })
            .collect()
    }

    fn movable_or_locked(&self) -> BTreeSet<u64> {
        let l = &self.layout;
        l.objects
            .iter()
            .filter(|o| self.sel.contains(&o.id))
            .filter(|o| !ancestors(l, o).iter().any(|a| self.sel.contains(a)))
            .map(|o| o.id)
            .collect()
    }

    /// Edit › Paste: the copied objects with new ids, selected. Pasted onto
    /// the layout they came from, they land 10 points down and right of
    /// any object still at their place.
    pub fn paste(&mut self) {
        let objs = CLIPBOARD.lock().map(|c| c.clone()).unwrap_or_default();
        self.paste_objects(objs, 0.0);
    }

    /// The ids Copy takes (the selection with its contents), or `None`
    /// while a dialog or a text edit has the keys (IO-08, `fmclip`).
    pub(crate) fn clip_ids(&self) -> Option<Vec<u32>> {
        if self.dialog.is_some()
            || self.setup.is_some()
            || self.ask.is_some()
            || self.text_edit.is_some()
        {
            return None;
        }
        let l = &self.layout;
        let top = self.movable_or_locked();
        Some(
            top.iter()
                .flat_map(|id| subtree(l, *id))
                .map(|id| id as u32)
                .collect(),
        )
    }

    pub(crate) fn paste_objects(&mut self, objs: Vec<LayoutObject>, offset: f64) {
        if objs.is_empty() {
            return;
        }
        self.checkpoint();
        let occupied = objs.iter().filter(|o| o.parent.is_none()).any(|o| {
            self.layout
                .objects
                .iter()
                .any(|x| x.parent.is_none() && x.bounds == o.bounds)
        });
        let d = if offset > 0.0 || occupied { 10.0 } else { 0.0 };
        self.place_copies(objs, d);
    }

    /// `objs` added with new ids, `d` points down and right, selected.
    fn place_copies(&mut self, objs: Vec<LayoutObject>, d: f64) {
        let mut map = BTreeMap::new();
        for o in &objs {
            let id = self.alloc_id();
            map.insert(o.id, id);
        }
        let mut new: Vec<LayoutObject> = objs
            .into_iter()
            .map(|mut o| {
                o.id = map[&o.id];
                o.parent = o.parent.and_then(|p| map.get(&p).copied());
                o.active_child = o.active_child.and_then(|p| map.get(&p).copied());
                // LAY-06 v1.7 (V23): a label pasted with its field gets
                // its new id; any other link is dropped.
                o.label_key = o.label_key.and_then(|k| map.get(&k).copied());
                o.options &= !(fmp12::layouts::LOCKED | fmstore::layouts::SELECTED_AT_SAVE);
                if o.parent.is_none() {
                    shift(&mut o.bounds, d, d);
                }
                o
            })
            .collect();
        self.sel = new
            .iter()
            .filter(|o| o.parent.is_none())
            .map(|o| o.id)
            .collect();
        new.append(&mut self.layout.objects);
        self.layout.objects = new;
        self.sel_part = None;
    }

    /// Edit › Duplicate (Ctrl+D): a copy 10 points down and right.
    pub fn duplicate(&mut self) {
        let before = CLIPBOARD.lock().map(|c| c.clone()).unwrap_or_default();
        self.copy();
        let objs = CLIPBOARD.lock().map(|c| c.clone()).unwrap_or_default();
        if let Ok(mut c) = CLIPBOARD.lock() {
            *c = before;
        }
        if self.sel.is_empty() {
            return;
        }
        self.paste_objects(objs, 10.0);
    }

    // ---- Parts -------------------------------------------------------

    /// Adds a part of `kind` (with its break field for sub-summaries) at
    /// its place in FileMaker's part order, 40 points high; the parts and
    /// objects below move down.
    pub fn add_part(&mut self, kind: u64, break_field: Option<(u32, u32)>) {
        let rank = fmp12::layouts::part_rank(kind);
        let unique = !matches!(kind, part::LEADING_SUB_SUMMARY | part::TRAILING_SUB_SUMMARY);
        if unique && self.layout.parts.iter().any(|p| p.kind == kind) {
            return;
        }
        let i = self
            .layout
            .parts
            .iter()
            .position(|p| fmp12::layouts::part_rank(p.kind) > rank)
            .unwrap_or(self.layout.parts.len());
        let top = if i == 0 {
            0.0
        } else {
            let p = &self.layout.parts[i - 1];
            p.top + p.height
        };
        self.checkpoint();
        let h = 40.0;
        for p in self.layout.parts.iter_mut().skip(i) {
            p.top += h;
        }
        for o in self
            .layout
            .objects
            .iter_mut()
            .filter(|o| o.parent.is_none() && o.bounds.top >= top - 0.5)
        {
            shift(&mut o.bounds, 0.0, h);
        }
        self.layout.parts.insert(
            i,
            Part {
                kind,
                top,
                height: h,
                break_field,
                ..Default::default()
            },
        );
        self.sel.clear();
        self.sel_part = Some(i);
    }

    /// Deletes part `i` and the objects that start in it; the parts and
    /// objects below move up. The last part stays.
    pub fn delete_part(&mut self, i: usize) {
        if self.layout.parts.len() <= 1 || i >= self.layout.parts.len() {
            return;
        }
        self.checkpoint();
        let p = self.layout.parts.remove(i);
        let (top, bottom) = (p.top, p.top + p.height);
        let l = &self.layout;
        let gone: BTreeSet<u64> = l
            .objects
            .iter()
            .filter(|o| o.parent.is_none() && o.bounds.top >= top && o.bounds.top < bottom)
            .flat_map(|o| subtree(l, o.id))
            .collect();
        self.layout.objects.retain(|o| !gone.contains(&o.id));
        for q in self.layout.parts.iter_mut().skip(i) {
            q.top -= p.height;
        }
        for o in self
            .layout
            .objects
            .iter_mut()
            .filter(|o| o.parent.is_none() && o.bounds.top >= bottom - 0.5)
        {
            shift(&mut o.bounds, 0.0, -p.height);
        }
        self.sel_part = None;
        self.sel.retain(|x| !gone.contains(x));
    }

    /// The layout canvas.
    pub fn canvas(&mut self, ui: &mut egui::Ui, doc: &Doc) {
        // LAY-14 v1.1 §2.7: typing at the insertion point of Insert ›
        // Text (no other widget has the keyboard).
        if self.text_point.is_some() && ui.memory(|m| m.focused().is_none()) {
            let typed: String = ui.input(|i| {
                i.events
                    .iter()
                    .filter_map(|e| match e {
                        egui::Event::Text(t) => Some(t.as_str()),
                        _ => None,
                    })
                    .collect()
            });
            if !typed.is_empty() {
                self.type_at_point(&typed);
            }
        }
        let l = self.layout.clone();
        let total = l.parts.iter().map(|p| p.top + p.height).fold(0.0, f64::max) as f32;
        let ruler = if self.show_rulers { RULER } else { 0.0 };
        let size = Vec2::new(ruler + GUTTER + l.width as f32 + 60.0, ruler + total + 60.0)
            .max(ui.available_size());
        let (resp, painter) = ui.allocate_painter(size, egui::Sense::click_and_drag());
        let resp = crate::chrome::named(resp, panes::t("Layout area"));
        let o0 = resp.rect.min + Vec2::new(ruler + GUTTER, ruler);
        self.canvas_origin = o0;
        let to_screen = |r: Rect| r.translate(o0.to_vec2());
        let page = Rect::from_min_size(o0, Vec2::new(l.width as f32, total));
        let theme = doc.db.themes.iter().find(|t| t.number == l.theme);
        // Outside the layout: grey, like FileMaker's pasteboard.
        painter.rect_filled(resp.rect, 0.0, crate::chrome::rgb(0xD8D8D8));
        let bg = look::resolve(theme, &ObjectStyle::of_layout(&l))
            .background
            .unwrap_or(Color32::WHITE);
        painter.rect_filled(page, 0.0, bg);
        for p in &l.parts {
            let lk = look::resolve(theme, &ObjectStyle::parse(&p.style_raw));
            if let Some(c) = lk.background {
                let r = Rect::from_min_max(
                    egui::pos2(0.0, p.top as f32),
                    egui::pos2(l.width as f32, (p.top + p.height) as f32),
                );
                painter.rect_filled(to_screen(r), 0.0, c);
            }
        }
        // Grid.
        if self.show_grid {
            let grid = Stroke::new(0.5, Color32::from_rgba_unmultiplied(120, 140, 170, 40));
            let major = Stroke::new(0.5, Color32::from_rgba_unmultiplied(120, 140, 170, 90));
            let mut x = 0.0;
            while x <= l.width as f32 {
                let s = if (x / GRID) as i32 % 6 == 0 {
                    major
                } else {
                    grid
                };
                painter.vline(o0.x + x, page.y_range(), s);
                x += GRID;
            }
            let mut y = 0.0;
            while y <= total {
                let s = if (y / GRID) as i32 % 6 == 0 {
                    major
                } else {
                    grid
                };
                painter.hline(page.x_range(), o0.y + y, s);
                y += GRID;
            }
        }
        // Objects, back to front.
        let layout_to = (l.table_occurrence & 0xFFF) as u32;
        let table = doc.db.table_of(layout_to).map(|t| t.id).unwrap_or(0);
        for o in l.objects.iter().rev() {
            if !visible(&l, o) || matches!(o.kind, kind::TAB_PANEL | kind::GROUP) {
                continue;
            }
            let lk = look::resolve(theme, &ObjectStyle::parse(&o.style_raw));
            let r = to_screen(rect_of(&l.absolute(o)));
            let pics = [&doc.db.pictures, &self.extra.pictures];
            // A portal's fields stop at its scroll column.
            let clip = o
                .parent
                .and_then(|p| {
                    l.objects
                        .iter()
                        .find(|x| x.id == p && x.kind == kind::PORTAL)
                })
                .map(|p| {
                    let pr = to_screen(rect_of(&l.absolute(p)));
                    Rect::from_x_y_ranges(pr.left()..=(pr.right() - 31.0), pr.y_range())
                });
            let painter = clip.map_or(painter.clone(), |c| painter.with_clip_rect(c));
            // LAY-06 v1.7: a rotated object is drawn turned, text included.
            let (r, _turn) = crate::display::Turn::start(&painter, o, r);
            paint_object(&painter, doc, &pics, &l, o, &lk, r, table, layout_to);
            crate::chrome::object_node(ui, doc, o, &lk, r);
        }
        // Part boundaries and labels: a 20 pt column, the name upright.
        let font = egui::FontId::proportional(9.0);
        for (i, p) in l.parts.iter().enumerate() {
            let yb = o0.y + (p.top + p.height) as f32;
            painter.hline(
                o0.x..=(o0.x + l.width as f32),
                yb - 0.5,
                Stroke::new(1.0, Color32::from_gray(120)),
            );
            let label = Rect::from_min_max(
                egui::pos2(o0.x - GUTTER, o0.y + p.top as f32),
                egui::pos2(o0.x, yb),
            );
            let active = matches!(&self.drag, Some(Drag::Part { index, .. }) if *index == i)
                || self.sel_part == Some(i);
            painter.rect_filled(
                label,
                0.0,
                if active {
                    Color32::from_rgb(200, 220, 250)
                } else {
                    crate::chrome::rgb(0xE3E3E2)
                },
            );
            painter.rect_stroke(
                label,
                0.0,
                Stroke::new(1.0, crate::chrome::rgb(0x747373)),
                StrokeKind::Inside,
            );
            // Read from the bottom up, centred.
            let g =
                painter.layout_no_wrap(part_name(p.kind).to_string(), font.clone(), Color32::BLACK);
            let (w, h) = (g.size().x.min(label.height() - 4.0), g.size().y);
            let at = egui::pos2(label.center().x - h / 2.0, label.center().y + w / 2.0);
            painter.with_clip_rect(label).add(
                egui::epaint::TextShape::new(at, g, Color32::BLACK)
                    .with_angle(-std::f32::consts::FRAC_PI_2),
            );
            // Its visible part: the canvas cuts a part running past it.
            let r = ui.interact(
                label.intersect(painter.clip_rect()),
                ui.scope_id().with(("part_label", i)),
                egui::Sense::hover(),
            );
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Group, true, part_name(p.kind)));
            crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 9.0);
        }
        // Right edge of the layout.
        painter.vline(
            page.right(),
            page.y_range(),
            Stroke::new(1.0, Color32::from_gray(120)),
        );
        // LAY-14 §2.6: the printable width of the Print Setup page.
        if self.show_page_breaks {
            let paper = crate::preview::paper(doc.page_setup, &l);
            let x = page.left() + (paper.width - paper.margins[1] - paper.margins[3]) as f32;
            painter.extend(egui::Shape::dashed_line(
                &[egui::pos2(x, page.top()), egui::pos2(x, page.bottom())],
                Stroke::new(2.0, Color32::from_gray(60)),
                2.0,
                2.0,
            ));
        }
        // LAY-14 §2.5: guides, thin blue lines across the whole view.
        let guide = Stroke::new(1.0, Color32::from_rgb(40, 120, 230));
        for g in self.layout.guides.iter().filter(|_| self.show_guides) {
            if g.vertical {
                painter.vline(o0.x + g.at as f32, resp.rect.y_range(), guide);
            } else {
                painter.hline(resp.rect.x_range(), o0.y + g.at as f32, guide);
            }
        }
        // Rulers (points).
        if self.show_rulers {
            self.rulers(&painter, resp.rect, o0);
        }
        // Selection handles; locked objects get grey ones.
        let blue = Color32::from_rgb(30, 110, 230);
        for id in &self.sel {
            let Some(o) = l.objects.iter().find(|o| o.id == *id) else {
                continue;
            };
            let r = to_screen(rect_of(&l.absolute(o)));
            let (frame, c) = if Self::locked(o) {
                (Color32::from_gray(140), Color32::from_gray(140))
            } else {
                (crate::chrome::rgb(0xA9CDF8), crate::chrome::rgb(0x525252))
            };
            painter.rect_stroke(r, 0.0, Stroke::new(1.0, frame), StrokeKind::Outside);
            // Corners white, middles light blue (VIS-02 §5).
            for (i, h) in handles(r).into_iter().enumerate() {
                let hr = Rect::from_center_size(h, Vec2::splat(HANDLE));
                let fill = if i % 2 == 0 {
                    Color32::WHITE
                } else {
                    crate::chrome::rgb(0xD4E6FB)
                };
                painter.rect_filled(hr, 0.0, fill);
                painter.rect_stroke(hr, 0.0, Stroke::new(1.0, c), StrokeKind::Inside);
            }
        }
        match &self.drag {
            Some(Drag::Marquee { start, now, .. }) => {
                let r = to_screen(Rect::from_two_pos(*start, *now));
                painter.rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(30, 110, 230, 25));
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, blue), StrokeKind::Inside);
            }
            Some(Drag::Create { start, now }) => {
                let r = to_screen(Rect::from_two_pos(*start, *now));
                painter.rect_stroke(
                    r,
                    0.0,
                    Stroke::new(1.0, Color32::from_gray(60)),
                    StrokeKind::Inside,
                );
            }
            _ => {}
        }

        // LAY-06 v1.10 §2.2.1: while Set Tab Order is open, clicks and
        // keys go to its arrows; a click elsewhere does nothing.
        if self.tab_arrows(ui, &painter, o0) {
            return;
        }
        // Interaction, in layout coordinates.
        let to_layout = |p: Pos2| (p - o0).to_pos2();
        let shift = ui.input(|i| i.modifiers.shift);
        let ruler_of = |p: Pos2| -> Option<bool> {
            if !self.show_rulers {
                return None;
            }
            if p.y < resp.rect.min.y + RULER && p.x >= o0.x {
                Some(false)
            } else if p.x < resp.rect.min.x + RULER && p.y >= o0.y {
                Some(true)
            } else {
                None
            }
        };
        if resp.drag_started() || resp.clicked() {
            let origin = ui
                .input(|i| i.pointer.press_origin())
                .or(resp.interact_pointer_pos());
            if let Some(p) = origin {
                let r = if resp.drag_started() {
                    ruler_of(p)
                } else {
                    None
                };
                let m = ui.input(|i| i.modifiers);
                let dup = resp.drag_started() && (m.alt || m.command);
                self.press(to_layout(p), shift, dup, p.x < o0.x && r.is_none(), r);
            }
        }
        if resp.dragged()
            && let Some(p) = resp.interact_pointer_pos()
        {
            self.drag_to(to_layout(p));
        }
        if resp.drag_stopped() || resp.clicked() {
            self.release();
        }
        if let Some(d) = resp.dnd_release_payload::<FieldDrag>()
            && let Some(p) = ui.input(|i| i.pointer.interact_pos())
        {
            self.drop_fields(doc, to_layout(p), &d);
        }
        if resp.double_clicked()
            && let Some(p) = resp.interact_pointer_pos()
            && let Some(id) = self.dbl_target(to_layout(p))
            && let Some(o) = self.object(id)
        {
            match o.kind {
                kind::FIELD => self.specify_field(id),
                kind::TEXT => self.start_text_edit(doc, id),
                fmp12::layouts::kind::EXTERNAL
                    if o.external
                        .is_some_and(|e| e.0 == fmp12::layouts::WEB_VIEWER) =>
                {
                    let b = o.bounds.clone();
                    self.open_web_setup(b, Some(id), doc);
                }
                fmp12::layouts::kind::EXTERNAL if o.chart.is_some() => {
                    self.open_chart_setup(id, doc);
                }
                kind::BUTTON => self.open_button_setup(id, doc),
                kind::TAB_CONTROL => self.open_tab_setup(Some(id), Bounds::default()),
                kind::TAB_PANEL => {
                    if let Some(c) = o.parent {
                        self.open_tab_setup(Some(c), Bounds::default());
                    }
                }
                kind::PORTAL => self.open_portal_setup(id, doc),
                _ => {}
            }
        }
        // APP-10: a right-click on a field or a text object selects it; on
        // a part label or a part's background nothing changes. The menu
        // is the app's (`menus::context`).
        crate::menus::context::offer(&resp, || {
            use crate::menus::context::Target;
            let p = resp.interact_pointer_pos().or(resp.hover_pos())?;
            let lp = to_layout(p);
            if p.x < o0.x {
                return self.part_at(lp.y).map(Target::Part);
            }
            if let Some(id) = self.hit(lp) {
                let k = self.object(id)?.kind;
                if !matches!(k, kind::FIELD | kind::TEXT) {
                    return None;
                }
                if !self.sel.contains(&id) {
                    self.sel = BTreeSet::from([id]);
                }
                self.sel_part = None;
                return Some(Target::Object {
                    field: k == kind::FIELD,
                });
            }
            (page.contains(p) && self.part_at(lp.y).is_some()).then_some(Target::Background)
        });
        // Cursor feedback.
        if let Some(p) = resp.hover_pos() {
            let lp = to_layout(p);
            if self.tool != Tool::Select {
                ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
            } else if let Some((_, h)) = self.handle_at(lp) {
                use egui::CursorIcon::*;
                let c = [
                    ResizeNorthWest,
                    ResizeVertical,
                    ResizeNorthEast,
                    ResizeHorizontal,
                ][h % 4];
                ui.ctx().set_cursor_icon(c);
            } else if self.boundary_at(lp.y).is_some() && (p.x < o0.x || self.hit(lp).is_none()) {
                ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
            }
        }
        if let Some(o) = self.grow.and_then(|id| self.object(id)) {
            let size = look::resolve(theme, &ObjectStyle::parse(&o.style_raw)).font_size;
            self.grow_text(size);
        }
        // The insertion point of Insert › Text, one line high.
        if let Some(p) = self.text_point {
            let x = o0.x + p.x;
            painter.vline(
                x,
                (o0.y + p.y)..=(o0.y + p.y + 23.0),
                Stroke::new(1.0, Color32::BLACK),
            );
        }
        // Inline text editing (the object may be new this frame: the text
        // tool's click made it after `l` was taken).
        if let Some((id, buf)) = &mut self.text_edit {
            let id = *id;
            let lay = &self.layout;
            if let Some(o) = lay.objects.iter().find(|o| o.id == id) {
                let r = to_screen(rect_of(&lay.absolute(o)));
                let edit = ui.put(
                    r.expand(2.0),
                    egui::TextEdit::multiline(buf).desired_rows(1),
                );
                if !edit.has_focus() && !edit.lost_focus() {
                    edit.request_focus();
                }
                let (at, n) = crate::editing::selection(ui.ctx(), edit.id);
                self.caret = Some((id, at, n));
                if edit.lost_focus() {
                    self.end_text_edit();
                }
            } else {
                self.text_edit = None;
            }
        }
    }

    fn rulers(&self, painter: &egui::Painter, area: Rect, o0: Pos2) {
        let ruler_bg = Color32::from_gray(245);
        let top_ruler = Rect::from_min_max(area.min, egui::pos2(area.max.x, area.min.y + RULER));
        let left_ruler = Rect::from_min_max(area.min, egui::pos2(area.min.x + RULER, area.max.y));
        painter.rect_filled(top_ruler, 0.0, ruler_bg);
        painter.rect_filled(left_ruler, 0.0, ruler_bg);
        let tick = Stroke::new(0.5, Color32::from_gray(110));
        let small = egui::FontId::proportional(9.0);
        let len = |v: f32| {
            if v as i32 % 100 == 0 {
                RULER
            } else if v as i32 % 50 == 0 {
                8.0
            } else {
                4.0
            }
        };
        let mut v = 0.0;
        while o0.x + v <= area.max.x {
            painter.vline(
                o0.x + v,
                (top_ruler.bottom() - len(v))..=top_ruler.bottom(),
                tick,
            );
            if v as i32 % 100 == 0 {
                painter.text(
                    egui::pos2(o0.x + v + 2.0, top_ruler.top()),
                    egui::Align2::LEFT_TOP,
                    format!("{v}"),
                    small.clone(),
                    Color32::from_gray(80),
                );
            }
            v += 10.0;
        }
        let mut v = 0.0;
        while o0.y + v <= area.max.y {
            painter.hline(
                (left_ruler.right() - len(v))..=left_ruler.right(),
                o0.y + v,
                tick,
            );
            if v as i32 % 100 == 0 && v > 0.0 {
                painter.text(
                    egui::pos2(left_ruler.left() + 1.0, o0.y + v + 1.0),
                    egui::Align2::LEFT_TOP,
                    format!("{v}"),
                    small.clone(),
                    Color32::from_gray(80),
                );
            }
            v += 10.0;
        }
    }

    // ---- Menus (`menus.rs`) -------------------------------------------

    /// Selected objects the Arrange menu can move.
    pub fn movable_count(&self) -> usize {
        self.movable().len()
    }

    /// A group is selected (Arrange › Ungroup).
    pub fn group_selected(&self) -> bool {
        self.sel
            .iter()
            .any(|i| self.object(*i).is_some_and(|o| o.kind == kind::GROUP))
    }

    /// Layouts › Duplicate Layout.
    pub fn ask_duplicate(&mut self) {
        self.pending = Some(Then::Op(LayoutOp::Duplicate));
    }

    /// The Inspector: Position, Styles, Appearance and Data tabs.
    /// The Inspector's tab below its tab icons (`panes::inspector_pane`).
    fn inspector_body(&mut self, ui: &mut egui::Ui, doc: &Doc) {
        let ids: Vec<u64> = self
            .layout
            .objects
            .iter()
            .filter(|o| self.sel.contains(&o.id))
            .map(|o| o.id)
            .collect();
        if ids.is_empty() {
            if let Some(i) = self.sel_part {
                self.part_inspector(ui, doc, i);
                return;
            }
            ui.label(tr("No objects selected"));
            if self.tab == Tab::Position {
                ui.horizontal(|ui| {
                    ui.label(tr("Layout width"));
                    let mut w = self.layout.width;
                    if crate::chrome::named(
                        ui.add(egui::DragValue::new(&mut w).range(1.0..=32000.0)),
                        tr("Layout width"),
                    )
                    .changed()
                    {
                        self.touch("width");
                        self.layout.width = w;
                    }
                });
            }
            return;
        }
        if ids.len() > 1 {
            ui.label(format!("{} {}", ids.len(), tr("objects selected")));
        }
        match self.tab {
            Tab::Position => {
                self.position_tab(ui, &ids);
                self.position_extra(ui, doc, &ids, true);
            }
            Tab::Styles => self.styles_tab(ui, doc, &ids),
            Tab::Appearance => self.appearance_text(ui, doc, &ids),
            Tab::Data => self.data_tab(ui, doc, &ids),
        }
    }

    fn part_inspector(&mut self, ui: &mut egui::Ui, doc: &Doc, i: usize) {
        let Some(p) = self.layout.parts.get(i).cloned() else {
            return;
        };
        ui.label(format!("{}: {}", tr("Part"), part_name(p.kind)));
        ui.horizontal(|ui| {
            ui.label(tr("Height"));
            let mut h = p.height;
            if crate::chrome::named(
                ui.add(
                    egui::DragValue::new(&mut h)
                        .range(1.0..=10000.0)
                        .suffix(" pt"),
                ),
                tr("Height"),
            )
            .changed()
            {
                self.touch("part-height");
                resize_part(&mut self.layout, i, h - p.height);
            }
        });
        if let Some((to, f)) = p.break_field {
            let name = doc
                .db
                .table_of(to)
                .and_then(|t| t.field(f))
                .map_or("?".to_string(), |x| x.name.clone());
            ui.label(format!("{}: {name}", tr("Sorted by")));
        }
        if ui
            .add_enabled(
                self.layout.parts.len() > 1,
                egui::Button::new(tr("Delete Part")),
            )
            .clicked()
        {
            self.delete_part(i);
        }
    }

    fn position_tab(&mut self, ui: &mut egui::Ui, ids: &[u64]) {
        let id = ids[0];
        let Some(o) = self.object(id).cloned() else {
            return;
        };
        if ids.len() == 1 {
            ui.horizontal(|ui| {
                ui.label(tr("Name"));
                let mut n = o.name.clone();
                if crate::chrome::named(ui.text_edit_singleline(&mut n), tr("Name")).changed() {
                    self.touch("name");
                    if let Some(x) = self.object_mut(id) {
                        x.name = n;
                    }
                }
            });
        }
        let abs = self.layout.absolute(&o);
        let mut v = [
            abs.left,
            abs.top,
            abs.right,
            abs.bottom,
            abs.right - abs.left,
            abs.bottom - abs.top,
        ];
        let before = v;
        // Shown in the units of Preferences › Layout (points inside).
        let (k, unit) = crate::prefs::unit();
        let mut shown = v.map(|x| x / k);
        let was = shown;
        egui::Grid::new("position").num_columns(4).show(ui, |ui| {
            for row in [[0usize, 1], [2, 3], [4, 5]] {
                for i in row {
                    ui.label(tr(["Left", "Top", "Right", "Bottom", "Width", "Height"][i]));
                    crate::chrome::named(
                        ui.add(
                            egui::DragValue::new(&mut shown[i])
                                .speed(1.0 / k)
                                .max_decimals(if k == 1.0 { 1 } else { 3 })
                                .suffix(unit),
                        ),
                        tr(["Left", "Top", "Right", "Bottom", "Width", "Height"][i]),
                    );
                }
                ui.end_row();
            }
        });
        for i in 0..6 {
            if shown[i] != was[i] {
                v[i] = shown[i] * k;
            }
        }
        if v != before && !Self::locked(&o) {
            self.touch("position");
            let mut b = abs.clone();
            if v[0] != before[0] {
                b.right += v[0] - b.left;
                b.left = v[0];
            }
            if v[1] != before[1] {
                b.bottom += v[1] - b.top;
                b.top = v[1];
            }
            if v[2] != before[2] {
                b.right = v[2].max(b.left);
            }
            if v[3] != before[3] {
                b.bottom = v[3].max(b.top);
            }
            if v[4] != before[4] {
                b.right = b.left + v[4].max(0.0);
            }
            if v[5] != before[5] {
                b.bottom = b.top + v[5].max(0.0);
            }
            // Back to coordinates relative to the container.
            let (dy, dx) = (abs.top - o.bounds.top, abs.left - o.bounds.left);
            if let Some(x) = self.object_mut(id) {
                x.bounds = Bounds {
                    top: b.top - dy,
                    left: b.left - dx,
                    bottom: b.bottom - dy,
                    right: b.right - dx,
                };
            }
        }
        ui.separator();
        // Autosizing: the anchor bits of the object options.
        ui.label(tr("Autosizing"));
        ui.horizontal(|ui| {
            for (bit, name) in [
                (anchor::LEFT, "Left"),
                (anchor::TOP, "Top"),
                (anchor::RIGHT, "Right"),
                (anchor::BOTTOM, "Bottom"),
            ] {
                let mut on = o.options & bit != 0;
                if ui.checkbox(&mut on, tr(name)).changed() {
                    self.touch("anchors");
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
        });
        let mut lock = Self::locked(&o);
        if ui.checkbox(&mut lock, tr("Lock")).changed() {
            self.set_locked(lock);
        }
        ui.separator();
        ui.label(tr("Sliding & visibility"));
        use fmp12::layouts::{HIDE_WHEN_PRINTING, SLIDE_LEFT, SLIDE_UP};
        for (bit, name) in [
            (SLIDE_LEFT, "Slide left"),
            (SLIDE_UP, "Slide up"),
            (HIDE_WHEN_PRINTING, "Hide when printing"),
        ] {
            let mut on = o.options & bit != 0;
            if ui.checkbox(&mut on, tr(name)).changed() {
                self.touch(name);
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

    fn set_styles(&mut self, ids: &[u64], what: &'static str, f: impl Fn(&[u8]) -> Vec<u8>) {
        self.touch(what);
        for o in self
            .layout
            .objects
            .iter_mut()
            .filter(|o| ids.contains(&o.id))
        {
            o.style_raw = f(&o.style_raw);
        }
    }

    /// LAY-14 §2.2: *Rayon d'angle* `v` on the corners of `bits` (1
    /// top-right, 2 bottom-right, 4 bottom-left, 8 top-left): local
    /// properties 32–35, the value a pair of lengths in field 13.
    pub(crate) fn set_radius(&mut self, ids: &[u64], bits: u8, v: f64) {
        let l = Length {
            value: v.max(0.0),
            unit: Unit::Pt,
        };
        let pv = theme::Value::Pair(l, l);
        self.set_styles(ids, "radius", |s| {
            let mut s = s.to_vec();
            for i in (0..4).filter(|i| bits & (1 << i) != 0) {
                s = theme::with_local_prop(&s, SELF, NORMAL, prop::BORDER_RADIUS + i, Some(&pv));
            }
            s
        });
    }

    /// Sets (or with `None` removes) a local `.self` property of the
    /// selected objects.
    fn set_prop(&mut self, ids: &[u64], what: &'static str, id: u32, v: Option<theme::Value>) {
        self.set_styles(ids, what, |s| {
            theme::with_local_prop(s, SELF, NORMAL, id, v.as_ref())
        });
    }

    fn styles_tab(&mut self, ui: &mut egui::Ui, doc: &Doc, ids: &[u64]) {
        let Some(o) = self.object(ids[0]).cloned() else {
            return;
        };
        let theme = doc.db.themes.iter().find(|t| t.number == self.layout.theme);
        if let Some(t) = theme {
            ui.label(format!("{}: {}", tr("Theme"), t.name));
        }
        let style = ObjectStyle::parse(&o.style_raw);
        // Named styles of the object's type (shapes share type 54).
        let ty = style.object_type;
        let mut names: Vec<String> = theme
            .map(|t| {
                t.styles
                    .keys()
                    .filter(|(t2, n)| {
                        !n.is_empty() && (*t2 == ty || matches!(ty, 50..=53) && *t2 == 54)
                    })
                    .map(|(_, n)| n.clone())
                    .collect()
            })
            .unwrap_or_default();
        names.dedup();
        let shown = |n: &str| -> String {
            if n.is_empty() {
                tr("Default").to_string()
            } else {
                self.displays
                    .get(n)
                    .cloned()
                    .unwrap_or_else(|| n.to_string())
            }
        };
        let mut pick = None;
        egui::ScrollArea::vertical()
            .max_height(320.0)
            .show(ui, |ui| {
                for n in std::iter::once(String::new()).chain(names.iter().cloned()) {
                    if ui.selectable_label(n == style.name, shown(&n)).clicked() {
                        pick = Some(n);
                    }
                }
            });
        if let Some(n) = pick {
            let d = self.displays.get(&n).cloned().unwrap_or_else(|| n.clone());
            self.set_styles(ids, "style", |s| {
                fmstore::themes::without_local(&theme::with_style_name(s, &n, &d))
            });
        }
        // LAY-04 §2.5: the object's look as a new style of the theme.
        if ids.len() == 1 && ui.button(tr("Save as New Style…")).clicked() {
            self.open_save_style(ids[0]);
        }
        if !style.local.is_empty()
            && ui
                .button(tr("Revert Changes to Style"))
                .on_hover_text(tr("Use the style's values"))
                .clicked()
        {
            self.set_styles(ids, "clear", fmstore::themes::without_local);
        }
    }

    /// Inspector › Appearance › Text: font, size, style, colour and
    /// alignment.
    pub(super) fn appearance_text(&mut self, ui: &mut egui::Ui, doc: &Doc, ids: &[u64]) {
        let Some(o) = self.object(ids[0]).cloned() else {
            return;
        };
        let theme = doc.db.themes.iter().find(|t| t.number == self.layout.theme);
        let style = ObjectStyle::parse(&o.style_raw);
        let lk = look::resolve(theme, &style);
        let props = theme
            .map(|t| t.resolve(&style, SELF, NORMAL))
            .unwrap_or_default();
        egui::Grid::new("appearance_text")
            .num_columns(2)
            .show(ui, |ui| {
                // Font family: an entry of the file's font catalog.
                ui.label(tr("Font"));
                let cur = props.enum_value(prop::FONT_FAMILY);
                let name = |i: Option<i64>| {
                    i.and_then(|i| self.fonts.iter().find(|f| f.0 == i))
                        .map_or(tr("Default").to_string(), |f| {
                            f.1.split(',').next().unwrap_or_default().to_string()
                        })
                };
                let mut pick = None;
                let r = egui::ComboBox::from_id_salt("font")
                    .selected_text(name(cur))
                    .width(160.0)
                    .show_ui(ui, |ui| {
                        for (i, f) in &self.fonts {
                            let n = f.split(',').next().unwrap_or_default();
                            if ui.selectable_label(cur == Some(*i), n).clicked() {
                                pick = Some(*i);
                            }
                        }
                    });
                crate::chrome::named(r.response, tr("Font"));
                if let Some(i) = pick {
                    self.set_prop(ids, "font", prop::FONT_FAMILY, Some(theme::Value::Enum(i)));
                }
                ui.end_row();
                ui.label(tr("Size"));
                let mut sz = lk.font_size as f64;
                if crate::chrome::named(
                    ui.add(
                        egui::DragValue::new(&mut sz)
                            .range(4.0..=500.0)
                            .suffix(" pt"),
                    ),
                    tr("Size"),
                )
                .changed()
                {
                    self.set_prop(ids, "size", prop::FONT_SIZE, Some(pt(sz)));
                }
                ui.end_row();
                ui.label(tr("Style"));
                ui.horizontal(|ui| {
                    let bold = props.enum_value(prop::FONT_WEIGHT) == Some(2);
                    let italic = props.enum_value(prop::FONT_STYLE) == Some(2);
                    let under = props.enum_value(prop::UNDERLINE).unwrap_or(0) != 0;
                    let strike = props.enum_value(prop::STRIKETHROUGH).unwrap_or(0) != 0;
                    for (on, label, p, yes, no, what) in [
                        (bold, "B", prop::FONT_WEIGHT, 2, 1, "bold"),
                        (italic, "I", prop::FONT_STYLE, 2, 1, "italic"),
                        (under, "U", prop::UNDERLINE, 1, 0, "underline"),
                        (strike, "S", prop::STRIKETHROUGH, 1, 0, "strike"),
                    ] {
                        let tip = match what {
                            "bold" => "Bold",
                            "italic" => "Italic",
                            "underline" => "Underline",
                            _ => "Strikethrough",
                        };
                        let r = ui.selectable_label(on, egui::RichText::new(label).strong());
                        let r = crate::chrome::named(r, tr(tip));
                        if r.on_hover_text(tr(tip)).clicked() {
                            let v = if on { no } else { yes };
                            self.set_prop(ids, what, p, Some(theme::Value::Enum(v)));
                        }
                    }
                });
                ui.end_row();
                ui.label(tr("Color"));
                let mut c = lk.color;
                if crate::chrome::named(ui.color_edit_button_srgba(&mut c), tr("Color")).changed() {
                    let v = theme::Value::Color(rgba(c));
                    self.set_styles(ids, "text", |s| {
                        let s = theme::with_local_prop(s, TEXT, NORMAL, prop::COLOR, None);
                        theme::with_local_prop(&s, SELF, NORMAL, prop::COLOR, Some(&v))
                    });
                }
                ui.end_row();
                ui.label(tr("Align"));
                ui.horizontal(|ui| {
                    let cur = props.enum_value(prop::TEXT_ALIGN).unwrap_or(1);
                    for (v, label, tip) in [
                        (1, "L", "Align Left"),
                        (2, "C", "Center"),
                        (3, "R", "Align Right"),
                        (4, "J", "Justify"),
                    ] {
                        let r = crate::chrome::named(ui.selectable_label(cur == v, label), tr(tip));
                        if r.on_hover_text(tr(tip)).clicked() {
                            self.set_prop(
                                ids,
                                "align",
                                prop::TEXT_ALIGN,
                                Some(theme::Value::Enum(v)),
                            );
                        }
                    }
                });
                ui.end_row();
            });
    }

    /// APP-11 v1.1 §2.6: the text objects selected, which Format's text
    /// commands act on in Layout mode.
    fn text_targets(&self) -> Vec<u64> {
        self.layout
            .objects
            .iter()
            .filter(|o| o.kind == kind::TEXT && self.sel.contains(&o.id))
            .map(|o| o.id)
            .collect()
    }

    /// APP-11 v1.1 §2.6: Format's state for the first text object
    /// selected (its style's font, size, faces and colour), and the font
    /// families it lists; `None` with no text object selected.
    pub(crate) fn text_style(&self, doc: &Doc) -> Option<(crate::textstyle::Current, Vec<String>)> {
        use fmstore::styled::{CharStyle, ParaStyle, mask};
        let o = self.object(*self.text_targets().first()?)?;
        let theme = doc.db.themes.iter().find(|t| t.number == self.layout.theme);
        let style = ObjectStyle::parse(&o.style_raw);
        let lk = look::resolve(theme, &style);
        let props = theme
            .map(|t| t.resolve(&style, SELF, NORMAL))
            .unwrap_or_default();
        let [r, g, b, a] = lk.color.to_array();
        let size = lk.font_size.round().clamp(1.0, 999.0) as u16;
        let mut chars = CharStyle::plain(size, [r, g, b, a]);
        for (m, p, yes) in [
            (mask::BOLD, prop::FONT_WEIGHT, 2),
            (mask::ITALIC, prop::FONT_STYLE, 2),
            (mask::UNDERLINE, prop::UNDERLINE, 1),
            (mask::STRIKE, prop::STRIKETHROUGH, 1),
        ] {
            chars.set_face_attr(m, props.enum_value(p) == Some(yes));
        }
        let family = |f: &str| f.split(',').next().unwrap_or_default().trim().to_string();
        let cur = crate::textstyle::Current {
            chars,
            para: ParaStyle::new(0, 1.0, lk.align + 1),
            family: lk
                .family
                .as_deref()
                .map_or_else(|| tr("Default").to_string(), family),
            size,
            rgb: [r, g, b],
        };
        let mut names: Vec<String> = self.fonts.iter().map(|f| family(&f.1)).collect();
        names.sort_by_key(|s| s.to_lowercase());
        names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        Some((cur, names))
    }

    /// APP-11 v1.1 §2.6: a Format text command on the text objects
    /// selected, as the Inspector's text settings; each then fits its
    /// text (« 200 → 88 pt » after *Gras*). False with no text object.
    pub(crate) fn format_texts(&mut self, doc: &Doc, f: &crate::textstyle::Fmt) -> bool {
        use crate::textstyle::Fmt;
        use fmstore::styled::{Attr, attr};
        let ids = self.text_targets();
        let Some((cur, _)) = self.text_style(doc) else {
            return false;
        };
        let face = |a: Attr| match a {
            attr::BOLD => Some((prop::FONT_WEIGHT, 2, 1, "bold")),
            attr::ITALIC => Some((prop::FONT_STYLE, 2, 1, "italic")),
            attr::UNDERLINE => Some((prop::UNDERLINE, 1, 0, "underline")),
            attr::STRIKE => Some((prop::STRIKETHROUGH, 1, 0, "strike")),
            _ => None,
        };
        let size = |s: u16| Some(pt(f64::from(s)));
        match f {
            Fmt::Font(name) => {
                let Some(i) = self.fonts.iter().find_map(|(i, n)| {
                    let first = n.split(',').next().unwrap_or_default().trim();
                    first.eq_ignore_ascii_case(name).then_some(*i)
                }) else {
                    return false;
                };
                self.set_prop(&ids, "font", prop::FONT_FAMILY, Some(theme::Value::Enum(i)));
            }
            Fmt::Size(s) => self.set_prop(&ids, "size", prop::FONT_SIZE, size(*s)),
            Fmt::Grow(up) => {
                let s = crate::textstyle::step(cur.size, *up);
                self.set_prop(&ids, "size", prop::FONT_SIZE, size(s));
            }
            Fmt::Face(m) => {
                let Some((p, yes, no, what)) = face(*m) else {
                    return false;
                };
                let v = if cur.has(*m) { no } else { yes };
                self.set_prop(&ids, what, p, Some(theme::Value::Enum(v)));
            }
            Fmt::Plain => {
                for m in LAYOUT_FACES {
                    if let Some((p, _, no, _)) = face(m) {
                        self.set_prop(&ids, "plain", p, Some(theme::Value::Enum(no)));
                    }
                }
            }
            Fmt::Color([r, g, b]) => {
                let v = theme::Value::Color(rgba(Color32::from_rgb(*r, *g, *b)));
                self.set_styles(&ids, "text", |s| {
                    let s = theme::with_local_prop(s, TEXT, NORMAL, prop::COLOR, None);
                    theme::with_local_prop(&s, SELF, NORMAL, prop::COLOR, Some(&v))
                });
            }
            Fmt::Align(_) | Fmt::Spacing(_) => return false,
        }
        self.fit_texts(doc, &ids);
        true
    }

    /// APP-11 v1.1 §2.6: text objects `ids` as wide as their longest
    /// line in their font (a right-aligned one keeps its right edge). A
    /// wrapping text keeps a width its lines do not fill. ponytail: the
    /// width of Helvetica at the text's size and weight, as [`text_width`].
    fn fit_texts(&mut self, doc: &Doc, ids: &[u64]) {
        let theme = doc.db.themes.iter().find(|t| t.number == self.layout.theme);
        for o in self
            .layout
            .objects
            .iter_mut()
            .filter(|o| ids.contains(&o.id))
        {
            let lk = look::resolve(theme, &ObjectStyle::parse(&o.style_raw));
            let text = o.text.clone().unwrap_or_default();
            let w = text
                .split(['\r', '\n'])
                .map(|l| f64::from(print::chart::text_width(l, lk.font_size, lk.bold).round()))
                .fold(0.0, f64::max)
                + 12.0;
            let wraps = o.text_flags.unwrap_or(0) & fmstore::layouts::TEXT_WRAP != 0;
            if wraps && w > o.bounds.right - o.bounds.left {
                continue;
            }
            if lk.align == 2 {
                o.bounds.left = o.bounds.right - w;
            } else {
                o.bounds.right = o.bounds.left + w;
            }
        }
    }

    fn data_tab(&mut self, ui: &mut egui::Ui, doc: &Doc, ids: &[u64]) {
        let Some(o) = self.object(ids[0]).cloned() else {
            return;
        };
        if o.kind == kind::PORTAL {
            self.portal_data(ui, doc, &o);
            return;
        }
        if ids.len() == 1 && self.object_data(ui, doc, &o) {
            self.data_extra(ui, doc, ids, true);
            return;
        }
        let Some((to_ref, field, rep)) = o.field else {
            ui.label(tr("No field selected"));
            self.data_extra(ui, doc, ids, true);
            return;
        };
        let to = (to_ref & 0xFFF) as u32;
        ui.label(tr("Field"));
        let mut new_to = to;
        let r = egui::ComboBox::from_id_salt("data_to")
            .selected_text(
                doc.db
                    .occurrences
                    .iter()
                    .find(|t| t.id == to)
                    .map_or("?", |t| t.name.as_str()),
            )
            .show_ui(ui, |ui| {
                for t in &doc.db.occurrences {
                    ui.selectable_value(&mut new_to, t.id, &t.name);
                }
            });
        crate::chrome::named(r.response, tr("Table"));
        let fields: Vec<(u32, String)> = doc
            .db
            .table_of(new_to)
            .map(|t| t.fields.iter().map(|f| (f.id, f.name.clone())).collect())
            .unwrap_or_default();
        let mut new_field = field as u32;
        let r = egui::ComboBox::from_id_salt("data_field")
            .selected_text(
                fields
                    .iter()
                    .find(|f| f.0 == new_field && new_to == to)
                    .map_or("", |f| f.1.as_str()),
            )
            .show_ui(ui, |ui| {
                for (id, name) in &fields {
                    ui.selectable_value(&mut new_field, *id, name);
                }
            });
        crate::chrome::named(r.response, tr("Field"));
        if (new_to, new_field) != (to, field as u32) && fields.iter().any(|f| f.0 == new_field) {
            self.touch("field");
            if let Some(x) = self.object_mut(o.id) {
                x.field = Some((0x104000 | new_to as u64, new_field as u64, rep));
            }
        }
        ui.separator();
        ui.label(tr("Control style"));
        // The concealed edit box (last) is an edit box with a flag.
        let last = CONTROLS.len() - 1;
        let cur = if crate::controls::concealed(&o) {
            Some(last)
        } else {
            CONTROLS[..last].iter().position(|c| c.0 == o.display)
        };
        let mut d = cur;
        let r = egui::ComboBox::from_id_salt("data_display")
            .selected_text(cur.map_or("…", |i| tr(CONTROLS[i].2)))
            .show_ui(ui, |ui| {
                for (i, c) in CONTROLS.iter().enumerate() {
                    ui.selectable_value(&mut d, Some(i), tr(c.2));
                }
            });
        crate::chrome::named(r.response, tr("Control style"));
        if d != cur
            && let Some(i) = d
        {
            self.touch("display");
            let (display, ty, _) = CONTROLS[i];
            for x in self
                .layout
                .objects
                .iter_mut()
                .filter(|x| ids.contains(&x.id) && x.kind == kind::FIELD)
            {
                x.display = display;
                // LAY-02 v1.15 §2.11.1 (X43): the scroll bar's 68 on an
                // edit box only; the bit stays on the others.
                let bar = x.field_flags & field_flags::FO_SCROLL_BAR != 0;
                let ty = if display == 0 && i != last && bar {
                    fmstore::layouts::STYLE_FIELD_SCROLL as u32
                } else {
                    ty
                };
                x.style_raw = theme::with_object_type(&x.style_raw, ty);
                x.field_flags &= !field_flags::CONCEALED;
                if i == last {
                    x.field_flags |= field_flags::CONCEALED;
                }
            }
        }
        // LAY-02 v1.13 §2.11 (X20): an edit box's vertical scroll bar.
        if o.display == 0 && !crate::controls::concealed(&o) {
            let mut bar = o.field_flags & field_flags::FO_SCROLL_BAR != 0;
            if ui
                .checkbox(&mut bar, panes::t("Show vertical scroll bar"))
                .changed()
            {
                self.each_field(ids, "scroll_bar", |x| x.set_scroll_bar(bar));
            }
        }
        if o.display != 0 && o.display != 6 {
            ui.label(tr("Value list"));
            let mut vl = o.value_list;
            let name = |v: Option<u32>| {
                v.and_then(|v| doc.db.value_lists.iter().find(|x| x.id == v))
                    .map_or(tr("<None>").to_string(), |x| x.name.clone())
            };
            let r = egui::ComboBox::from_id_salt("data_vl")
                .selected_text(name(vl))
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut vl, None, tr("<None>"));
                    for v in &doc.db.value_lists {
                        ui.selectable_value(&mut vl, Some(v.id), &v.name);
                    }
                });
            crate::chrome::named(r.response, tr("Value list"));
            if vl != o.value_list {
                self.touch("valuelist");
                for x in self
                    .layout
                    .objects
                    .iter_mut()
                    .filter(|x| ids.contains(&x.id) && x.kind == kind::FIELD)
                {
                    x.value_list = vl;
                }
            }
        }
        // FND-07 §2.1: Behavior › « Inclure la rubrique dans la recherche
        // rapide » and « Réinitialiser la recherche rapide »; Formatage.
        ui.separator();
        ui.label(setup_t("Behavior"));
        let mut qf = crate::layout_setup::in_quick_find(&o);
        if ui
            .checkbox(&mut qf, setup_t("Include field for Quick Find"))
            .changed()
        {
            self.touch("quickfind");
            for x in self
                .layout
                .objects
                .iter_mut()
                .filter(|x| ids.contains(&x.id) && x.kind == kind::FIELD)
            {
                crate::layout_setup::set_quick_find(x, qf);
            }
        }
        if crate::layout_setup::reset_quick_find_button(ui, &self.layout.objects) {
            self.touch("quickfind_reset");
            crate::layout_setup::reset_quick_find(&mut self.layout.objects);
        }
        ui.separator();
        self.data_extra(ui, doc, ids, true);
    }

    fn portal_data(&mut self, ui: &mut egui::Ui, doc: &Doc, o: &LayoutObject) {
        let Some((to, rows, first)) = o.portal else {
            return;
        };
        let t = (to & 0xFFF) as u32;
        ui.label(tr("Show related records from"));
        let mut nt = t;
        let r = egui::ComboBox::from_id_salt("portal_to")
            .selected_text(
                doc.db
                    .occurrences
                    .iter()
                    .find(|x| x.id == t)
                    .map_or("?", |x| x.name.as_str()),
            )
            .show_ui(ui, |ui| {
                for x in related(doc, (self.layout.table_occurrence & 0xFFF) as u32) {
                    ui.selectable_value(&mut nt, x.0, x.1);
                }
            });
        crate::chrome::named(r.response, tr("Show related records from"));
        let (mut r, mut f) = (rows, first);
        ui.horizontal(|ui| {
            ui.label(tr("Initial row"));
            crate::chrome::named(
                ui.add(egui::DragValue::new(&mut f).range(1..=1000)),
                tr("Initial row"),
            );
            ui.label(tr("Number of rows"));
            crate::chrome::named(
                ui.add(egui::DragValue::new(&mut r).range(1..=1000)),
                tr("Number of rows"),
            );
        });
        if (nt, r, f) != (t, rows, first) {
            self.touch("portal");
            if let Some(x) = self.object_mut(o.id) {
                x.portal = Some((0x104000 | nt as u64, r, f));
            }
        }
    }

    /// Specify Field, Portal Setup, Tab Control Setup, Part Setup, Button
    /// Setup, New Layout, Delete Layout and Layout Setup dialogs.
    pub fn dialogs(&mut self, ctx: &egui::Context, doc: &Doc, scripts: &[(u32, String)]) {
        if self.extra.scripts.as_slice() != scripts {
            self.extra.scripts = scripts.to_vec();
        }
        self.object_dialogs(ctx, doc);
        self.parts_dialogs(ctx, doc);
        self.controls_dialogs(ctx, doc);
        self.theme_dialogs(ctx);
        let mut close = false;
        let mut done = false;
        let layout_to = (self.layout.table_occurrence & 0xFFF) as u32;
        let occurrence = |id: u32| {
            doc.db
                .occurrences
                .iter()
                .find(|t| t.id == id)
                .map_or("?".to_string(), |t| t.name.clone())
        };
        let buttons = |ui: &mut egui::Ui, ok: bool, done: &mut bool, close: &mut bool| {
            ui.horizontal(|ui| {
                if ui.add_enabled(ok, egui::Button::new("OK")).clicked() {
                    *done = true;
                }
                if ui.button(tr("Cancel")).clicked() {
                    *close = true;
                }
            });
        };
        let fields_of = |to: u32| -> Vec<(u32, String)> {
            doc.db
                .table_of(to)
                .map(|t| t.fields.iter().map(|f| (f.id, f.name.clone())).collect())
                .unwrap_or_default()
        };
        match &mut self.dialog {
            Some(Dialog::Field {
                to,
                field,
                label,
                merge,
                ..
            }) => {
                let merge = *merge;
                use crate::wpf::{self, ROW_INK, at};
                // VIS-24: « Rubrique », a 249 × 315 px client area.
                let shut = wpf::dialog(
                    ctx,
                    "specify_field",
                    tr("Specify Field"),
                    [249.0, 315.0],
                    |ui| {
                        let o = wpf::origin(ui);
                        let name = |id: u32| {
                            if id == layout_to {
                                format!("{} (“{}”)", tr("Current Table"), occurrence(id))
                            } else {
                                occurrence(id)
                            }
                        };
                        let items: Vec<(u32, String, bool)> = doc
                            .db
                            .occurrences
                            .iter()
                            .map(|t| (t.id, name(t.id), t.id == *to))
                            .collect();
                        let items: Vec<_> = items
                            .iter()
                            .map(|(i, s, on)| (*i, s.as_str(), *on))
                            .collect();
                        let r = at(o, [11.0, 41.0, 229.0, 21.0]);
                        if let Some(t) =
                            wpf::combo_look(ui, r, "sf_to", &name(*to), true, &items, true)
                            && t != *to
                        {
                            *to = t;
                            *field = None;
                        }
                        wpf::list_box(
                            ui,
                            at(o, [11.0, 66.0, 229.0, 214.0]),
                            crate::chrome::rgb(0xB7D9ED),
                        );
                        let mut rows = ui.new_child(
                            egui::UiBuilder::new().max_rect(at(o, [12.0, 67.0, 227.0, 212.0])),
                        );
                        egui::ScrollArea::vertical()
                            .id_salt("sf_fields")
                            .auto_shrink(false)
                            .show(&mut rows, |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                for (id, n) in fields_of(*to) {
                                    let (r, _) = ui.allocate_exact_size(
                                        egui::vec2(227.0, 20.0),
                                        egui::Sense::hover(),
                                    );
                                    let o = r.min - egui::vec2(12.0, 67.0);
                                    if *field == Some(id) {
                                        ui.painter().rect_filled(
                                            r,
                                            0.0,
                                            crate::chrome::rgb(0xCCE8FF),
                                        );
                                    }
                                    let row = wpf::row(ui, r, id);
                                    let t = wpf::text(ui, o, 23.0, 70.0, &n, ROW_INK);
                                    if row.clicked() || t.clicked() {
                                        *field = Some(id);
                                    }
                                    if row.double_clicked() || t.double_clicked() {
                                        done = true;
                                    }
                                }
                            });
                        wpf::check(ui, o, 11.0, 287.0, tr("Create label"), label, !merge);
                        // ponytail: opening Manage Database from here is not built: greyed.
                        let r = at(o, [218.0, 283.0, 22.0, 22.0]);
                        let s = if crate::i18n::french() {
                            "Gérer la base de données"
                        } else {
                            "Manage Database"
                        };
                        wpf::button(ui, r, "", false, false);
                        crate::chrome::region(ui, r, s);
                        // A database: a cylinder.
                        let line = egui::Stroke::new(1.0, crate::chrome::rgb(0xADB2B5));
                        let c = r.shrink2(egui::vec2(6.0, 4.0));
                        ui.painter()
                            .rect_stroke(c, 3.0, line, egui::StrokeKind::Inside);
                        ui.painter().hline(c.x_range(), c.top() + 4.5, line);
                        if wpf::button(
                            ui,
                            at(o, [85.0, 314.0, 75.0, 22.0]),
                            "OK",
                            field.is_some(),
                            true,
                        )
                        .clicked()
                        {
                            done = true;
                        }
                        if wpf::button(
                            ui,
                            at(o, [165.0, 314.0, 75.0, 22.0]),
                            tr("Cancel"),
                            true,
                            false,
                        )
                        .clicked()
                        {
                            close = true;
                        }
                    },
                );
                if shut {
                    close = true;
                }
            }
            Some(Dialog::Portal {
                to,
                rows,
                fields,
                adding: Some(pick),
                ..
            }) => {
                use crate::wpf::{self, INK, ROW_INK, at};
                let to = *to;
                // VIS-44: a 495 × 224 px client area; related fields as « ::Name ».
                let title = tr("Add Fields to Portal");
                let all = fields_of(to);
                let shut = wpf::dialog(ctx, "portal_fields", title, [495.0, 224.0], |ui| {
                    let o = wpf::origin(ui);
                    wpf::text(ui, o, 11.0, 43.0, tr("Available Fields"), INK);
                    let name = occurrence(to);
                    let r = at(o, [11.0, 61.0, 196.0, 21.0]);
                    wpf::combo_look(
                        ui,
                        r,
                        "pf_to",
                        &name,
                        true,
                        &[(to, name.as_str(), true)],
                        true,
                    );
                    wpf::text(ui, o, 299.0, 69.0, tr("Included Fields"), INK);
                    let line = crate::chrome::rgb(0x828790);
                    let lists = [
                        (11.0, 196.0, all.clone()),
                        (
                            299.0,
                            186.0,
                            fields
                                .iter()
                                .filter_map(|f| all.iter().find(|x| x.0 == *f).cloned())
                                .collect::<Vec<_>>(),
                        ),
                    ];
                    for (side, (x, w, list)) in lists.iter().enumerate() {
                        wpf::list_box(ui, at(o, [*x, 87.0, *w, 123.0]), line);
                        let mut child = ui.new_child(
                            egui::UiBuilder::new().max_rect(at(o, [x + 1.0, 88.0, w - 2.0, 121.0])),
                        );
                        egui::ScrollArea::vertical()
                            .id_salt(("pf_list", side))
                            .auto_shrink(false)
                            .show(&mut child, |ui| {
                                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                                ui.add_space(1.0);
                                for (id, n) in list {
                                    let size = egui::vec2(w - 2.0, 20.0);
                                    let (rr, _) =
                                        ui.allocate_exact_size(size, egui::Sense::hover());
                                    if side == 0 && *pick == Some(*id) {
                                        ui.painter().rect_filled(
                                            rr,
                                            0.0,
                                            crate::chrome::rgb(0xCCE8FF),
                                        );
                                    }
                                    let s = format!("::{n}");
                                    let tr_ = egui::Rect::from_min_size(
                                        rr.min + egui::vec2(11.0, 2.0),
                                        egui::vec2(w - 30.0, 15.0),
                                    );
                                    let hits = [
                                        wpf::row(ui, rr, ("pf", side, *id)),
                                        wpf::cell(ui, tr_, w - 30.0, &s, ROW_INK),
                                    ];
                                    let double = hits.iter().any(|h| h.double_clicked());
                                    if side == 0 && hits.iter().any(|h| h.clicked()) {
                                        *pick = Some(*id);
                                    }
                                    // Double-click: added, or taken out.
                                    if double && side == 0 && !fields.contains(id) {
                                        fields.push(*id);
                                    } else if double && side == 1 {
                                        fields.retain(|f| f != id);
                                    }
                                }
                            });
                    }
                    let b = |y: f32| at(o, [213.0, y, 80.0, 26.0]);
                    let can = pick.is_some_and(|p| !fields.contains(&p));
                    if wpf::button(ui, b(104.0), tr("Move"), can, false).clicked()
                        && let Some(p) = *pick
                    {
                        fields.push(p);
                    }
                    if wpf::button(ui, b(135.0), tr("Move All"), true, false).clicked() {
                        *fields = all.iter().map(|f| f.0).collect();
                    }
                    let any = !fields.is_empty();
                    if wpf::button(ui, b(166.0), tr("Clear All"), any, false).clicked() {
                        fields.clear();
                    }
                    if wpf::button(ui, at(o, [356.0, 224.0, 60.0, 22.0]), "OK", true, true)
                        .clicked()
                    {
                        done = true;
                    }
                    let r = at(o, [423.0, 224.0, 60.0, 22.0]);
                    if wpf::button(ui, r, tr("Cancel"), true, false).clicked() {
                        // The portal stays, without fields.
                        fields.clear();
                        done = true;
                    }
                });
                if shut {
                    fields.clear();
                    done = true;
                }
                let _ = rows;
            }
            Some(Dialog::Portal {
                to, rows, adding, ..
            }) => {
                egui::Modal::new(egui::Id::NULL.with("portal_setup")).show(ctx, |ui| {
                    ui.set_min_width(340.0);
                    ui.heading(tr("Portal Setup"));
                    ui.label(tr("Show related records from"));
                    egui::ComboBox::from_id_salt("ps_to")
                        .selected_text(if *to == 0 {
                            tr("<Select>").to_string()
                        } else {
                            occurrence(*to)
                        })
                        .width(240.0)
                        .show_ui(ui, |ui| {
                            for (id, name) in related(doc, layout_to) {
                                ui.selectable_value(to, id, name);
                            }
                        });
                    ui.horizontal(|ui| {
                        ui.label(tr("Number of rows"));
                        ui.add(egui::DragValue::new(rows).range(1..=200));
                    });
                    buttons(ui, *to != 0, &mut done, &mut close);
                });
                // OK: the fields to add next (VIS-44).
                if std::mem::take(&mut done) {
                    *adding = Some(None);
                }
            }
            Some(Dialog::PortalSetup {
                to,
                rows,
                first,
                sort,
                filter_on,
                filter,
                flags,
                alt_row,
                active_row,
                error,
                sub,
                ..
            }) => {
                use crate::wpf::{self, INK, at};
                use fmp12::layouts::portal_flags as pf;
                // VIS-15: « Table externe », a 440 × 314 px client area.
                let shut = wpf::dialog(
                    ctx,
                    "portal_edit",
                    tr("Portal Setup"),
                    [440.0, 314.0],
                    |ui| {
                        let o = wpf::origin(ui);
                        wpf::text(ui, o, 13.0, 46.0, tr("Show related records from"), INK);
                        // Current Table, then the related and unrelated ones
                        // under their headings (`None`: a heading).
                        let cur = format!("{} (“{}”)", tr("Current Table"), occurrence(layout_to));
                        let rel = related(doc, layout_to);
                        let unrel: Vec<(u32, String)> = doc
                            .db
                            .occurrences
                            .iter()
                            .filter(|o| o.id != layout_to && !rel.iter().any(|r| r.0 == o.id))
                            .map(|o| (o.id, o.name.clone()))
                            .collect();
                        let mut items = vec![(Some(layout_to), cur.clone(), *to == layout_to)];
                        for (head, list) in [
                            (tr("Related Tables"), &rel),
                            (tr("Unrelated Tables"), &unrel),
                        ] {
                            items.push((None, head.to_string(), false));
                            if list.is_empty() {
                                items.push((None, tr("<None>").to_string(), false));
                            }
                            for (id, name) in list {
                                items.push((Some(*id), name.clone(), *to == *id));
                            }
                        }
                        let shown = if *to == layout_to {
                            cur
                        } else {
                            occurrence(*to)
                        };
                        let items: Vec<_> = items
                            .iter()
                            .map(|(v, n, on)| (*v, n.as_str(), *on))
                            .collect();
                        let r = at(o, [120.0, 42.0, 287.0, 21.0]);
                        if let Some(Some(id)) =
                            wpf::combo_look(ui, r, "pe_to", &shown, true, &items, true)
                            && id != *to
                        {
                            *to = id;
                            sort.clear();
                        }
                        // Sort and filter: their check box opens their dialog
                        // when turned on, Définir... any time.
                        let define = tr("Specify…");
                        let mut sorted = !sort.is_empty();
                        let r = at(o, [23.0, 75.0, 260.0, 19.0]);
                        if wpf::check_in(ui, r, tr("Sort portal records"), true, &mut sorted, true)
                            .clicked()
                        {
                            sort.clear();
                            if sorted && let Some(f) = fields_of(*to).first() {
                                sort.push(fmp12::graph::SortKey {
                                    to: *to,
                                    field: f.0,
                                    descending: false,
                                });
                                *sub = 1;
                            }
                        }
                        if wpf::button(ui, at(o, [296.0, 73.0, 91.0, 22.0]), define, true, false)
                            .clicked()
                        {
                            if sort.is_empty()
                                && let Some(f) = fields_of(*to).first()
                            {
                                sort.push(fmp12::graph::SortKey {
                                    to: *to,
                                    field: f.0,
                                    descending: false,
                                });
                            }
                            *sub = 1;
                        }
                        let r = at(o, [23.0, 101.0, 265.0, 19.0]);
                        if wpf::check_in(ui, r, tr("Filter portal records"), true, filter_on, true)
                            .clicked()
                            && *filter_on
                        {
                            *sub = 2;
                        }
                        let r = at(o, [296.0, 99.0, 91.0, 22.0]);
                        if wpf::button(ui, r, define, true, false).clicked() {
                            *filter_on = true;
                            *sub = 2;
                        }
                        // LAY-02 §2.6 v1.6: field 15.3 bits; `inv`: the box is
                        // checked when the bit is clear.
                        let bit =
                            |ui: &egui::Ui, f: &mut u64, r: [f32; 4], b: u64, inv, label, on| {
                                let mut v = (*f & b != 0) != inv;
                                if wpf::check_in(ui, at(o, r), tr(label), true, &mut v, on)
                                    .clicked()
                                {
                                    *f ^= b;
                                }
                            };
                        let r = [23.0, 127.0, 365.0, 19.0];
                        bit(
                            ui,
                            flags,
                            r,
                            pf::ALLOW_DELETE,
                            false,
                            "Allow deletion of portal records",
                            true,
                        );
                        let r = [23.0, 150.0, 226.0, 19.0];
                        bit(
                            ui,
                            flags,
                            r,
                            pf::SCROLL_BAR,
                            false,
                            "Show vertical scroll bar",
                            true,
                        );
                        let scroll = *flags & pf::SCROLL_BAR != 0;
                        let ink = if scroll {
                            INK
                        } else {
                            crate::chrome::rgb(0x6D6D6D)
                        };
                        wpf::text(ui, o, 42.0, 173.0, tr("Show scroll bar:"), ink);
                        let w = *flags & pf::WHEN_SCROLLING;
                        let ways = [
                            (0, tr("Always"), w == 0),
                            (pf::WHEN_SCROLLING, tr("When scrolling"), w != 0),
                        ];
                        let cur = if w == 0 { ways[0].1 } else { ways[1].1 };
                        let r = at(o, [221.0, 169.0, 150.0, 21.0]);
                        if let Some(w) = wpf::combo(ui, r, "pe_scroll", cur, scroll, &ways) {
                            *flags = *flags & !pf::WHEN_SCROLLING | w;
                        }
                        let r = [42.0, 192.0, 385.0, 19.0];
                        let reset = "Reset scroll bar when exiting record";
                        bit(ui, flags, r, pf::NO_RESET, true, reset, scroll);
                        wpf::group(ui, o, [13.0, 209.0, 418.0, 86.0], tr("Format"), wpf::BG);
                        wpf::text(ui, o, 23.0, 235.0, tr("Initial row:"), INK);
                        wpf::text_box(
                            ui,
                            at(o, [121.0, 231.0, 40.0, 22.0]),
                            first,
                            tr("Initial row:"),
                            true,
                        );
                        wpf::text(ui, o, 226.0, 235.0, tr("Number of rows:"), INK);
                        wpf::text_box(
                            ui,
                            at(o, [351.0, 231.0, 40.0, 22.0]),
                            rows,
                            tr("Number of rows:"),
                            true,
                        );
                        let r = at(o, [23.0, 253.0, 182.0, 19.0]);
                        wpf::check_in(ui, r, tr("Use alternate row state"), true, alt_row, true);
                        let r = at(o, [23.0, 272.0, 172.0, 19.0]);
                        wpf::check_in(ui, r, tr("Use active row state"), true, active_row, true);
                        if let Some(e) = error {
                            wpf::text(ui, o, 13.0, 308.0, e, Color32::RED);
                        }
                        if wpf::button(
                            ui,
                            at(o, [302.0, 305.0, 60.0, 22.0]),
                            tr("OK"),
                            *to != 0,
                            true,
                        )
                        .clicked()
                        {
                            done = true;
                        }
                        if wpf::button(
                            ui,
                            at(o, [369.0, 305.0, 60.0, 22.0]),
                            tr("Cancel"),
                            true,
                            false,
                        )
                        .clicked()
                        {
                            close = true;
                        }
                        // Its sort order or its filter, over it.
                        let fields = fields_of(*to);
                        let mut ok = false;
                        match *sub {
                            1 => {
                                egui::Modal::new(egui::Id::NULL.with("portal_sort")).show(
                                    ui.ctx(),
                                    |ui| {
                                        ui.set_min_width(360.0);
                                        ui.heading(tr("Sort portal records"));
                                        let mut drop = None;
                                        for (i, k) in sort.iter_mut().enumerate() {
                                            ui.horizontal(|ui| {
                                                egui::ComboBox::from_id_salt(("pe_sort", i))
                                                    .selected_text(
                                                        fields
                                                            .iter()
                                                            .find(|f| f.0 == k.field)
                                                            .map_or("", |f| f.1.as_str()),
                                                    )
                                                    .show_ui(ui, |ui| {
                                                        for (id, n) in &fields {
                                                            ui.selectable_value(
                                                                &mut k.field,
                                                                *id,
                                                                n,
                                                            );
                                                        }
                                                    });
                                                ui.checkbox(
                                                    &mut k.descending,
                                                    tr("Descending order"),
                                                );
                                                if ui.button("−").clicked() {
                                                    drop = Some(i);
                                                }
                                            });
                                        }
                                        if let Some(i) = drop {
                                            sort.remove(i);
                                        }
                                        if ui.button("+").clicked()
                                            && let Some(f) = fields.first()
                                        {
                                            sort.push(fmp12::graph::SortKey {
                                                to: *to,
                                                field: f.0,
                                                descending: false,
                                            });
                                        }
                                        ok = ui.button(tr("OK")).clicked();
                                    },
                                );
                            }
                            2 => {
                                egui::Modal::new(egui::Id::NULL.with("portal_filter")).show(
                                    ui.ctx(),
                                    |ui| {
                                        ui.set_min_width(420.0);
                                        ui.heading(tr("Filter portal records"));
                                        ui.add(
                                            egui::TextEdit::multiline(filter)
                                                .id_salt("pe_filter")
                                                .desired_rows(4)
                                                .desired_width(f32::INFINITY),
                                        );
                                        ok = ui.button(tr("OK")).clicked();
                                    },
                                );
                            }
                            _ => {}
                        }
                        if ok {
                            *sub = 0;
                        }
                    },
                );
                if shut {
                    close = true;
                }
            }
            Some(Dialog::NewLayout {
                report: Some(a), ..
            }) => match a.show(ctx, doc, tr("New Layout/Report")) {
                Some(true) => done = true,
                Some(false) => close = true,
                None => {}
            },
            Some(Dialog::NewLayout {
                name,
                to,
                kind,
                device,
                ty,
                report,
            }) => {
                use crate::chrome::rgb;
                use crate::wpf::{self, INK, at};
                // VIS-45: a 651 × 463 px client area, its top band white.
                let title = tr("New Layout/Report");
                let shut = wpf::dialog(ctx, "new_layout", title, [651.0, 463.0], |ui| {
                    let o = wpf::origin(ui);
                    let p = ui.painter().clone();
                    let band = at(o, [1.0, 31.0, 651.0, 67.0]);
                    p.rect_filled(band, 0.0, Color32::WHITE);
                    let fr = crate::i18n::french();
                    wpf::region(ui, band, if fr { "bandeau haut" } else { "top band" });
                    p.hline(
                        at(o, [1.0, 97.0, 651.0, 1.0]).x_range(),
                        o.y + 97.5,
                        (1.0, rgb(0xD5D5D5)),
                    );
                    for (y, h) in [(280.0, 2.0), (438.0, 3.0)] {
                        let r = at(o, [1.0, y, 650.0, h]);
                        p.rect_filled(r, 0.0, rgb(0xD5D5D5));
                    }
                    let s = if crate::i18n::french() {
                        "Afficher les enregistrements de :"
                    } else {
                        "Show records from:"
                    };
                    wpf::text(ui, o, 12.0, 59.0, s, INK);
                    let items: Vec<(u32, String)> = doc
                        .db
                        .occurrences
                        .iter()
                        .map(|t| (t.id, t.name.clone()))
                        .collect();
                    let items: Vec<_> = items
                        .iter()
                        .map(|(i, n)| (*i, n.as_str(), *i == *to))
                        .collect();
                    let r = at(o, [189.0, 55.0, 163.0, 22.0]);
                    if let Some(t) = wpf::combo(ui, r, "nl_to", &occurrence(*to), true, &items) {
                        *to = t;
                    }
                    let label = tr("Layout Name");
                    wpf::text(ui, o, 357.0, 59.0, &format!("{label} :"), INK);
                    // The name selected, focus there (until something else has it).
                    ui.visuals_mut().selection.bg_fill = rgb(0x99C9EF);
                    ui.visuals_mut().selection.stroke.color = INK;
                    let r = at(o, [454.0, 55.0, 169.0, 23.0]);
                    let resp = wpf::text_box(ui, r, name, label, true);
                    if ui.ctx().memory(|m| m.focused().is_none()) {
                        resp.request_focus();
                        let mut st =
                            egui::TextEdit::load_state(ui.ctx(), resp.id).unwrap_or_default();
                        let all = egui::text::CCursorRange::two(
                            egui::text::CCursor::new(0),
                            egui::text::CCursor::new(name.chars().count()),
                        );
                        st.cursor.set_char_range(Some(all));
                        st.store(ui.ctx(), resp.id);
                    }
                    // The devices: BaseCraft's own pictures, captions under them.
                    let devices = [
                        (55.0, 118.0, tr("Computer")),
                        (248.0, 119.0, tr("Touch Device")),
                        (437.0, 118.0, tr("Printer")),
                    ];
                    for (i, (x, y, s)) in devices.into_iter().enumerate() {
                        let r = at(o, [x, y, 153.0, 150.0]);
                        let id = ui.scope_id().with(("nl_device", i));
                        let resp = ui.interact(r, id, egui::Sense::click());
                        let on = *device == Some(i as u8);
                        resp.widget_info(|| {
                            egui::WidgetInfo::selected(egui::Role::Button, true, on, s)
                        });
                        if on || resp.hovered() {
                            let (fill, line) = if on {
                                (rgb(0xCCE8FF), rgb(0x99D1FF))
                            } else {
                                (rgb(0xE5F3FF), rgb(0xCCE8FF))
                            };
                            p.rect_filled(r, 0.0, fill);
                            p.rect_stroke(r, 0.0, (1.0, line), StrokeKind::Inside);
                        }
                        device_picture(&p, r, i);
                        let w = wpf::width(ui, s);
                        let cx = (x + (153.0 - w) / 2.0).round();
                        if (resp.clicked() | wpf::text(ui, o, cx, y + 124.0, s, INK).clicked())
                            && *device != Some(i as u8)
                        {
                            *device = Some(i as u8);
                            *kind = NewKind::Standard;
                            // LAY-12 §2.1: the computer's Form picked, the
                            // printer's none (Continue greyed until one is).
                            *ty = (i == 0).then_some(0);
                        }
                    }
                    // LAY-12 §2.1: the device's four layout types under
                    // the separator. 🔸 the vertical labels (LAY-11) and
                    // the printer's report are greyed.
                    let types: [(&str, bool); 4] = match *device {
                        Some(0) => [
                            (report::t("Form"), true),
                            (report::t("List"), true),
                            (report::t("Table"), true),
                            (report::t("Report"), true),
                        ],
                        Some(2) => [
                            (report::t("Labels"), true),
                            (report::t("Vertical Labels"), false),
                            (report::t("Envelopes"), true),
                            (report::t("Report"), false),
                        ],
                        _ => [("", false); 4],
                    };
                    if matches!(*device, Some(0 | 2)) {
                        for (i, (s, on)) in types.into_iter().enumerate() {
                            let x = 24.0 + 152.0 * i as f32;
                            let picked = *ty == Some(i as u8);
                            if wpf::radio(ui, o, x, 292.0, s, picked, on) && !picked {
                                *ty = Some(i as u8);
                                let content = String::new();
                                *kind = match (*device, i) {
                                    (Some(2), 0) => NewKind::Labels {
                                        format: Default::default(),
                                        content,
                                    },
                                    (Some(2), 2) => NewKind::Envelopes { content },
                                    _ => NewKind::Standard,
                                };
                            }
                        }
                    }
                    // A printer's labels or envelopes: their options
                    // (BaseCraft's own page).
                    if *device == Some(2) && !matches!(kind, NewKind::Standard) {
                        let mut child = ui.new_child(
                            egui::UiBuilder::new().max_rect(at(o, [24.0, 316.0, 600.0, 118.0])),
                        );
                        new_kind(&mut child, kind, &fields_of(*to));
                    }
                    // Orientation: greyed until a printer page is chosen.
                    for (x, w, s, on) in [
                        (11.0, 39.0, tr("Portrait"), true),
                        (49.0, 38.0, tr("Landscape"), false),
                    ] {
                        let r = at(o, [x, 452.0, w, 26.0]);
                        let (fill, line) = if on {
                            (rgb(0xF7F7F7), rgb(0xC4C4C4))
                        } else {
                            (rgb(0xF5F5F5), rgb(0xDDDDDD))
                        };
                        p.rect_filled(r, 0.0, fill);
                        p.rect_stroke(r, 0.0, (1.0, line), StrokeKind::Inside);
                        let page = if on {
                            egui::vec2(10.0, 14.0)
                        } else {
                            egui::vec2(14.0, 10.0)
                        };
                        let pg = Rect::from_center_size(r.center(), page);
                        p.rect_stroke(pg, 0.0, (1.0, rgb(0x838383)), StrokeKind::Inside);
                        wpf::region(ui, r, s);
                    }
                    // The printer's Continue, greyed until a type is picked.
                    let printer = *device == Some(2);
                    // Width and height in points: empty (🔸 their use);
                    // VIS-45: not shown before a device is chosen.
                    if device.is_some() {
                        for (x, s, k) in [
                            (110.0, report::t("Width:"), report::t("Width")),
                            (240.0, report::t("Height:"), report::t("Height")),
                        ] {
                            wpf::text(ui, o, x, 459.0, s, INK);
                            let w = wpf::width(ui, s);
                            let r = at(o, [x + w + 6.0, 455.0, 50.0, 23.0]);
                            wpf::text_box(ui, r, &mut String::new(), k, false);
                        }
                        wpf::text(ui, o, 380.0, 459.0, report::t("points"), INK);
                    }
                    let finish = if printer {
                        report::t("Continue")
                    } else {
                        tr("Finish")
                    };
                    let ok = !name.trim().is_empty() && (!printer || ty.is_some());
                    let r = at(o, [438.0, 455.0, 96.0, 23.0]);
                    if wpf::button(ui, r, finish, ok, true).clicked() {
                        if *device == Some(0) && *ty == Some(3) {
                            // Report: the assistant, in this window.
                            *report = Some(Box::new(report::Assistant::new(name.trim(), *to)));
                        } else {
                            done = true;
                        }
                    }
                    let r = at(o, [545.0, 455.0, 97.0, 23.0]);
                    if wpf::button(ui, r, tr("Cancel"), true, false).clicked() {
                        close = true;
                    }
                });
                close |= shut;
            }
            Some(Dialog::DeleteLayout) => {
                // VIS-59: as VIS-55, 367 × 172 px.
                let hit = crate::wpf::alert(
                    ctx,
                    "delete_layout",
                    [367.0, 172.0],
                    (crate::i18n::delete_layout_question(), [61.0, 41.0]),
                    None,
                    &[
                        (tr("Delete"), [218.0, 139.0, 70.0, 22.0]),
                        (tr("Cancel"), [296.0, 139.0, 60.0, 22.0]),
                    ],
                );
                match hit {
                    Some(0) => done = true,
                    Some(_) => close = true,
                    None => {}
                }
            }
            None => {}
        }
        if done {
            if let Some(d) = self.dialog.take() {
                self.finish_dialog(d, doc);
            }
        } else if close {
            self.dialog = None;
        }
        self.setup_dialog(ctx, doc, scripts);
    }

    fn setup_dialog(&mut self, ctx: &egui::Context, doc: &Doc, scripts: &[(u32, String)]) {
        let Some(s) = self.setup.as_mut() else {
            return;
        };
        let Some(ok) = s.show(ctx, doc, scripts) else {
            return;
        };
        if let Some(s) = self.setup.take().filter(|_| ok) {
            let before = self.layout.clone();
            if crate::layout_setup::apply(&mut self.layout, &s.layout) {
                self.settle();
                self.record(before, Some(Action::Format));
            }
        }
    }

    fn finish_dialog(&mut self, d: Dialog, doc: &Doc) {
        match d {
            Dialog::Field {
                to,
                field: Some(f),
                target: Some(id),
                ..
            } => {
                let new = Some((0x104000 | to as u64, f as u64, 1));
                if self
                    .object(id)
                    .is_some_and(|o| o.field.map(|x| (x.0, x.1)) != new.map(|x| (x.0, x.1)))
                {
                    self.checkpoint_as(Action::Format);
                    if let Some(o) = self.object_mut(id) {
                        let rep = o.field.map_or(1, |x| x.2);
                        o.field = Some((0x104000 | to as u64, f as u64, rep));
                    }
                }
            }
            Dialog::Field {
                to,
                field: Some(f),
                merge: true,
                ..
            } => self.insert_merge_field(doc, to, f),
            Dialog::Field {
                rect,
                to,
                field: Some(f),
                label,
                control: Some(i),
                ..
            } => self.insert_control(doc, rect, to, f, label, i),
            Dialog::Field {
                rect,
                to,
                field: Some(f),
                label,
                ..
            } => self.insert_field(doc, rect, to, f, label),
            Dialog::Field { .. } => {}
            Dialog::Portal {
                rect,
                to,
                rows,
                fields,
                ..
            } => self.insert_portal(doc, rect, to, rows, &fields),
            Dialog::PortalSetup {
                id,
                to,
                ref rows,
                ref first,
                ref sort,
                filter_on,
                ref filter,
                flags,
                alt_row,
                active_row,
                ..
            } => {
                let n = |s: &str| {
                    s.trim()
                        .parse::<u32>()
                        .ok()
                        .filter(|n| (1..=1000).contains(n))
                };
                let tokens = match (n(rows), n(first)) {
                    (Some(_), Some(_)) => Ok(()),
                    _ => Err(tr("The value must be between 1 and 1000 inclusive.").to_string()),
                };
                let tokens = tokens.and_then(|_| {
                    if filter.trim().is_empty() {
                        Ok(None)
                    } else {
                        objects::compile(doc, filter).map(Some)
                    }
                });
                let tokens = match tokens {
                    Ok(t) => t,
                    Err(e) => {
                        let mut d = d;
                        if let Dialog::PortalSetup { error, .. } = &mut d {
                            *error = Some(e);
                        }
                        self.dialog = Some(d);
                        return;
                    }
                };
                let (rows, first) = (n(rows).unwrap_or(1), n(first).unwrap_or(1));
                let sort = sort.clone();
                self.set_portal(
                    id,
                    (to, rows, first),
                    sort,
                    filter_on && tokens.is_some(),
                    tokens,
                    (flags, alt_row, active_row),
                );
            }
            Dialog::NewLayout {
                name,
                to,
                kind,
                report,
                ..
            } => {
                let name = name.trim().to_string();
                self.pending = Some(Then::Op(match (kind, report) {
                    (_, Some(a)) => LayoutOp::Report { name, def: a.def() },
                    (NewKind::Standard, None) => LayoutOp::New { name, to },
                    (kind, None) => LayoutOp::Wizard { name, to, kind },
                }));
            }
            Dialog::DeleteLayout => self.pending = Some(Then::Op(LayoutOp::Delete)),
        }
    }

    /// A field (and its label, to its left) over `rect`; inside a portal
    /// or tab panel when drawn there.
    pub fn insert_field(&mut self, doc: &Doc, rect: Bounds, to: u32, f: u32, label: bool) {
        self.checkpoint();
        self.sel = self
            .field_objects(doc, rect, to, f, label)
            .into_iter()
            .collect();
    }

    /// LAY-13 §2.2: *Insertion › Image…*: a picture object (kind 3, style
    /// 84) as large in points as the image in pixels, centred on the
    /// placement point, the image a new entry of the file's picture store
    /// `1F` (REC-08 streams, key `04` its MD5). `None` for a file whose
    /// pixel size is not known (PNG, JPEG and GIF are). ponytail: 🔸 a
    /// second insertion of the same image makes a second entry.
    pub fn insert_picture(&mut self, doc: &Doc, name: &str, data: Vec<u8>) -> Option<u64> {
        let (w, h) = fmstore::containers::image_info(&data)?.size;
        let pic = doc
            .db
            .pictures
            .keys()
            .chain(self.extra.pictures.keys())
            .max()
            .copied()
            .unwrap_or(0)
            + 1;
        self.extra
            .pictures
            .insert(pic, fmp12::containers::Stored::new(name, data));
        self.end_text_edit();
        self.checkpoint();
        let id = self.add(LayoutObject {
            kind: kind::GRAPHIC,
            style_raw: new_style(84),
            picture: Some(pic),
            bounds: self.centred(f64::from(w), f64::from(h)),
            ..Default::default()
        });
        self.place_inside(id);
        self.sel = BTreeSet::from([id]);
        Some(id)
    }

    /// LAY-09 v1.10 §2.1.1 (P18): *Insertion › Rubrique de fusion…* opens
    /// the *Rubrique* dialog, *Adjoindre le titre* greyed and unchecked.
    pub fn open_merge_field(&mut self) {
        self.end_text_edit();
        self.dialog = Some(Dialog::Field {
            rect: Bounds::default(),
            to: (self.layout.table_occurrence & 0xFFF) as u32,
            field: None,
            label: false,
            target: None,
            control: None,
            merge: true,
        });
    }

    /// LAY-09 v1.10 §2.1.1 (P15–P17): the merge field of `f` (occurrence
    /// `to`), stored with its prefix (§2.4: U+0001 U+0001 U+000E for the
    /// layout's occurrence, U+0002 written with another's name). While a
    /// text was being edited, at its insertion point (7.1 then follows the
    /// text: 8). Otherwise a new text object, 7.1 = 8, 23 high and as wide
    /// as `<<name>>`, centred on the placement point; the selection is not
    /// changed.
    pub fn insert_merge_field(&mut self, doc: &Doc, to: u32, f: u32) {
        let layout_to = (self.layout.table_occurrence & 0xFFF) as u32;
        let stored = format!(
            "<<{}>>",
            fmp12::layouts::merge_ref_text(to, f, to != layout_to)
        );
        let shown = doc.db.merge_names(&stored, layout_to);
        if self.insert_at_caret(doc, &shown, &stored, None) {
            return;
        }
        let id = self.insert_new_text(stored, fmstore::layouts::TEXT_PLACEHOLDERS);
        let b = self.centred(text_width(&shown), 23.0);
        if let Some(o) = self.object_mut(id) {
            o.bounds = b;
        }
    }

    /// LAY-09 v1.10 §2.1.1 (P17), v1.11 §2.1.2: `shown` at the insertion
    /// point of the text object last edited (the menu click ended the
    /// edit), stored back as `stored`; `calc` joins its layout
    /// calculations at its rank. The object widens to its text, a
    /// right-aligned one to the left; the edit ends. False when no text
    /// was being edited.
    // ponytail: the edit ends after the insertion.
    fn insert_at_caret(
        &mut self,
        doc: &Doc,
        shown: &str,
        stored: &str,
        calc: Option<Vec<u8>>,
    ) -> bool {
        let editing = self
            .caret
            .take()
            .filter(|c| self.object(c.0).is_some_and(|o| o.kind == kind::TEXT));
        let Some((id, at, n)) = editing else {
            return false;
        };
        if self.text_edit.as_ref().map(|t| t.0) != Some(id) {
            self.end_text_edit();
            self.start_text_edit(doc, id);
        }
        let mut rank = 0;
        if let Some((_, buf)) = &mut self.text_edit {
            let byte = |c: usize| buf.char_indices().nth(c).map_or(buf.len(), |x| x.0);
            let (a, b) = (byte(at), byte(at + n));
            rank = buf[..a].matches("<<ƒ").count();
            buf.replace_range(a..b, shown);
        }
        if shown != stored {
            self.text_refs.push((shown.to_string(), stored.to_string()));
        }
        if let Some(c) = calc
            && let Some(o) = self.object_mut(id)
        {
            o.text_calcs.insert(rank.min(o.text_calcs.len()), c);
        }
        let full = self
            .text_edit
            .as_ref()
            .map(|t| t.1.clone())
            .unwrap_or_default();
        self.end_text_edit();
        let theme = doc.db.themes.iter().find(|t| t.number == self.layout.theme);
        if let Some(o) = self.object_mut(id) {
            let w = text_width(&full);
            let right = look::resolve(theme, &ObjectStyle::parse(&o.style_raw)).align == 2;
            if w > o.bounds.right - o.bounds.left {
                if right {
                    o.bounds.left = o.bounds.right - w;
                } else {
                    o.bounds.right = o.bounds.left + w;
                }
            }
        }
        true
    }

    /// A box of `w` × `h` points centred on the point last clicked on the
    /// empty layout (LAY-13 §2.1). ponytail: 🔸 with no click yet, its
    /// top-left corner at (20, 20), where `insert_new_text` puts text.
    fn centred(&self, w: f64, h: f64) -> Bounds {
        let (x, y) = self.place.map_or((20.0 + w / 2.0, 20.0 + h / 2.0), |p| {
            (f64::from(p.x), f64::from(p.y))
        });
        Bounds {
            top: y - h / 2.0,
            left: x - w / 2.0,
            bottom: y + h / 2.0,
            right: x + w / 2.0,
        }
    }

    /// LAY-14 §2.1: *Insertion › Objet graphique › Rectangle*, *Rectangle
    /// arrondi*, *Ellipse* (kind 5, 6, 7): the shape at once, 100 × 50,
    /// centred on the point last clicked, selected; style 51, 52, 53 with
    /// only the rotation (a rounded rectangle's radius is its style's).
    /// v1.1 §2.7 (G17): *Ligne* (kind 4, style 50), a horizontal line
    /// 100 pt long centred on the last click.
    pub fn insert_shape(&mut self, k: u64) {
        self.end_text_edit();
        let (ty, h) = match k {
            kind::ROUND_RECT => (52, 50.0),
            kind::OVAL => (53, 50.0),
            kind::LINE => (50, 0.0),
            _ => (51, 50.0),
        };
        self.checkpoint();
        let id = self.add(LayoutObject {
            kind: k,
            style_raw: new_style(ty),
            bounds: self.centred(100.0, h),
            ..Default::default()
        });
        self.place_inside(id);
    }

    /// LAY-13 v1.1 §2.3, APP-09 v1.2 §2.6: the top-left corner of what
    /// *Insertion* makes with no click yet on the layout, right of the
    /// layout's width (seen at 1485 / 1602 / 1462 pt for a 1032 pt
    /// layout); a second insert lands on the same spot. ponytail: 🔸 the
    /// rule is not known; the observed corners, offset from the width.
    /// The visual fixtures: a click on the empty layout at `p`.
    #[cfg(test)]
    pub(crate) fn set_place(&mut self, p: Pos2) {
        self.place = Some(p);
    }

    fn no_click_corner(&self, tool: Tool) -> Option<(f64, f64)> {
        let (dx, y) = match tool {
            Tool::PopoverButton => (570.0, 379.0),
            Tool::ButtonBar => (430.0, 363.0),
            Tool::Field => (453.0, 369.0),
            _ => return None,
        };
        self.place.is_none().then_some((self.layout.width + dx, y))
    }

    /// LAY-13 §2.1: *Insertion › Rubrique/Contrôle* item `i` (the order
    /// of [`CONTROLS`]) opens the *Rubrique* dialog, *Adjoindre le titre*
    /// on; OK makes the field object at the placement point. v1.1 §2.3:
    /// with no click yet, right of the layout, without its label.
    pub fn open_insert_control(&mut self, i: usize) {
        self.end_text_edit();
        let (_, h) = INSERTED[i];
        let rect = match self.no_click_corner(Tool::Field) {
            Some((left, top)) => Bounds {
                top,
                left,
                bottom: top + h,
                right: left + 253.0,
            },
            None => self.centred(253.0, h),
        };
        self.dialog = Some(Dialog::Field {
            rect,
            to: (self.layout.table_occurrence & 0xFFF) as u32,
            field: None,
            label: self.place.is_some(),
            target: None,
            control: Some(i),
            merge: false,
        });
    }

    /// LAY-13 §2.1: the field object of *Rubrique/Contrôle* item `i` over
    /// `rect`, with its label if asked; one « Nouveau » step.
    pub fn insert_control(
        &mut self,
        doc: &Doc,
        rect: Bounds,
        to: u32,
        f: u32,
        label: bool,
        i: usize,
    ) {
        self.checkpoint();
        let name = doc
            .db
            .table_of(to)
            .and_then(|t| t.field(f))
            .map_or(String::new(), |x| x.name.clone());
        let mut ids = Vec::new();
        let mut label_key = None;
        if label {
            // Right edge 11 pt left of the field, top 6 pt below its top,
            // 22 high, as wide as the name (`n` 17, `t` 13 in FileMaker).
            // ponytail: Helvetica widths at 12 points + 10, within a
            // point of FileMaker's.
            let w = f64::from(print::chart::text_width(&name, 12.0, false).round()) + 10.0;
            let top = rect.top + 6.0;
            let id = self.add(LayoutObject {
                kind: kind::TEXT,
                bounds: Bounds {
                    top,
                    left: rect.left - 11.0 - w,
                    bottom: top + 22.0,
                    right: rect.left - 11.0,
                },
                style_raw: new_style(70),
                text: Some(name),
                text_flags: Some(0),
                ..Default::default()
            });
            ids.push(id);
            label_key = Some(id);
        }
        let (display, style, _) = CONTROLS[i];
        let (flags, _) = INSERTED[i];
        ids.push(self.add(LayoutObject {
            kind: kind::FIELD,
            bounds: rect,
            style_raw: new_style(style as u8),
            field: Some((0x104000 | to as u64, f as u64, 1)),
            repetitions: 1,
            format: Some(new_field_format(doc)),
            label_key,
            display,
            field_flags: flags,
            input_method: Some(0),
            keyboard: Some(1),
            ..Default::default()
        }));
        for id in &ids {
            self.place_inside(*id);
        }
        self.sel = ids.into_iter().collect();
    }

    /// Fields dragged from the Objects pane's Fields tab and dropped at
    /// `at` (layout coordinates): one under the other, each with its label
    /// to its left, as the Field tool makes them; one « Nouveau » step.
    pub(crate) fn drop_fields(&mut self, doc: &Doc, at: Pos2, d: &FieldDrag) {
        if d.fields.is_empty() {
            return;
        }
        self.end_text_edit();
        self.checkpoint();
        let (x, y) = self.snap_point(at.x.round() as f64, at.y.round() as f64);
        let mut sel = BTreeSet::new();
        for (i, f) in d.fields.iter().enumerate() {
            let top = y + 30.0 * i as f64;
            let rect = Bounds {
                top,
                left: x,
                bottom: top + 22.0,
                right: x + 200.0,
            };
            sel.extend(self.field_objects(doc, rect, d.to, *f, true));
        }
        self.sel = sel;
    }

    /// The objects of [`Designer::insert_field`]; their ids.
    fn field_objects(&mut self, doc: &Doc, rect: Bounds, to: u32, f: u32, label: bool) -> Vec<u64> {
        let mut ids = Vec::new();
        let mut label_key = None;
        if label {
            let name = doc
                .db
                .table_of(to)
                .and_then(|t| t.field(f))
                .map_or(String::new(), |x| x.name.clone());
            let w = 110.0;
            let lb = Bounds {
                top: rect.top,
                left: (rect.left - w - 6.0).max(0.0),
                bottom: rect.bottom,
                right: (rect.left - 6.0).max(w.min(rect.left)),
            };
            let id = self.add(LayoutObject {
                kind: kind::TEXT,
                bounds: lb,
                style_raw: new_style(70),
                text: Some(name),
                ..Default::default()
            });
            ids.push(id);
            label_key = Some(id);
        }
        // LAY-02 v1.8: the field's 51 is the label made with it.
        ids.push(self.add(LayoutObject {
            kind: kind::FIELD,
            bounds: rect,
            style_raw: new_style(61),
            field: Some((0x104000 | to as u64, f as u64, 1)),
            format: Some(new_field_format(doc)),
            label_key,
            // LAY-02 v1.13 §2.11: placed with the defaults, Tab only.
            field_flags: field_flags::FO_DEFAULT,
            ..Default::default()
        }));
        for id in &ids {
            self.place_inside(*id);
        }
        ids
    }

    /// A portal on `to` over `rect`, `rows` rows, with `fields` side by
    /// side in its first row.
    pub fn insert_portal(&mut self, doc: &Doc, rect: Bounds, to: u32, rows: u32, fields: &[u32]) {
        self.checkpoint();
        let pid = self.add(LayoutObject {
            kind: kind::PORTAL,
            bounds: rect.clone(),
            // Both row states on, as the spec's FileMaker portal (`{610, 1}`).
            style_raw: fmp12::layouts::portal_rows::set(&new_style(83), true, true),
            portal: Some((0x104000 | to as u64, rows.max(1), 1)),
            portal_flags: fmp12::layouts::portal_flags::NEW,
            ..Default::default()
        });
        let w = (rect.right - rect.left) / fields.len().max(1) as f64;
        let h = ((rect.bottom - rect.top) / rows.max(1) as f64).round();
        for (i, f) in fields.iter().enumerate() {
            let id = self.alloc_id();
            let x = (i as f64 * w).round();
            self.layout.objects.insert(
                0,
                LayoutObject {
                    id,
                    kind: kind::FIELD,
                    options: anchor::LEFT | anchor::TOP,
                    bounds: Bounds {
                        top: 0.0,
                        left: x,
                        bottom: h,
                        right: (x + w).round(),
                    },
                    style_raw: new_style(61),
                    field: Some((0x104000 | to as u64, *f as u64, 1)),
                    format: Some(new_field_format(doc)),
                    parent: Some(pid),
                    field_flags: field_flags::FO_DEFAULT,
                    ..Default::default()
                },
            );
        }
        self.sel = BTreeSet::from([pid]);
    }

    /// Portal Setup's OK: one « Formatage » step. The options (15.3) are
    /// `flags` with the sort and filter bits from the settings; a filter
    /// turned off keeps its calculation, as FileMaker does. The row states
    /// go to the style (LAY-02 §2.6).
    fn set_portal(
        &mut self,
        id: u64,
        (to, rows, first): (u32, u32, u32),
        sort: Vec<fmp12::graph::SortKey>,
        filter_on: bool,
        filter: Option<Vec<u8>>,
        (flags, alt_row, active_row): (u64, bool, bool),
    ) {
        use fmp12::layouts::portal_flags as pf;
        self.checkpoint_as(Action::Format);
        let Some(o) = self.object_mut(id) else { return };
        let mut flags = flags & !(pf::SORT | pf::FILTER);
        if !sort.is_empty() {
            flags |= pf::SORT;
        }
        if filter_on {
            flags |= pf::FILTER;
        }
        o.portal = Some((0x104000 | to as u64, rows.max(1), first.max(1)));
        o.portal_sort = sort;
        if filter.is_some() || !filter_on {
            o.portal_filter = filter.or(o.portal_filter.take());
        }
        o.portal_flags = flags;
        o.style_raw = fmp12::layouts::portal_rows::set(&o.style_raw, alt_row, active_row);
        self.settle();
    }

    /// The one portal selected (Format › Portal Setup…).
    fn portal_selected(&self) -> Option<u64> {
        self.sel
            .first()
            .filter(|id| {
                self.sel.len() == 1 && self.object(**id).is_some_and(|o| o.portal.is_some())
            })
            .copied()
    }

    pub fn can_portal_setup(&self) -> bool {
        self.portal_selected().is_some()
    }

    /// Specify Field, as a click with the field tool at `at` opens it.
    #[cfg(test)]
    pub(crate) fn open_specify_field(&mut self, at: Pos2) {
        self.tool = Tool::Field;
        self.create(at, at);
    }

    /// VIS-44: a new portal on occurrence `to`, its fields to add.
    #[cfg(test)]
    pub(crate) fn vis_portal_fields(&mut self, to: u32) {
        let rect = Bounds {
            top: 370.0,
            left: 138.0,
            bottom: 470.0,
            right: 458.0,
        };
        self.dialog = Some(Dialog::Portal {
            rect,
            to,
            rows: 3,
            fields: Vec::new(),
            adding: Some(None),
        });
    }

    pub fn open_portal_setup_selected(&mut self, doc: &Doc) {
        if let Some(id) = self.portal_selected() {
            self.open_portal_setup(id, doc);
        }
    }

    /// Portal Setup on portal `id`, filled from it.
    pub fn open_portal_setup(&mut self, id: u64, doc: &Doc) {
        use fmp12::layouts::portal_flags as pf;
        let Some(o) = self.object(id) else { return };
        let Some((to, rows, first)) = o.portal else {
            return;
        };
        let (alt_row, active_row) = fmp12::layouts::portal_rows::get(&o.style_raw);
        self.dialog = Some(Dialog::PortalSetup {
            id,
            to: (to & 0xFFF) as u32,
            rows: rows.to_string(),
            first: first.to_string(),
            sort: o.portal_sort.clone(),
            filter_on: o.portal_flags & pf::FILTER != 0,
            filter: o
                .portal_filter
                .as_ref()
                .map(|t| objects::calc_text(doc, t))
                .unwrap_or_default(),
            // 0: an unsaved portal from elsewhere, the prototype's options.
            flags: if o.portal_flags == 0 {
                pf::NEW
            } else {
                o.portal_flags
            },
            alt_row,
            active_row,
            error: None,
            sub: 0,
        });
    }

    /// A tab control over `rect` with one panel per name; the first is in
    /// front.
    pub fn insert_tab_control(&mut self, rect: Bounds, names: &[String]) {
        if names.is_empty() {
            return;
        }
        self.checkpoint();
        let tc = self.add(LayoutObject {
            kind: kind::TAB_CONTROL,
            bounds: rect.clone(),
            style_raw: new_style(81),
            ..Default::default()
        });
        let (w, h) = (rect.right - rect.left, rect.bottom - rect.top);
        let mut x = 0u32;
        let mut first = None;
        for n in names {
            let id = self.alloc_id();
            first.get_or_insert(id);
            let tw = (n.chars().count() as u32 * 8 + 32).max(60);
            // Panels follow their control in the list (behind it), in order.
            let at = self
                .layout
                .objects
                .iter()
                .position(|o| o.id == tc)
                .map_or(0, |p| p + 1 + (id - tc - 1) as usize);
            let at = at.min(self.layout.objects.len());
            self.layout.objects.insert(
                at,
                LayoutObject {
                    id,
                    kind: kind::TAB_PANEL,
                    options: anchor::ALL,
                    bounds: Bounds {
                        top: 0.0,
                        left: 0.0,
                        bottom: h,
                        right: w,
                    },
                    style_raw: new_style(82),
                    text: Some(n.clone()),
                    parent: Some(tc),
                    tab: Some((x, tw)),
                    ..Default::default()
                },
            );
            x += tw;
        }
        if let Some(o) = self.object_mut(tc) {
            o.active_child = first;
        }
        self.sel = BTreeSet::from([tc]);
    }

    #[cfg(test)]
    fn set_button(
        &mut self,
        rect: Bounds,
        edit: Option<u64>,
        label: &str,
        script: bool,
        target: u32,
    ) {
        let step_id = if script {
            fmp12::scripts::id::PERFORM_SCRIPT
        } else {
            fmp12::scripts::id::GO_TO_LAYOUT
        };
        let step = fmp12::scripts::targeted_step(step_id, target);
        let tokens = fmp12::save::text_literal_tokens(label);
        self.checkpoint();
        match edit.and_then(|id| self.layout.objects.iter_mut().find(|o| o.id == id)) {
            Some(o) => {
                if o.button.as_ref().map(|s| (s.id, &s.params)) != Some((step.id, &step.params)) {
                    o.button = Some(step);
                }
                o.label = Some(tokens);
                o.text = Some(label.to_string());
            }
            None => {
                let id = self.add(LayoutObject {
                    kind: kind::BUTTON,
                    bounds: rect,
                    style_raw: new_style(80),
                    label: Some(tokens),
                    // FileMaker keeps the label text in the node too (key 1).
                    text: Some(label.to_string()),
                    button: Some(step),
                    ..Default::default()
                });
                self.place_inside(id);
            }
        }
    }
}

/// Grows (or shrinks, `dy` < 0) part `i`; the parts and the top-level
/// objects below follow.
fn resize_part(l: &mut Layout, i: usize, dy: f64) {
    let Some(p0) = l.parts.get(i) else { return };
    let old_bottom = p0.top + p0.height;
    let dy = dy.max(1.0 - p0.height);
    l.parts[i].height += dy;
    for (j, part) in l.parts.iter_mut().enumerate() {
        if j != i && part.top >= old_bottom - 0.5 {
            part.top += dy;
        }
    }
    for o in l.objects.iter_mut().filter(|o| o.parent.is_none()) {
        if o.bounds.top >= old_bottom - 0.5 {
            shift(&mut o.bounds, 0.0, dy);
        }
    }
}

/// Occurrences related to `to` (either side of a relationship), for
/// portals; all others when there is none.
fn related(doc: &Doc, to: u32) -> Vec<(u32, String)> {
    let ids: BTreeSet<u32> = doc
        .db
        .relationships
        .iter()
        .filter_map(|r| match (r.left == to, r.right == to) {
            (true, _) => Some(r.right),
            (_, true) => Some(r.left),
            _ => None,
        })
        .collect();
    doc.db
        .occurrences
        .iter()
        .filter(|o| o.id != to && (ids.is_empty() || ids.contains(&o.id)))
        .map(|o| (o.id, o.name.clone()))
        .collect()
}

/// Paints one object as Layout mode shows it: theme look, field names in
/// fields, labels on buttons, static text verbatim.
#[allow(clippy::too_many_arguments)]
fn paint_object(
    painter: &egui::Painter,
    doc: &Doc,
    pictures: &crate::svg::Pictures<'_>,
    l: &Layout,
    o: &LayoutObject,
    lk: &Look,
    r: Rect,
    table: u32,
    layout_to: u32,
) {
    if objects::paint(painter, doc, pictures, l, o, lk, r, table, layout_to) {
        return;
    }
    let thin = Stroke::new(0.5, Color32::from_gray(150));
    match o.kind {
        // Line: from the top-left to the bottom-right corner.
        kind::LINE => {
            let (w, c) = lk.borders[0];
            let s = if w > 0.0 {
                Stroke::new(w, c)
            } else {
                Stroke::new(1.0, Color32::from_gray(60))
            };
            painter.line_segment([r.left_top(), r.right_bottom()], s);
            return;
        }
        kind::OVAL => {
            let (c, rad) = (r.center(), r.size() / 2.0);
            if let Some(bg) = lk.background {
                painter.add(egui::Shape::ellipse_filled(c, rad, bg));
            }
            let (w, col) = lk.borders[0];
            let s = if w > 0.0 { Stroke::new(w, col) } else { thin };
            painter.add(egui::Shape::ellipse_stroke(c, rad, s));
            return;
        }
        _ => lk.paint_box(painter, r),
    }
    let boxed = lk.background.is_some() || lk.borders.iter().any(|b| b.0 > 0.0);
    match o.kind {
        kind::FIELD => {
            if !boxed {
                painter.rect_stroke(r, 0.0, thin, StrokeKind::Inside);
            }
            // LAY-08 v1.2 §2.7: a checkbox or radio set shows its value
            // list's items in Layout mode too.
            if let (3 | 4, Some(vl)) = (o.display, o.value_list) {
                let values = doc.db.value_list_values(vl);
                if !values.is_empty() {
                    crate::controls::paint_set(painter, lk, r, o.display, &values, "");
                    return;
                }
            }
            let name = o
                .field
                .and_then(|(to, f, _)| {
                    let to = (to & 0xFFF) as u32;
                    let n = doc.db.table_of(to)?.field(f as u32)?.name.clone();
                    Some(if to == layout_to { n } else { format!("::{n}") })
                })
                .unwrap_or_else(|| "<?>".into());
            lk.paint_text(painter, r, &name);
            // The field's baseline, dotted (FileMaker's Layout mode).
            let c = lk.content_rect(r);
            let y = (c.center().y + lk.font_size * 0.42).round() + 0.5;
            painter.extend(egui::Shape::dotted_line(
                &[egui::pos2(c.left(), y), egui::pos2(c.right(), y)],
                crate::chrome::rgb(0x282828),
                2.0,
                0.5,
            ));
            // Control styles: an arrow for lists and menus, a box for
            // checkboxes, a circle for radio buttons, a calendar mark.
            let c = lk.content_rect(r);
            let mark = Stroke::new(1.0, Color32::from_gray(90));
            match o.display {
                1 | 2 => {
                    let x = c.right() - 6.0;
                    let y = c.center().y;
                    painter.add(egui::Shape::convex_polygon(
                        vec![
                            egui::pos2(x - 4.0, y - 2.0),
                            egui::pos2(x + 4.0, y - 2.0),
                            egui::pos2(x, y + 3.0),
                        ],
                        Color32::from_gray(90),
                        Stroke::NONE,
                    ));
                }
                3 => {
                    let b = Rect::from_min_size(
                        c.left_center() - Vec2::new(0.0, 5.0),
                        Vec2::splat(10.0),
                    );
                    painter.rect_stroke(b, 1.0, mark, StrokeKind::Inside);
                }
                4 => {
                    painter.circle_stroke(c.left_center() + Vec2::new(5.0, 0.0), 5.0, mark);
                }
                6 => {
                    let b = Rect::from_center_size(
                        egui::pos2(c.right() - 7.0, c.center().y),
                        Vec2::splat(10.0),
                    );
                    painter.rect_stroke(b, 1.0, mark, StrokeKind::Inside);
                    painter.hline(b.x_range(), b.top() + 3.0, mark);
                }
                _ => {}
            }
        }
        // Merge fields by name, as FileMaker's Layout mode shows them.
        kind::TEXT => lk.paint_styled(painter, r, o, |s| doc.db.merge_names(s, layout_to)),
        kind::GRAPHIC => {
            if let Some(p) = o
                .picture
                .and_then(|id| pictures.iter().find_map(|m| m.get(&id)))
            {
                crate::display::image(painter, o, r, p.data());
            }
        }
        kind::RECT if !boxed => {
            painter.rect_stroke(r, 0.0, thin, StrokeKind::Inside);
        }
        kind::BUTTON => {
            let text = match (&o.label, &o.text) {
                (Some(t), _) => doc.db.eval_tokens(t, table, layout_to, None).to_text(),
                (None, Some(t)) => t.clone(),
                _ => String::new(),
            };
            let ctx = painter.ctx().clone();
            crate::svg::paint_button(&ctx, painter, lk, o, pictures, r, 1.0, &text);
            if !boxed {
                painter.rect_stroke(r, 4.0, thin, StrokeKind::Inside);
            }
        }
        // Portal: rows; tab control: tabs.
        // FileMaker's look (VIS-02 §5): the first row holds the fields,
        // the others are grey with « Occurrence [first..rows+] »; the
        // scroll column at the right.
        kind::PORTAL => {
            let (to, rows, first) = o.portal.unwrap_or((0, 1, 1));
            let rows = rows.max(1);
            let bw = lk.borders[0].0;
            let right = crate::chrome::portal_bar(painter, o, r, bw);
            let h = (r.height() - 2.0 * bw) / rows as f32;
            if rows > 1 {
                let grey = Rect::from_x_y_ranges(
                    (r.left() + bw)..=right,
                    (r.top() + bw + h)..=(r.bottom() - bw),
                );
                painter.rect_filled(grey, 0.0, crate::chrome::rgb(0xDCDCDC));
            }
            let name = doc
                .db
                .occurrences
                .iter()
                .find(|x| x.id == (to & 0xFFF) as u32)
                .map_or("", |x| x.name.as_str());
            painter.text(
                egui::pos2(r.left() + bw + 4.0, r.bottom() - bw - 3.0),
                egui::Align2::LEFT_BOTTOM,
                format!("{name} [{first}..{rows}+]"),
                egui::FontId::proportional(11.0),
                crate::chrome::rgb(0x282828),
            );
            if !boxed {
                painter.rect_stroke(r, 0.0, thin, StrokeKind::Inside);
            }
        }
        kind::TAB_CONTROL => {
            let front = front_panel(l, o);
            let mut panels: Vec<&LayoutObject> = l
                .objects
                .iter()
                .filter(|p| p.parent == Some(o.id))
                .collect();
            panels.sort_by_key(|p| p.id);
            let mut x = r.left();
            for p in panels {
                let label = p.text.clone().unwrap_or_default();
                let w = (label.chars().count() as f32 * 8.0 + 32.0).max(60.0);
                let tab = Rect::from_min_size(egui::pos2(x, r.top()), Vec2::new(w, 26.0));
                let on = front == Some(p.id);
                painter.rect_filled(tab, 0.0, Color32::from_gray(if on { 255 } else { 232 }));
                painter.rect_stroke(tab, 0.0, thin, StrokeKind::Inside);
                painter.text(
                    tab.center(),
                    egui::Align2::CENTER_CENTER,
                    &label,
                    lk.font(),
                    Color32::from_gray(40),
                );
                x += w;
            }
            if !boxed {
                painter.rect_stroke(r, 0.0, thin, StrokeKind::Inside);
            }
        }
        _ if !boxed => {
            painter.rect_stroke(r, 0.0, thin, StrokeKind::Inside);
        }
        _ => {}
    }
}

/// A device's picture (VIS-45) in its button `r`: BaseCraft's own simple
/// drawing of a screen (0), a tablet and a phone (1) or a printer (2).
fn device_picture(p: &egui::Painter, r: Rect, i: usize) {
    let ink = Stroke::new(2.0, crate::chrome::rgb(0x5A6470));
    let c = egui::pos2(r.center().x, r.top() + 62.0);
    let rect =
        |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(c + Vec2::new(x, y), Vec2::new(w, h));
    match i {
        0 => {
            p.rect_stroke(rect(-42.0, -36.0, 84.0, 56.0), 3.0, ink, StrokeKind::Inside);
            p.line_segment([c + Vec2::new(0.0, 20.0), c + Vec2::new(0.0, 32.0)], ink);
            p.line_segment([c + Vec2::new(-18.0, 33.0), c + Vec2::new(18.0, 33.0)], ink);
        }
        1 => {
            p.rect_stroke(rect(-40.0, -38.0, 56.0, 74.0), 5.0, ink, StrokeKind::Inside);
            p.rect_stroke(rect(22.0, -10.0, 22.0, 46.0), 4.0, ink, StrokeKind::Inside);
        }
        _ => {
            p.rect_stroke(rect(-26.0, -40.0, 52.0, 24.0), 1.0, ink, StrokeKind::Inside);
            p.rect_stroke(rect(-42.0, -16.0, 84.0, 34.0), 4.0, ink, StrokeKind::Inside);
            p.rect_stroke(rect(-26.0, 10.0, 52.0, 26.0), 1.0, ink, StrokeKind::Inside);
        }
    }
}

/// New Layout/Report's label or envelope options (LAY-11 §2.1):
/// *Etiquettes* (J8159 or *Autre*) or *Enveloppes*, with the merge text
/// the wizard places; the type is picked in the device's row (LAY-12).
fn new_kind(ui: &mut egui::Ui, kind: &mut NewKind, fields: &[(u32, String)]) {
    use fmstore::labels::LabelFormat;
    let content = match kind {
        NewKind::Standard => return,
        NewKind::Labels { format, content } => {
            let mut other = format.reference.is_none();
            ui.horizontal(|ui| {
                ui.label(tr("Label layout"));
                ui.radio_value(&mut other, false, "J8159");
                ui.radio_value(&mut other, true, tr("Other label size"));
            });
            if other && format.reference.is_some() {
                let j = LabelFormat::J8159;
                *format = LabelFormat::custom(j.per_row, j.width, j.height, j.margins);
            } else if !other {
                *format = LabelFormat::J8159;
            }
            if other {
                egui::Grid::new("nl_label_size").show(ui, |ui| {
                    ui.label(tr("Labels across the page"));
                    ui.add(egui::DragValue::new(&mut format.per_row).range(1..=20));
                    ui.end_row();
                    ui.label(tr("Width (cm)"));
                    ui.add(
                        egui::DragValue::new(&mut format.width)
                            .range(0.5..=30.0)
                            .speed(0.01),
                    );
                    ui.end_row();
                    ui.label(tr("Height (cm)"));
                    ui.add(
                        egui::DragValue::new(&mut format.height)
                            .range(0.5..=30.0)
                            .speed(0.01),
                    );
                    ui.end_row();
                });
                let mut fixed = format.margins.is_some();
                if ui.checkbox(&mut fixed, tr("Fixed page margins")).changed() {
                    format.margins = fixed.then_some(fmstore::labels::Margins::all(0.42));
                }
            }
            content
        }
        NewKind::Envelopes { content } => content,
    };
    ui.label(tr("Contents"));
    ui.add(
        egui::TextEdit::multiline(content)
            .desired_rows(4)
            .id_salt("nl_content"),
    );
    egui::ComboBox::from_id_salt("nl_add_field")
        .selected_text(tr("Add Field"))
        .show_ui(ui, |ui| {
            for (_, n) in fields {
                if ui.selectable_label(false, n).clicked() {
                    if !content.is_empty() && !content.ends_with('\n') {
                        content.push('\n');
                    }
                    content.push_str(&format!("<<{n}>>"));
                }
            }
        });
}

/// Layouts of `doc.db` that have a table occurrence (folders excluded).
pub fn reload_layouts(d: &mut Doc) {
    d.layouts =
        d.db.layouts
            .iter()
            .filter(|l| l.is_layout())
            .cloned()
            .collect();
}

/// Writes the document's layouts (and their pictures and print setups)
/// into `d.file`, before a schema edit on the layout catalog.
pub fn write_layouts(d: &mut Doc) -> Result<(), String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    let bytes = fmp12::save::save_layouts_with_icons(&d.file, &d.db.layouts, &d.db.pictures)
        .map_err(|x| e(&x))?;
    // Graphics' pictures and their use counts go with the layouts.
    let written = fmp12::File::from_bytes(bytes).map_err(|x| e(&x))?;
    let bytes = fmp12::containers::save_layout_pictures(&written, &d.file, &d.db.pictures)
        .map_err(|x| e(&x))?;
    let bytes = crate::layout_setup::write_print_setups(bytes, &d.file, d);
    d.file = d.file.replaced(bytes).map_err(|x| e(&x))?;
    Ok(())
}

/// Runs a Layouts menu command on the file: the document's layouts are
/// written first, then the layout is added, duplicated or deleted
/// (`fmp12::schema_edit`). Returns the index (in `Doc::layouts`) of the
/// layout to show.
pub fn run_layout_op(d: &mut Doc, current: usize, op: &LayoutOp) -> Result<usize, String> {
    let e = |e: &dyn std::fmt::Display| e.to_string();
    write_layouts(d)?;
    let cur = d.layouts.get(current).cloned().ok_or("no layout")?;
    let name = |base: &str, d: &Doc| {
        std::iter::once(base.to_string())
            .chain((2..).map(|n| format!("{base} {n}")))
            .find(|n| d.db.layouts.iter().all(|l| &l.name != n))
            .unwrap_or_default()
    };
    let target = match op {
        LayoutOp::New { name: n, to } => {
            let n = name(n, d);
            let id =
                d.db.edit_schema(&mut d.file, |ed| ed.new_layout(*to, &n))
                    .map_err(|x| e(&x))?;
            // LAY-04: a new layout gets BaseCraft's own theme.
            themes::theme_new_layout(d, id)?;
            Some(id)
        }
        LayoutOp::Wizard { name: n, to, kind } => {
            use fmstore::labels::{create_envelope_layout, create_label_layout};
            let n = name(n, d);
            // The occurrence as a layout stores it (`02` field 2).
            let occ =
                d.db.layouts
                    .iter()
                    .find(|l| (l.table_occurrence & 0xFFF) as u32 == *to)
                    .map_or(0x104000 | *to, |l| l.table_occurrence as u32);
            let (user, account) = crate::author_names(d);
            let who = fmstore::tables::Author {
                user: &user,
                account: &account,
            };
            let st = fmstore::update::Layout::default();
            let mut b = d.file.bytes().to_vec();
            // LAY-09 v1.6 §2.5: merge fields typed by name are stored by
            // identifier, as typed text is; a stored name form stays literal.
            let stored = |c: &str| d.db.merge_stored(c, *to);
            let made = match kind {
                NewKind::Labels { format, content } => {
                    let c = stored(content);
                    create_label_layout(&mut b, &n, occ, format, &c, true, None, who, st)
                }
                NewKind::Envelopes { content } => {
                    let c = stored(content);
                    create_envelope_layout(&mut b, &n, occ, &c, true, None, who, st)
                }
                NewKind::Standard => {
                    return run_layout_op(d, current, &LayoutOp::New { name: n, to: *to });
                }
            }
            .map_err(|x| format!("{x:?}"))?;
            d.db.reload_schema(&mut d.file, b).map_err(|x| e(&x))?;
            Some(made.id)
        }
        LayoutOp::Report { name: n, def } => {
            let n = name(n, d);
            let id =
                d.db.edit_schema(&mut d.file, |ed| ed.new_layout(def.to, &n))
                    .map_err(|x| e(&x))?;
            themes::theme_new_layout(d, id)?;
            report::create(d, id, def)?;
            Some(id)
        }
        LayoutOp::Duplicate => {
            let n = name(&format!("{} {}", cur.name, tr("Copy")), d);
            let id =
                d.db.edit_schema(&mut d.file, |ed| ed.duplicate_layout(cur.id, &n))
                    .map_err(|x| e(&x))?;
            Some(id)
        }
        LayoutOp::Delete => {
            if d.layouts.len() <= 1 {
                return Err(tr("A file needs at least one layout.").into());
            }
            d.db.edit_schema(&mut d.file, |ed| ed.delete_layout(cur.id))
                .map_err(|x| e(&x))?;
            None
        }
    };
    reload_layouts(d);
    Ok(match target {
        Some(id) => d.layouts.iter().position(|l| l.id == id).unwrap_or(0),
        None => current.min(d.layouts.len().saturating_sub(1)),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A FileMaker starter template from a local install, if any.
    pub(crate) fn template(name: &str) -> Option<Doc> {
        let p = std::path::PathBuf::from(format!(
            r"C:\Program Files\FileMaker\FileMaker Pro\DynamicTemplates\{name}\en.fmp12"
        ));
        let file = fmp12::File::open(p).ok()?;
        let db = engine::Database::load(&file).ok()?;
        let layouts = db
            .layouts
            .iter()
            .filter(|l| l.is_layout())
            .cloned()
            .collect();
        Some(Doc {
            name: name.into(),
            db,
            layouts,
            file,
            path: None,
            triggers: Default::default(),
            related_cache: Default::default(),
            page_setup: Default::default(),
        })
    }

    fn doc() -> Option<Doc> {
        template("Contacts")
    }

    fn bounds(ds: &Designer, id: u64) -> (f64, f64, f64, f64) {
        let b = &ds.object(id).unwrap().bounds;
        (b.top, b.left, b.bottom, b.right)
    }

    fn designer(d: &Doc, name: &str) -> Designer {
        let i = d.layouts.iter().position(|l| l.name == name).unwrap();
        Designer::new(d, i)
    }

    /// Saves the document's layouts and reads them back.
    fn saved(d: &Doc) -> (fmp12::File, Vec<Layout>) {
        let bytes = fmp12::save::save_layouts(&d.file, &d.db.layouts).unwrap();
        let f = fmp12::File::from_bytes(bytes).unwrap();
        let back = fmp12::layouts::layouts(&f).unwrap();
        (f, back)
    }

    #[test]
    fn edit_with_the_mouse_and_save() {
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        // Field 9 (Last Name) spans (112, 366)–(156, 632): click and drag it.
        let p = egui::pos2(400.0, 130.0);
        ds.press(p, false, false, false, None);
        assert_eq!(ds.sel, BTreeSet::from([9]));
        ds.drag_to(p + Vec2::new(10.0, 20.0));
        ds.release();
        assert_eq!(bounds(&ds, 9), (132.0, 376.0, 176.0, 642.0));
        // Arrow keys: Shift moves by 10.
        ds.nudge(10.0, 0.0);
        assert_eq!(bounds(&ds, 9).1, 386.0);
        // APP-04: the drag and the arrow move are one « Déplacer » step.
        ds.undo();
        assert_eq!(bounds(&ds, 9), (112.0, 366.0, 156.0, 632.0));
        ds.redo();
        assert_eq!(bounds(&ds, 9), (132.0, 386.0, 176.0, 652.0));
        ds.nudge(-10.0, 0.0);
        assert_eq!(bounds(&ds, 9).1, 376.0);
        // Resize from the bottom-right handle.
        let br = egui::pos2(642.0, 176.0);
        ds.press(br, false, false, false, None);
        ds.drag_to(br + Vec2::new(-42.0, 4.0));
        ds.release();
        assert_eq!(bounds(&ds, 9), (132.0, 376.0, 180.0, 600.0));
        // APP-04 §2.3.1: a handle resize is « Redimensionner » (🔸).
        assert_eq!(ds.undo_steps(), (Some(Action::Resize), None));
        ds.undo();
        assert_eq!(bounds(&ds, 9), (132.0, 376.0, 176.0, 642.0));
        ds.redo();
        assert_eq!(bounds(&ds, 9), (132.0, 376.0, 180.0, 600.0));
        // Shift-click adds field 8, marquee selects fields 10 and 12.
        ds.press(egui::pos2(700.0, 120.0), true, false, false, None);
        ds.release();
        assert_eq!(ds.sel, BTreeSet::from([8, 9]));
        ds.press(egui::pos2(5.0, 108.0), false, false, false, None);
        ds.drag_to(egui::pos2(365.0, 160.0));
        ds.release();
        assert!(ds.sel.contains(&10) && ds.sel.contains(&12) && !ds.sel.contains(&9));
        // Body (104–164) grows by 20 from its boundary in the part gutter.
        ds.sel.clear();
        ds.press(egui::pos2(-10.0, 164.0), false, false, true, None);
        ds.drag_to(egui::pos2(-10.0, 184.0));
        ds.release();
        let body = ds.layout.parts.iter().find(|p| p.kind == 4).unwrap();
        assert_eq!(body.height, 80.0);
        // A part-height drag is « Redimensionner » (APP-04 v1.2 U16).
        assert_eq!(ds.undo_steps(), (Some(Action::Resize), None));
        ds.undo();
        let body = ds.layout.parts.iter().find(|p| p.kind == 4).unwrap();
        assert_eq!(body.height, 60.0);
        ds.redo();
        // A rectangle drawn with the tool, deleted, then restored by undo.
        ds.tool = Tool::Rect;
        ds.press(egui::pos2(700.0, 50.0), false, false, false, None);
        ds.drag_to(egui::pos2(760.0, 70.0));
        ds.release();
        let r = *ds.sel.iter().next().unwrap();
        assert_eq!(ds.object(r).unwrap().kind, 5);
        assert_eq!(bounds(&ds, r), (50.0, 700.0, 70.0, 760.0));
        ds.delete_selection();
        assert!(ds.object(r).is_none());
        ds.undo();
        assert!(ds.object(r).is_some());
        // Save into the document, then to the file, and read it back.
        assert!(ds.changed());
        ds.apply(&mut d);
        assert!(!ds.changed());
        let (_, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Contact List").unwrap();
        let o9 = l.objects.iter().find(|o| o.id == 9).unwrap();
        assert_eq!(o9.bounds, ds.object(9).unwrap().bounds);
        assert_eq!(
            l.parts.iter().map(|p| p.height).collect::<Vec<_>>(),
            ds.layout.parts.iter().map(|p| p.height).collect::<Vec<_>>()
        );
        assert_eq!(l.objects.iter().find(|o| o.id == r).unwrap().kind, 5);
    }

    #[test]
    fn arrange_commands() {
        let Some(d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        // Fields 10 (96–362), 9 (366–632), 8 (636–976) on one row.
        ds.sel = BTreeSet::from([8, 9, 10]);
        ds.nudge(0.0, 0.0);
        ds.move_by(9, 0.0, 7.0);
        ds.align(Align::Top);
        assert_eq!(bounds(&ds, 9).0, 112.0);
        // APP-04 §2.3.1: each Arrange command is one named step.
        let named = |ds: &mut Designer| ds.undo_steps().0;
        assert_eq!(named(&mut ds), Some(Action::Align));
        ds.align(Align::Left);
        assert!([8, 9, 10].iter().all(|i| bounds(&ds, *i).1 == 96.0));
        ds.undo();
        ds.move_by(9, 50.0, 0.0);
        ds.distribute(true);
        // Gaps between 10, 9 and 8 are equal again (first and last stay).
        let (a, b, c) = (bounds(&ds, 10), bounds(&ds, 9), bounds(&ds, 8));
        assert_eq!((b.1 - a.3).round(), (c.1 - b.3).round());
        ds.resize_to(true, true, false);
        let w = |i| {
            let b = bounds(&ds, i);
            b.3 - b.1
        };
        assert_eq!(w(10), 340.0);
        assert_eq!(w(9), 340.0);
        assert_eq!(named(&mut ds), Some(Action::Resize));
        // Z-order: send 8 to the back, bring it to the front.
        ds.sel = BTreeSet::from([8]);
        ds.arrange_z(false, true);
        assert_eq!(ds.layout.objects.last().unwrap().id, 8);
        assert_eq!(named(&mut ds), Some(Action::Arrange));
        ds.arrange_z(true, true);
        assert_eq!(ds.layout.objects[0].id, 8);
        // Group then ungroup: members keep their place.
        ds.sel = BTreeSet::from([9, 10]);
        let before = (ds.layout.absolute(ds.object(9).unwrap()), bounds(&ds, 10));
        ds.group();
        let g = *ds.sel.iter().next().unwrap();
        assert_eq!(ds.object(g).unwrap().kind, kind::GROUP);
        assert_eq!(named(&mut ds), Some(Action::Group));
        assert_eq!(ds.object(9).unwrap().parent, Some(g));
        assert_eq!(ds.layout.absolute(ds.object(9).unwrap()), before.0);
        // A click on a member selects the group (LAY-14 §2.3: a second
        // click, the group already selected, picks the member).
        ds.sel.clear();
        ds.press(egui::pos2(400.0, 130.0), false, false, false, None);
        ds.release();
        assert_eq!(ds.sel, BTreeSet::from([g]));
        ds.ungroup();
        assert!(ds.object(g).is_none());
        assert_eq!(named(&mut ds), Some(Action::Group));
        assert_eq!(bounds(&ds, 10), before.1);
        // Lock: a locked object neither moves nor goes away.
        ds.sel = BTreeSet::from([10]);
        ds.set_locked(true);
        assert_eq!(named(&mut ds), Some(Action::Lock));
        ds.nudge(5.0, 0.0);
        ds.delete_selection();
        assert_eq!(bounds(&ds, 10), before.1);
    }

    /// LAY-06 v1.8 V31: Arrange › Rotate is greyed for a portal, a tab
    /// control, a web viewer and a chart (kind 13), active for a text;
    /// posted anyway it changes nothing.
    #[test]
    fn rotation_greyed_for_portal_tab_web_viewer_chart() {
        let Some(d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        let at = Bounds {
            top: 400.0,
            left: 300.0,
            bottom: 600.0,
            right: 700.0,
        };
        for (k, ok) in [(9, false), (11, false), (13, false), (2, true)] {
            let o = LayoutObject {
                kind: k,
                bounds: at.clone(),
                ..Default::default()
            };
            ds.paste_objects(vec![o], 0.0);
            assert_eq!(ds.can_rotate(), ok, "kind {k}");
            let id = *ds.sel.iter().next().unwrap();
            let before = ds.object(id).unwrap().bounds.clone();
            ds.rotate();
            let o = ds.object(id).unwrap();
            let turned = fmstore::themes::style_rotation(&o.style_raw) != 0 || o.bounds != before;
            assert_eq!(turned, ok, "kind {k}");
        }
    }

    /// LAY-06 v1.9 V33: with a text, a field and a portal selected, Arrange
    /// › Rotate is active; each text and field turns about its own centre,
    /// the portal is left unchanged.
    #[test]
    fn rotation_of_a_mixed_selection() {
        let Some(d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        let b = |top: f64, left: f64, w: f64, h: f64| Bounds {
            top,
            left,
            bottom: top + h,
            right: left + w,
        };
        let objs = vec![
            LayoutObject {
                kind: kind::TEXT,
                bounds: b(629.0, 331.0, 39.0, 22.0),
                ..Default::default()
            },
            LayoutObject {
                kind: kind::FIELD,
                bounds: b(700.0, 100.0, 160.0, 24.0),
                ..Default::default()
            },
            LayoutObject {
                kind: kind::PORTAL,
                bounds: b(955.0, 617.0, 122.0, 140.0),
                ..Default::default()
            },
        ];
        let mut ids = Vec::new();
        for o in objs {
            ds.paste_objects(vec![o], 0.0);
            ids.extend(ds.sel.iter().copied());
        }
        ds.sel = ids.iter().copied().collect();
        assert_eq!(ds.sel.len(), 3);
        assert!(ds.can_rotate());
        let before: Vec<Bounds> = ids
            .iter()
            .map(|i| ds.object(*i).unwrap().bounds.clone())
            .collect();
        ds.rotate();
        let rot = |ds: &Designer, i: u64| {
            fmstore::themes::style_rotation(&ds.object(i).unwrap().style_raw)
        };
        for (i, was) in ids.iter().zip(&before) {
            let o = ds.object(*i).unwrap();
            if o.kind == kind::PORTAL {
                assert_eq!((rot(&ds, *i), &o.bounds), (0, was));
            } else {
                assert_eq!(rot(&ds, *i), 2700, "kind {}", o.kind);
                let c = |b: &Bounds| ((b.top + b.bottom) / 2.0, (b.left + b.right) / 2.0);
                assert!((c(&o.bounds).0 - c(was).0).abs() <= 0.5, "own centre");
            }
            if o.kind == kind::TEXT {
                let ob = &o.bounds;
                assert_eq!(
                    (ob.top, ob.left, ob.bottom, ob.right),
                    (621.0, 340.0, 660.0, 362.0)
                );
            }
        }
    }

    /// LAY-06 v1.7 / LAY-02 v1.8: Arrange › Rotate (V26), the label link
    /// of a field placed with its label, its fate on paste (V23), and the
    /// selection stored at saving (V24).
    #[test]
    fn rotation_label_link_and_selection_at_save() {
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        ds.sel = BTreeSet::from([9]);
        let (t, l, b, r) = bounds(&ds, 9);
        ds.rotate();
        let rot = |ds: &Designer| fmstore::themes::style_rotation(&ds.object(9).unwrap().style_raw);
        assert_eq!(rot(&ds), 2700);
        assert_eq!(ds.undo_steps().0, Some(Action::Format));
        let (t2, l2, b2, r2) = bounds(&ds, 9);
        assert_eq!((b2 - t2, r2 - l2), (r - l, b - t));
        assert_eq!(((t2 + b2) / 2.0).round(), ((t + b) / 2.0).round());
        for _ in 0..3 {
            ds.rotate();
        }
        assert_eq!(rot(&ds), 0);
        let (t4, l4, b4, r4) = bounds(&ds, 9);
        assert_eq!((b4 - t4, r4 - l4), (b - t, r - l));
        // Insert Field with « Create label »: 51 = the label.
        let to = (ds.layout.table_occurrence & 0xFFF) as u32;
        let f = ds.object(9).unwrap().field.unwrap().1 as u32;
        let at = Bounds {
            top: 400.0,
            left: 300.0,
            bottom: 420.0,
            right: 500.0,
        };
        ds.insert_field(&d, at, to, f, true);
        let made: Vec<&LayoutObject> = ds
            .layout
            .objects
            .iter()
            .filter(|o| ds.sel.contains(&o.id))
            .collect();
        let label = made.iter().find(|o| o.kind == kind::TEXT).unwrap().id;
        let field = made.iter().find(|o| o.kind == kind::FIELD).unwrap().id;
        assert_eq!(ds.object(field).unwrap().label_key, Some(label));
        // V23: pasted with its label, the link follows; alone, it goes.
        ds.copy();
        ds.paste();
        let pasted = |ds: &Designer, k| {
            ds.layout
                .objects
                .iter()
                .find(|o| ds.sel.contains(&o.id) && o.kind == k)
                .cloned()
        };
        let (pl, pf) = (
            pasted(&ds, kind::TEXT).unwrap(),
            pasted(&ds, kind::FIELD).unwrap(),
        );
        assert_eq!(pf.label_key, Some(pl.id));
        ds.sel = BTreeSet::from([field]);
        ds.copy();
        ds.paste();
        assert_eq!(pasted(&ds, kind::FIELD).unwrap().label_key, None);
        // V24: saved with field selected, it alone has 00400000.
        ds.sel = BTreeSet::from([field]);
        ds.apply(&mut d);
        let (_, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Contact List").unwrap();
        let marked: Vec<u64> = l
            .objects
            .iter()
            .filter(|o| o.options & fmstore::layouts::SELECTED_AT_SAVE != 0)
            .map(|o| o.id)
            .collect();
        assert_eq!(marked, [field]);
        let saved_field = l.objects.iter().find(|o| o.id == field).unwrap();
        assert_eq!(saved_field.label_key, Some(label));
    }

    #[test]
    fn clipboard_and_duplicate() {
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        ds.sel = BTreeSet::from([9]);
        ds.duplicate();
        let dup = *ds.sel.iter().next().unwrap();
        assert_ne!(dup, 9);
        assert_eq!(bounds(&ds, dup), (122.0, 376.0, 166.0, 642.0));
        assert_eq!(ds.object(dup).unwrap().field, ds.object(9).unwrap().field);
        // Copy on one layout, paste on another: same place.
        ds.sel = BTreeSet::from([3]);
        ds.copy();
        let mut other = designer(&d, "Contact Details");
        let n = other.layout.objects.len();
        other.paste();
        assert_eq!(other.layout.objects.len(), n + 1);
        let p = other.layout.objects[0].clone();
        assert_eq!(p.text.as_deref(), Some("Company"));
        ds.apply(&mut d);
        let (_, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Contact List").unwrap();
        assert!(l.objects.iter().any(|o| o.id == dup && o.field.is_some()));
    }

    #[test]
    fn parts_added_and_deleted_are_saved() {
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        let body_top = ds.layout.parts.iter().find(|p| p.kind == 4).unwrap().top;
        // A trailing grand summary and a footer go below the body.
        ds.add_part(part::TRAILING_GRAND_SUMMARY, None);
        ds.add_part(part::FOOTER, None);
        ds.add_part(part::FOOTER, None);
        let kinds: Vec<u64> = ds.layout.parts.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, [12, 1, 3, 4, 6, 7]);
        // A title header goes on top and pushes everything down by 40.
        ds.add_part(part::TITLE_HEADER, None);
        assert_eq!(ds.layout.parts[1].kind, part::TITLE_HEADER);
        assert_eq!(
            ds.layout.parts.iter().find(|p| p.kind == 4).unwrap().top,
            body_top + 40.0
        );
        assert_eq!(bounds(&ds, 9).0, 152.0);
        ds.delete_part(1);
        assert_eq!(bounds(&ds, 9).0, 112.0);
        ds.add_part(part::LEADING_GRAND_SUMMARY, None);
        ds.apply(&mut d);
        let (f, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Contact List").unwrap();
        let kinds: Vec<u64> = l.parts.iter().map(|p| p.kind).collect();
        assert_eq!(kinds, [12, 1, 2, 3, 4, 6, 7]);
        let tops: Vec<f64> = l.parts.iter().map(|p| p.top).collect();
        assert_eq!(
            tops,
            ds.layout.parts.iter().map(|p| p.top).collect::<Vec<_>>()
        );
        assert_eq!(
            l.parts.iter().map(|p| p.id).collect::<Vec<_>>(),
            [1, 2, 3, 4, 5, 6, 7]
        );
        // The sub-summary keeps its break field.
        assert!(l.parts[3].break_field.is_some());
        // Saving again (with the new part ids) changes nothing.
        let mut d2 = d;
        d2.file = f;
        d2.db.layouts = back.clone();
        let (_, again) = saved(&d2);
        assert_eq!(again, back);
    }

    #[test]
    fn portal_tab_control_and_oval_are_saved() {
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact Details");
        let to = (ds.layout.table_occurrence & 0xFFF) as u32;
        let rel = related(&d, to);
        let (pto, _) = rel[0].clone();
        let fields: Vec<u32> =
            d.db.table_of(pto)
                .unwrap()
                .fields
                .iter()
                .take(2)
                .map(|f| f.id)
                .collect();
        let rect = |t: f64, l: f64, b: f64, r: f64| Bounds {
            top: t,
            left: l,
            bottom: b,
            right: r,
        };
        ds.insert_portal(&d, rect(100.0, 700.0, 220.0, 1000.0), pto, 4, &fields);
        let portal = *ds.sel.iter().next().unwrap();
        ds.insert_tab_control(
            rect(240.0, 700.0, 400.0, 1000.0),
            &["One".into(), "Two".into()],
        );
        let tc = *ds.sel.iter().next().unwrap();
        // A field drawn inside the front panel goes onto it.
        let first = ds.object(tc).unwrap().active_child.unwrap();
        ds.insert_field(&d, rect(300.0, 760.0, 320.0, 900.0), to, 1, false);
        let f = *ds.sel.iter().next().unwrap();
        assert_eq!(ds.object(f).unwrap().parent, Some(first));
        assert_eq!(bounds(&ds, f), (60.0, 60.0, 80.0, 200.0));
        ds.tool = Tool::Oval;
        ds.create(egui::pos2(20.0, 450.0), egui::pos2(80.0, 490.0));
        let oval = *ds.sel.iter().next().unwrap();
        ds.apply(&mut d);
        let (f2, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Contact Details").unwrap();
        let get = |id: u64| l.objects.iter().find(|o| o.id == id).unwrap();
        assert_eq!(get(portal).kind, 9);
        assert_eq!(get(portal).portal, Some((0x104000 | pto as u64, 4, 1)));
        let kids: Vec<&LayoutObject> = l
            .objects
            .iter()
            .filter(|o| o.parent == Some(portal))
            .collect();
        assert_eq!(kids.len(), 2);
        let panels: Vec<&LayoutObject> =
            l.objects.iter().filter(|o| o.parent == Some(tc)).collect();
        assert_eq!(panels.len(), 2);
        assert_eq!(
            panels
                .iter()
                .filter_map(|p| p.text.clone())
                .collect::<BTreeSet<_>>(),
            BTreeSet::from(["One".to_string(), "Two".to_string()])
        );
        assert_eq!(get(f).parent, Some(first));
        assert_eq!(get(oval).kind, 7);
        // The new field is in the tab order and in the body's object list.
        let tabs = fmp12::write::entries(&f2)
            .unwrap()
            .into_iter()
            .filter(|e| {
                e.path.len() == 4 && e.path[3] == [21] && e.path[2] == fmp12::save::path_elem(l.id)
            })
            .count();
        assert!(tabs > 0);
    }

    #[test]
    fn styles_written_as_local_properties() {
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        let ids = [3u64];
        ds.set_prop(&ids, "size", prop::FONT_SIZE, Some(pt(20.0)));
        ds.set_prop(&ids, "bold", prop::FONT_WEIGHT, Some(theme::Value::Enum(2)));
        ds.set_prop(&ids, "align", prop::TEXT_ALIGN, Some(theme::Value::Enum(3)));
        ds.set_prop(&ids, "u", prop::UNDERLINE, Some(theme::Value::Enum(1)));
        ds.apply(&mut d);
        let (_, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Contact List").unwrap();
        let o = l.objects.iter().find(|o| o.id == 3).unwrap();
        let s = ObjectStyle::parse(&o.style_raw);
        let p = &s.local[&(SELF, NORMAL)];
        assert_eq!(p.length(prop::FONT_SIZE).unwrap().value, 20.0);
        assert_eq!(p.enum_value(prop::FONT_WEIGHT), Some(2));
        assert_eq!(p.enum_value(prop::TEXT_ALIGN), Some(3));
        assert_eq!(p.enum_value(prop::UNDERLINE), Some(1));
        let th = d.db.themes.iter().find(|t| t.number == l.theme);
        assert_eq!(look::resolve(th, &s).font_size, 20.0);
        assert_eq!(look::resolve(th, &s).align, 2);
    }

    #[test]
    fn guides_and_grid_snap() {
        let Some(d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        // A guide dragged from the top ruler to y = 200.
        ds.press(egui::pos2(300.0, -10.0), false, false, false, Some(false));
        ds.drag_to(egui::pos2(300.0, 200.0));
        ds.release();
        assert_eq!(
            ds.layout.guides,
            [Guide {
                vertical: false,
                at: 200.0
            }]
        );
        // Field 9 (top 112, bottom 156) dragged by 42: its bottom snaps to 200.
        ds.press(egui::pos2(400.0, 130.0), false, false, false, None);
        ds.drag_to(egui::pos2(400.0, 172.0));
        ds.release();
        assert_eq!(bounds(&ds, 9).2, 200.0);
        // Snap to grid: the top-left corner lands on the 12-point grid.
        ds.layout.guides.clear();
        ds.snap_grid = true;
        ds.press(egui::pos2(400.0, 160.0), false, false, false, None);
        ds.drag_to(egui::pos2(405.0, 163.0));
        ds.release();
        let b = bounds(&ds, 9);
        assert_eq!((b.0 % 12.0, b.1 % 12.0), (0.0, 0.0));
    }

    #[test]
    fn layouts_menu_writes_the_file() {
        let Some(mut d) = doc() else { return };
        let n = d.layouts.len();
        let i = d
            .layouts
            .iter()
            .position(|l| l.name == "Contact List")
            .unwrap();
        let to = (d.layouts[i].table_occurrence & 0xFFF) as u32;
        let j = run_layout_op(
            &mut d,
            i,
            &LayoutOp::New {
                name: "Report".into(),
                to,
            },
        )
        .unwrap();
        assert_eq!(d.layouts[j].name, "Report");
        assert_eq!(d.layouts.len(), n + 1);
        let k = run_layout_op(&mut d, i, &LayoutOp::Duplicate).unwrap();
        assert_eq!(d.layouts[k].name, format!("Contact List {}", tr("Copy")));
        assert_eq!(d.layouts[k].objects.len(), d.layouts[i].objects.len());
        // The file itself has them.
        let names: Vec<String> = fmp12::layouts::layouts(&d.file)
            .unwrap()
            .into_iter()
            .map(|l| l.name)
            .collect();
        assert!(names.contains(&"Report".to_string()));
        run_layout_op(&mut d, j, &LayoutOp::Delete).unwrap();
        assert_eq!(d.layouts.len(), n + 1);
        assert!(d.layouts.iter().all(|l| l.name != "Report"));
        // A rename through Layout Setup reaches the name index.
        let mut ds = Designer::new(&d, i);
        ds.layout.name = "Contacts Overview".into();
        ds.apply(&mut d);
        let (f, back) = saved(&d);
        assert!(back.iter().any(|l| l.name == "Contacts Overview"));
        let key = fmp12::collate::name_key("Contacts Overview").unwrap();
        let found = fmp12::write::entries(&f).unwrap().iter().any(|e| {
            e.path == [vec![4], vec![1], vec![1]]
                && fmp12::chunk::parse(&e.item).ok().is_some_and(|c| {
                    matches!(c.first(), Some(fmp12::Chunk::KvLong { key: k, .. }) if *k == key.as_slice())
                })
        });
        assert!(found, "name index entry");
    }

    /// The file `tools/oracle/layout_check.ps1` opens in FileMaker: a copy
    /// of Contacts whose layouts BaseCraft edited through the designer.
    /// Written when `BASECRAFT_LAYOUT_DEMO=<out.fmp12>` is set.
    #[test]
    fn layout_demo_file() {
        let Some(out) = std::env::var_os("BASECRAFT_LAYOUT_DEMO") else {
            return;
        };
        let Some(mut d) = doc() else { return };
        let b = |t: f64, l: f64, bt: f64, r: f64| Bounds {
            top: t,
            left: l,
            bottom: bt,
            right: r,
        };
        let list = d
            .layouts
            .iter()
            .position(|l| l.name == "Contact List")
            .unwrap();
        let to = (d.layouts[list].table_occurrence & 0xFFF) as u32;
        // Layouts menu: a new layout, a duplicate (renamed), one deleted.
        let gone = run_layout_op(
            &mut d,
            list,
            &LayoutOp::New {
                name: "Scratch".into(),
                to,
            },
        )
        .unwrap();
        run_layout_op(&mut d, gone, &LayoutOp::Delete).unwrap();
        let dup = run_layout_op(&mut d, list, &LayoutOp::Duplicate).unwrap();
        let mut ds = Designer::new(&d, dup);
        ds.layout.name = "Contact List 2".into();
        // Contact List 2: a footer and a sub-summary by Company, a bold title.
        ds.add_part(part::FOOTER, None);
        ds.add_part(part::TRAILING_GRAND_SUMMARY, None);
        ds.set_prop(&[3], "size", prop::FONT_SIZE, Some(pt(18.0)));
        ds.set_prop(&[3], "bold", prop::FONT_WEIGHT, Some(theme::Value::Enum(2)));
        ds.apply(&mut d);
        let i = run_layout_op(
            &mut d,
            list,
            &LayoutOp::New {
                name: "BaseCraft Demo".into(),
                to,
            },
        )
        .unwrap();
        let mut ds = Designer::new(&d, i);
        let body = ds
            .layout
            .parts
            .iter()
            .find(|p| p.kind == part::BODY)
            .unwrap()
            .clone();
        let y = body.top;
        // Taller body, a title header and a leading grand summary.
        let bi = ds
            .layout
            .parts
            .iter()
            .position(|p| p.kind == part::BODY)
            .unwrap();
        resize_part(&mut ds.layout, bi, 500.0);
        ds.add_part(part::LEADING_GRAND_SUMMARY, None);
        let y = y + 40.0;
        // Fields with labels; the second styled.
        ds.insert_field(&d, b(y + 10.0, 130.0, y + 54.0, 330.0), to, 1, true);
        ds.insert_field(&d, b(y + 60.0, 130.0, y + 104.0, 330.0), to, 2, true);
        let last = *ds.sel.iter().max().unwrap();
        ds.set_prop(&[last], "size", prop::FONT_SIZE, Some(pt(16.0)));
        ds.set_prop(
            &[last],
            "bold",
            prop::FONT_WEIGHT,
            Some(theme::Value::Enum(2)),
        );
        ds.set_prop(
            &[last],
            "italic",
            prop::FONT_STYLE,
            Some(theme::Value::Enum(2)),
        );
        ds.set_prop(
            &[last],
            "align",
            prop::TEXT_ALIGN,
            Some(theme::Value::Enum(2)),
        );
        let red = theme::Value::Color(Rgba {
            r: 0.8,
            g: 0.1,
            b: 0.1,
            a: 1.0,
        });
        ds.set_prop(&[last], "color", prop::COLOR, Some(red));
        // A drop-down calendar? Contacts has no date field: a pop-up menu.
        ds.insert_field(&d, b(y + 110.0, 130.0, y + 154.0, 330.0), to, 4, true);
        let title = *ds.sel.iter().max().unwrap();
        if let Some(o) = ds.object_mut(title) {
            o.display = 2;
            o.style_raw = theme::with_object_type(&o.style_raw, 63);
        }
        // Portal on a related occurrence, 3 rows, 2 fields.
        let (pto, _) = related(&d, to)[0].clone();
        let pf: Vec<u32> =
            d.db.table_of(pto)
                .unwrap()
                .fields
                .iter()
                .take(2)
                .map(|f| f.id)
                .collect();
        ds.insert_portal(&d, b(y + 170.0, 20.0, y + 302.0, 420.0), pto, 3, &pf);
        // Tab control with two panels and a field on the first.
        ds.insert_tab_control(
            b(y + 320.0, 20.0, y + 470.0, 420.0),
            &["Main".into(), "More".into()],
        );
        ds.insert_field(&d, b(y + 380.0, 140.0, y + 424.0, 400.0), to, 5, true);
        // Button running the first script.
        let script = fmp12::scripts::scripts(&d.file)
            .unwrap()
            .into_iter()
            .find(|s| !s.is_folder() && !s.steps.is_empty())
            .unwrap();
        ds.set_button(
            b(y + 10.0, 450.0, y + 54.0, 600.0),
            None,
            "Run script",
            true,
            script.id,
        );
        // Text, shapes; a group; a locked rectangle; right-anchored text.
        ds.tool = Tool::Text;
        ds.create(
            egui::pos2(450.0, (y + 60.0) as f32),
            egui::pos2(650.0, (y + 84.0) as f32),
        );
        ds.end_text_edit();
        let t = *ds.sel.iter().next().unwrap();
        ds.object_mut(t).unwrap().text = Some("Hello from BaseCraft".into());
        ds.set_prop(&[t], "u", prop::UNDERLINE, Some(theme::Value::Enum(1)));
        if let Some(o) = ds.object_mut(t) {
            o.options |= anchor::RIGHT;
        }
        for (tool, r) in [
            (Tool::Rect, (450.0, y + 100.0, 560.0, y + 160.0)),
            (Tool::Oval, (580.0, y + 100.0, 680.0, y + 160.0)),
            (Tool::Line, (450.0, y + 180.0, 680.0, y + 180.0)),
        ] {
            ds.tool = tool;
            ds.create(
                egui::pos2(r.0 as f32, r.1 as f32),
                egui::pos2(r.2 as f32, r.3 as f32),
            );
            let id = *ds.sel.iter().next().unwrap();
            if tool != Tool::Line {
                let fill = theme::Value::Color(Rgba {
                    r: 0.6,
                    g: 0.8,
                    b: 1.0,
                    a: 1.0,
                });
                ds.set_prop(&[id], "fill", prop::BACKGROUND_COLOR, Some(fill));
            }
            if tool == Tool::Rect {
                let r = Length {
                    value: 10.0,
                    unit: Unit::Pt,
                };
                ds.set_styles(&[id], "radius", |s| {
                    let mut s = s.to_vec();
                    for i in 0..4 {
                        s = theme::with_local_prop(
                            &s,
                            SELF,
                            NORMAL,
                            prop::BORDER_RADIUS + i,
                            Some(&theme::Value::Pair(r, r)),
                        );
                    }
                    s
                });
                ds.sel = BTreeSet::from([id]);
                ds.set_locked(true);
            }
        }
        // Group the two texts made for labels? Group the oval and the line.
        let oval = ds
            .layout
            .objects
            .iter()
            .find(|o| o.kind == kind::OVAL)
            .unwrap()
            .id;
        let line = ds
            .layout
            .objects
            .iter()
            .find(|o| o.kind == kind::LINE)
            .unwrap()
            .id;
        ds.sel = BTreeSet::from([oval, line]);
        ds.group();
        ds.layout.width = ds.layout.width.max(720.0);
        ds.apply(&mut d);
        let bytes = fmp12::save::save_layouts(&d.file, &d.db.layouts).unwrap();
        std::fs::write(out, bytes).unwrap();
    }

    /// A new file (BaseCraft's own theme) with a field, its label, a text
    /// and a button drawn on its layout with the theme's default styles:
    /// what FileMaker must draw with visible text. Written when
    /// `BASECRAFT_BLANK_DEMO=<out.fmp12>` is set.
    #[test]
    fn blank_demo_file() {
        let Some(out) = std::env::var_os("BASECRAFT_BLANK_DEMO") else {
            return;
        };
        let bytes = fmp12::schema_edit::new_file("Contacts").unwrap();
        let file = fmp12::File::from_bytes(bytes).unwrap();
        let mut ed = fmp12::schema_edit::Editor::open(&file).unwrap();
        let t = ed.table_id("Contacts").unwrap();
        let spec = fmp12::schema_edit::FieldSpec::new("Name", fmp12::schema::DataType::Text);
        let f = ed.add_field(t, &spec).unwrap();
        let file = fmp12::File::from_bytes(ed.finish().unwrap()).unwrap();
        let db = engine::Database::load(&file).unwrap();
        let layouts = db.layouts.clone();
        let mut d = Doc {
            name: "Blank".into(),
            db,
            layouts,
            file,
            path: None,
            triggers: Default::default(),
            related_cache: Default::default(),
            page_setup: Default::default(),
        };
        let mut ds = Designer::new(&d, 0);
        let to = (ds.layout.table_occurrence & 0xFFF) as u32;
        let y = ds
            .layout
            .parts
            .iter()
            .find(|p| p.kind == part::BODY)
            .unwrap()
            .top;
        let b = |t: f64, l: f64, bt: f64, r: f64| Bounds {
            top: t,
            left: l,
            bottom: bt,
            right: r,
        };
        ds.insert_field(&d, b(y + 10.0, 130.0, y + 34.0, 330.0), to, f, true);
        ds.tool = Tool::Text;
        ds.create(
            egui::pos2(20.0, (y + 50.0) as f32),
            egui::pos2(300.0, (y + 70.0) as f32),
        );
        ds.end_text_edit();
        let id = *ds.sel.iter().next().unwrap();
        ds.object_mut(id).unwrap().text = Some("Hello from BaseCraft".into());
        let lid = ds.layout.id;
        ds.set_button(
            b(y + 90.0, 20.0, y + 120.0, 160.0),
            None,
            "Button",
            false,
            lid,
        );
        ds.apply(&mut d);
        let bytes = fmp12::save::save_layouts(&d.file, &d.db.layouts).unwrap();
        std::fs::write(out, bytes).unwrap();
    }

    /// Puts every field of the first layout's table on that layout with the
    /// field tool, in place: `BASECRAFT_FIELDS_DEMO=<file.fmp12>`. Fields
    /// named `Pick`, `Menu`, `Tick` and `Choice` become a drop-down list, a
    /// pop-up menu, a checkbox set and a radio button set on the first
    /// value list, `Day` a drop-down calendar.
    /// What FileMaker was asked to draw (number and date formatting, the
    /// radio set's "Other…" item, FORMAT.md §10).
    #[test]
    fn fields_demo_file() {
        let Some(path) = std::env::var_os("BASECRAFT_FIELDS_DEMO") else {
            return;
        };
        let file = fmp12::File::open(&path).unwrap();
        let db = engine::Database::load(&file).unwrap();
        let layouts = db.layouts.clone();
        let mut d = Doc {
            name: "Fields".into(),
            db,
            layouts,
            file,
            path: None,
            triggers: Default::default(),
            related_cache: Default::default(),
            page_setup: Default::default(),
        };
        let mut ds = Designer::new(&d, 0);
        let to = (ds.layout.table_occurrence & 0xFFF) as u32;
        let y = ds
            .layout
            .parts
            .iter()
            .find(|p| p.kind == part::BODY)
            .unwrap()
            .top;
        let fields: Vec<(u32, String)> =
            d.db.table_of(to)
                .unwrap()
                .fields
                .iter()
                .map(|f| (f.id, f.name.clone()))
                .collect();
        let vl = d.db.value_lists.first().map(|v| v.id);
        // Field name → control style (CONTROLS index).
        let control = |name: &str| match name {
            "Pick" => Some(1),
            "Menu" => Some(2),
            "Tick" => Some(3),
            "Choice" => Some(4),
            "Day" => Some(5),
            _ => None,
        };
        let mut top = y + 10.0;
        for (f, name) in &fields {
            let set = matches!(control(name), Some(3 | 4));
            let b = Bounds {
                top,
                left: 130.0,
                bottom: top + if set { 70.0 } else { 24.0 },
                right: 330.0,
            };
            top = b.bottom + 16.0;
            ds.insert_field(&d, b, to, *f, true);
            if let Some(c) = control(name) {
                let (display, ty, _) = CONTROLS[c];
                let id = *ds.sel.iter().max().unwrap();
                let o = ds.object_mut(id).unwrap();
                o.display = display;
                o.style_raw = theme::with_object_type(&o.style_raw, ty);
                if c != 5 {
                    o.value_list = vl;
                }
            }
        }
        ds.apply(&mut d);
        let bytes = fmp12::save::save_layouts(&d.file, &d.db.layouts).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    /// Layout mode shows stored merge references by name; editing such a
    /// text stores them by reference again and replaces the `.[1]` node.
    #[test]
    fn merge_fields_edit_by_name() {
        let Some(mut d) = template("Meetings") else {
            return;
        };
        let mut ds = designer(&d, "Meeting Details");
        ds.start_text_edit(&d, 26);
        assert_eq!(
            ds.text_edit.as_ref().map(|t| t.1.as_str()),
            Some("DURATION <<Duration>>")
        );
        let stored = ds.object(26).unwrap().text.clone().unwrap();
        if let Some(t) = ds.text_edit.as_mut() {
            t.1 = "LENGTH <<Duration>>".into();
        }
        ds.end_text_edit();
        let want = stored.replace("DURATION", "LENGTH");
        assert_eq!(ds.object(26).unwrap().text.as_deref(), Some(want.as_str()));
        ds.apply(&mut d);
        let (_, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Meeting Details").unwrap();
        let o = l.objects.iter().find(|o| o.id == 26).unwrap();
        assert_eq!(o.text.as_deref(), Some(want.as_str()));
    }

    /// LAY-11: New Layout/Report › Labels (J8159) and Envelopes make
    /// layouts on the chosen occurrence through `fmstore::labels`, with
    /// the merge text and the print setup.
    #[test]
    fn label_wizard_creates_a_layout() {
        use fmstore::labels::{LabelFormat, read_print_flags, read_print_setup};
        let bytes = fmp12::schema_edit::new_file("Contacts").unwrap();
        let file = fmp12::File::from_bytes(bytes).unwrap();
        let mut ed = fmp12::schema_edit::Editor::open(&file).unwrap();
        let t = ed.table_id("Contacts").unwrap();
        for n in ["Name", "City"] {
            let spec = fmp12::schema_edit::FieldSpec::new(n, fmp12::schema::DataType::Text);
            ed.add_field(t, &spec).unwrap();
        }
        let file = fmp12::File::from_bytes(ed.finish().unwrap()).unwrap();
        let db = engine::Database::load(&file).unwrap();
        let mut d = Doc {
            name: "Contacts".into(),
            layouts: db.layouts.clone(),
            db,
            file,
            path: None,
            triggers: Default::default(),
            related_cache: Default::default(),
            page_setup: Default::default(),
        };
        let to = (d.layouts[0].table_occurrence & 0xFFF) as u32;
        let kind = NewKind::Labels {
            format: LabelFormat::default(),
            content: "<<Name>>\n<<City>>".into(),
        };
        let op = LayoutOp::Wizard {
            name: "Etiquettes".into(),
            to,
            kind,
        };
        let i = run_layout_op(&mut d, 0, &op).unwrap();
        let l = d.layouts[i].clone();
        assert_eq!(l.name, "Etiquettes");
        assert_eq!((l.table_occurrence & 0xFFF) as u32, to);
        let t = l.objects.iter().find(|o| o.text.is_some()).unwrap();
        // LAY-09 v1.6 §2.5: stored by identifier, shown by name.
        let text = t.text.as_deref().unwrap();
        assert_ne!(text, "<<Name>>\r<<City>>");
        assert_eq!(d.db.merge_names(text, to), "<<Name>>\r<<City>>");
        let p = read_print_setup(d.file.bytes(), l.id).unwrap().unwrap();
        assert_eq!((p.columns, p.column_width), (3, 189.0));
        let f = read_print_flags(d.file.bytes(), l.id).unwrap().unwrap();
        assert!(f.columns && f.vertical && f.fixed_margins);
        let env = LayoutOp::Wizard {
            name: "Enveloppes".into(),
            to,
            kind: NewKind::Envelopes {
                content: "<<Name>>".into(),
            },
        };
        let j = run_layout_op(&mut d, i, &env).unwrap();
        assert_eq!(d.layouts[j].name, "Enveloppes");
        assert_eq!(d.layouts.len(), 3);
        // Layout Setup › Printing (E14, E15): Recto verso on, then Save:
        // written through `set_print_setup`, the wizard's 189 kept.
        let k = d.db.layouts.iter().position(|x| x.id == l.id).unwrap();
        d.db.layouts[k].options |= fmstore::labels::F1_DUPLEX;
        let b = crate::saved_bytes(&d, None).unwrap();
        let f = read_print_flags(&b, l.id).unwrap().unwrap();
        assert!(f.duplex && f.columns && f.vertical && f.fixed_margins);
        let p = read_print_setup(&b, l.id).unwrap().unwrap();
        assert_eq!((p.columns, p.column_width), (3, 189.0));
    }

    /// LAY-09 v1.8 §2.5 (P10–P11): the Insert-menu and paste gestures,
    /// nothing selected, store 7.1 = 8 for symbols and `<<$$>>`, 0 for
    /// fixed and pasted plain text, never bit `02`; a one-line paste
    /// stays on one line.
    #[test]
    fn creation_gestures_store_their_text_flags() {
        use fmstore::merge::{SYM_DATE, SYM_PAGE, SYM_RECORD, SYM_TIME};
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        for n in [SYM_DATE, SYM_TIME, SYM_PAGE, SYM_RECORD] {
            ds.insert_symbol(&d, n);
        }
        ds.insert_new_text("<<$$>>".into(), fmstore::layouts::TEXT_PLACEHOLDERS);
        ds.insert_new_text("13/12/2026".into(), 0);
        let one = "Une ligne de texte collée sur le modèle, assez longue pour dépasser";
        ds.paste_plain_text(one);
        ds.paste_plain_text("Ligne un\r\nLigne deux");
        ds.apply(&mut d);
        let want = [
            ("{{1002}}", 8),
            ("{{1029}}", 8),
            ("{{1015}}", 8),
            ("{{1020}}", 8),
            ("<<$$>>", 8),
            ("13/12/2026", 0),
            (one, 0),
            ("Ligne un\rLigne deux", 0),
        ];
        let (_, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Contact List").unwrap();
        for (text, flags) in want {
            let o = l.objects.iter().find(|o| o.text.as_deref() == Some(text));
            let o = o.unwrap_or_else(|| panic!("{text:?} not saved"));
            assert_eq!(o.text_flags, Some(flags), "{text:?}");
            assert_eq!(o.wraps(), Some(false), "{text:?}");
        }
        let two = l
            .objects
            .iter()
            .find(|o| o.text.as_deref() == Some(want[7].0));
        let b = &two.unwrap().bounds;
        assert!(b.bottom - b.top >= 40.0);
    }

    /// LAY-09 v1.9 §2.5 (P13–P14): the text tool. A click, then typing:
    /// 7.1 = 0, one line 23 high at the point clicked, as wide as the
    /// text (327 points in FileMaker; Helvetica widths here, within a
    /// few points). A dragged box: 7.1 = 2, the dragged rectangle kept.
    #[test]
    fn text_tool_click_and_drag_store_their_text_flags() {
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        let typed = |ds: &mut Designer, s: &str| {
            ds.text_edit.as_mut().unwrap().1 = s.into();
            ds.grow_text(16.0);
            ds.end_text_edit();
        };
        let clk = "CLK aaaa bbbb cccc dddd eeee ffff gggg hhhh";
        let drg = "DRG aaaa bbbb cccc dddd eeee ffff gggg hhhh";
        ds.tool = Tool::Text;
        ds.create(egui::pos2(40.0, 300.0), egui::pos2(40.0, 300.0));
        typed(&mut ds, clk);
        ds.tool = Tool::Text;
        ds.create(egui::pos2(40.0, 400.0), egui::pos2(404.0, 505.0));
        typed(&mut ds, drg);
        ds.apply(&mut d);
        let (_, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Contact List").unwrap();
        let get = |t: &str| {
            let o = l.objects.iter().find(|o| o.text.as_deref() == Some(t));
            o.unwrap_or_else(|| panic!("{t:?} not saved")).clone()
        };
        let (c, g) = (get(clk), get(drg));
        assert_eq!(c.text_flags, Some(0), "P13");
        assert_eq!(c.wraps(), Some(false));
        let b = &c.bounds;
        assert_eq!(
            (b.top, b.left, b.bottom - b.top),
            (300.0, 40.0, 23.0),
            "P13 {b:?}"
        );
        assert!((b.right - b.left - 327.0).abs() < 6.0, "P13 width {b:?}");
        assert_eq!(g.text_flags, Some(2), "P14");
        assert_eq!(g.wraps(), Some(true));
        let b = &g.bounds;
        assert_eq!(
            (b.top, b.left, b.bottom, b.right),
            (400.0, 40.0, 505.0, 404.0),
            "P14"
        );
    }

    /// Picks field `f` in the open *Rubrique* dialog and clicks OK.
    fn dialog_ok(ds: &mut Designer, d: &Doc, f: u32) {
        let Some(Dialog::Field { field, .. }) = &mut ds.dialog else {
            panic!("no Specify Field dialog");
        };
        *field = Some(f);
        let dl = ds.dialog.take().unwrap();
        ds.finish_dialog(dl, d);
    }

    /// LAY-13 §2.1 (I01–I08): the seven items of *Insertion ›
    /// Rubrique/Contrôle*, label on, at the point last clicked: 8.5, 8.1
    /// (without the 🔸 `0x100000`), style 61–66, 253 × 32 or 21 centred on
    /// the click, no value list, 8.3 = 1, 8.4 = 0, 8.7 = 1; the label left
    /// of the field (right edge 11 pt off, top 6 pt lower, 22 high, 7.1 =
    /// 0, style 70) and in field 51; saved and read back. I08: cancelled,
    /// nothing made.
    #[test]
    fn insert_field_control_items() {
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        let to = (ds.layout.table_occurrence & 0xFFF) as u32;
        let (fid, name) =
            d.db.table_of(to)
                .unwrap()
                .fields
                .iter()
                .find(|f| f.name.len() > 3)
                .map(|f| (f.id, f.name.clone()))
                .unwrap();
        ds.press(egui::pos2(687.5, 900.0), false, false, false, None);
        ds.release();
        assert_eq!(ds.place, Some(egui::pos2(687.5, 900.0)));
        let n = ds.layout.objects.len();
        ds.open_insert_control(0);
        ds.dialog = None;
        assert_eq!(ds.layout.objects.len(), n, "I08");
        assert_eq!(ds.undo_steps().0, None, "I08");
        for i in 0..7 {
            ds.open_insert_control(i);
            dialog_ok(&mut ds, &d, fid);
            assert_eq!(ds.sel.len(), 2);
        }
        assert_eq!(ds.layout.objects.len(), n + 14);
        ds.apply(&mut d);
        let (_, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Contact List").unwrap();
        let want = [
            (0, 0x20, 61, 32.0),
            (1, 0x80420, 62, 32.0),
            (2, 0x80420, 63, 32.0),
            (3, 0x20, 64, 21.0),
            (4, 0x20, 65, 21.0),
            (6, 0x80420, 66, 32.0),
            (0, 0x200020, 61, 32.0),
        ];
        for (display, flags, style, h) in want {
            let o = l
                .objects
                .iter()
                .find(|o| o.kind == kind::FIELD && o.display == display && o.field_flags == flags)
                .unwrap_or_else(|| panic!("8.5 {display} 8.1 {flags:#x} not saved"));
            let b = &o.bounds;
            assert_eq!(
                (
                    b.right - b.left,
                    b.bottom - b.top,
                    (b.left + b.right) / 2.0,
                    (b.top + b.bottom) / 2.0
                ),
                (253.0, h, 687.5, 900.0),
                "{display} {b:?}"
            );
            assert_eq!(ObjectStyle::parse(&o.style_raw).object_type, style, "5.3");
            assert_eq!(o.field.map(|f| (f.1, f.2)), Some((u64::from(fid), 1)));
            assert_eq!(o.value_list, None, "no 8.6");
            assert_eq!(
                (o.repetitions, o.input_method, o.keyboard),
                (1, Some(0), Some(1))
            );
            let lb = o
                .label_key
                .and_then(|k| l.objects.iter().find(|x| x.id == k));
            let lb = lb.unwrap_or_else(|| panic!("field 51 of {display}"));
            assert_eq!(lb.text.as_deref(), Some(name.as_str()));
            assert_eq!(lb.text_flags, Some(0));
            assert_eq!(ObjectStyle::parse(&lb.style_raw).object_type, 70);
            let c = &lb.bounds;
            assert_eq!(
                (c.right, c.top, c.bottom - c.top),
                (b.left - 11.0, b.top + 6.0, 22.0)
            );
        }
    }

    /// A 120 × 80 px PNG, no resolution, encoded here.
    fn png_120x80() -> Vec<u8> {
        let img = image::RgbImage::from_fn(120, 80, |x, y| image::Rgb([x as u8, y as u8, 90]));
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).unwrap();
        out.into_inner()
    }

    /// A minimal baseline JPEG of 120 × 80 px, mid grey, with a comment
    /// that makes it longer than 1 000 bytes (stored in slices).
    fn jpeg_120x80() -> Vec<u8> {
        let (w, h) = (120u16, 80u16);
        let mut j = vec![0xFF, 0xD8, 0xFF, 0xFE, 0x04, 0xB2];
        j.extend(vec![b'x'; 0x04B0]);
        j.extend([0xFF, 0xDB, 0, 67, 0]);
        j.extend([1u8; 64]);
        j.extend([0xFF, 0xC0, 0, 17, 8]);
        j.extend(h.to_be_bytes());
        j.extend(w.to_be_bytes());
        j.push(3);
        for id in 1..=3 {
            j.extend([id, 0x11, 0]);
        }
        for class in [0x00, 0x10] {
            j.extend([0xFF, 0xC4, 0, 20, class, 1]);
            j.extend([0u8; 15]);
            j.push(0);
        }
        j.extend([0xFF, 0xDA, 0, 12, 3, 1, 0, 2, 0, 3, 0, 0, 63, 0]);
        let bits = usize::from(w / 8) * usize::from(h / 8) * 3 * 2;
        j.extend(vec![0u8; bits.div_ceil(8)]);
        j.extend([0xFF, 0xD9]);
        j
    }

    /// LAY-13 §2.2 (I09, I10): *Insertion › Image…* with a PNG and a
    /// JPEG of 120 × 80 px: kind-3 objects of 120 × 80 pt centred on the
    /// point last clicked, style 84, field 10.1 = their entries in the
    /// file's store `1F`; saved and read back: `FNAM`, `PNGf` / `JPEG`,
    /// `SIZE` = `0078 0050`, key `04` = the MD5 of the streams, a use
    /// count of 1, and the MD5 index `1F/01/08/<md5>`.
    #[test]
    fn insert_picture_in_layout_mode() {
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        ds.place = Some(egui::pos2(300.0, 900.0));
        let a = ds.insert_picture(&d, "p.png", png_120x80()).unwrap();
        let b = ds.insert_picture(&d, "j.jpg", jpeg_120x80()).unwrap();
        assert_eq!(ds.insert_picture(&d, "x.bmp", vec![b'B', b'M', 0, 0]), None);
        assert_eq!(bounds(&ds, a), (860.0, 240.0, 940.0, 360.0));
        let pa = ds.object(a).unwrap().picture.unwrap();
        let pb = ds.object(b).unwrap().picture.unwrap();
        assert_ne!(pa, pb);
        ds.apply(&mut d);
        let f = fmp12::File::from_bytes(crate::saved_bytes(&d, None).unwrap()).unwrap();
        let l = fmp12::layouts::layouts(&f).unwrap();
        let l = l.iter().find(|l| l.name == "Contact List").unwrap();
        let pics = fmp12::containers::layout_pictures(&f).unwrap();
        let mut md5s = Vec::new();
        f.walk_where(
            |a, _| a == 31,
            |p, _| {
                if p.len() == 4 && p[1] == [1] && p[2] == [8] {
                    md5s.push(p[3].to_vec());
                }
            },
        )
        .unwrap();
        for (tag, pic) in [(*b"PNGf", pa), (*b"JPEG", pb)] {
            let o = l
                .objects
                .iter()
                .find(|o| o.kind == kind::GRAPHIC && o.picture == Some(pic))
                .unwrap_or_else(|| panic!("picture {pic} not saved"));
            let b = &o.bounds;
            assert_eq!((b.right - b.left, b.bottom - b.top), (120.0, 80.0));
            assert_eq!(
                ((b.left + b.right) / 2.0, (b.top + b.bottom) / 2.0),
                (300.0, 900.0)
            );
            assert_eq!(ObjectStyle::parse(&o.style_raw).object_type, 84);
            let s = &pics[&pic];
            let tags: Vec<_> = s.streams.keys().copied().collect();
            assert_eq!(tags, vec![*b"FNAM", tag, *b"SIZE"]);
            assert_eq!(s.streams[b"SIZE"], [0, 0x78, 0, 0x50]);
            assert_eq!(s.uid, Some(s.hash()), "key 04");
            assert_eq!(s.uses, 1, "key 12");
            assert!(md5s.contains(&s.hash().to_vec()), "1F/01/08/<md5>");
        }
        assert!(pics[&pb].streams[b"JPEG"].len() > 1000);
    }

    /// LAY-09 v1.10 §2.1.1 (P15–P17): *Insertion › Rubrique de fusion…*.
    /// P15 nothing selected: a new text object holding the merge field,
    /// stored `<<` U+0001 U+0001 U+000E + the reference `>>`, 23 high,
    /// as wide as `<<name>>`, at the point clicked, 7.1 = 8. P16 a text
    /// object selected with the pointer: also a new object, the selected
    /// one unchanged. P17 a text being edited (`gN`, insertion point
    /// after `g`): `g<<…>>N`, 7.1 = 8, wider. Saved and read back.
    #[test]
    fn insert_merge_field_vectors() {
        let Some(mut d) = doc() else { return };
        let mut ds = designer(&d, "Contact List");
        let to = (ds.layout.table_occurrence & 0xFFF) as u32;
        let (fid, name) =
            d.db.table_of(to)
                .unwrap()
                .fields
                .iter()
                .find(|f| f.name.len() > 3)
                .map(|f| (f.id, f.name.clone()))
                .unwrap();
        let stored = format!("<<{}>>", fmp12::layouts::merge_ref_text(to, fid, false));
        assert!(stored.starts_with("<<\u{1}\u{1}\u{e}"), "{stored:?}");
        let new_texts = |ds: &Designer| {
            ds.layout
                .objects
                .iter()
                .filter(|o| o.text.as_deref() == Some(stored.as_str()))
                .count()
        };
        // P15.
        ds.press(egui::pos2(300.0, 900.0), false, false, false, None);
        ds.release();
        ds.open_merge_field();
        dialog_ok(&mut ds, &d, fid);
        assert_eq!(new_texts(&ds), 1, "P15");
        let o = ds
            .layout
            .objects
            .iter()
            .find(|o| o.text.as_deref() == Some(stored.as_str()))
            .unwrap()
            .clone();
        let w =
            f64::from(print::chart::text_width(&format!("<<{name}>>"), 12.0, false).round()) + 12.0;
        let b = &o.bounds;
        assert_eq!((b.right - b.left, b.bottom - b.top), (w, 23.0));
        assert_eq!(
            ((b.left + b.right) / 2.0, (b.top + b.bottom) / 2.0),
            (300.0, 900.0)
        );
        // P16: a text object selected with the pointer.
        let gt = ds.insert_new_text("gT".into(), 0);
        let c = ds.object(gt).unwrap().bounds.clone();
        ds.press(
            egui::pos2(c.left as f32 + 5.0, c.top as f32 + 5.0),
            false,
            false,
            false,
            None,
        );
        ds.release();
        assert_eq!(ds.sel, BTreeSet::from([gt]));
        ds.open_merge_field();
        dialog_ok(&mut ds, &d, fid);
        assert_eq!(new_texts(&ds), 2, "P16");
        assert_eq!(ds.object(gt).unwrap().text.as_deref(), Some("gT"));
        // P17: `gN` edited, the insertion point after `g`; the menu click
        // ends the edit before the command.
        let gn = ds.insert_new_text("gN".into(), 0);
        let before = ds.object(gn).unwrap().bounds.clone();
        ds.start_text_edit(&d, gn);
        ds.caret = Some((gn, 1, 0));
        ds.end_text_edit();
        ds.open_merge_field();
        dialog_ok(&mut ds, &d, fid);
        let want = format!("g{stored}N");
        assert_eq!(
            ds.object(gn).unwrap().text.as_deref(),
            Some(want.as_str()),
            "P17"
        );
        let after = ds.object(gn).unwrap().bounds.clone();
        assert!(
            after.right - after.left > before.right - before.left,
            "P17 wider"
        );
        assert!(after.right == before.right || after.left == before.left);
        ds.apply(&mut d);
        let (_, back) = saved(&d);
        let l = back.iter().find(|l| l.name == "Contact List").unwrap();
        let flags = |t: &str| {
            l.objects
                .iter()
                .filter(|o| o.text.as_deref() == Some(t))
                .map(|o| o.text_flags)
                .collect::<Vec<_>>()
        };
        assert_eq!(flags(&stored), vec![Some(8), Some(8)], "P15, P16");
        assert_eq!(flags(&want), vec![Some(8)], "P17");
        assert_eq!(flags("gT"), vec![Some(0)], "P16");
    }
}
