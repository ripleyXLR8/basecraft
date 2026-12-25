//! Script Workspace (Scripts › Script Workspace…, Ctrl+Shift+S), modelled
//! on FileMaker's: the script list with folders on the left, the steps of
//! the selected script in FileMaker's step text in the middle (blocks
//! indented, disabled steps greyed), the step palette by category with a
//! search field on the right, and the selected step's parameters below
//! the steps. Calculations open a calculation editor with the function
//! list.
//!
//! The workspace edits a copy of the scripts; "Save" (or File › Save)
//! copies it into the script engine, and File › Save writes it to the
//! `.fmp12` through `fmp12::scripts_save::save_scripts`.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::{self, Color32, Rect, RichText, Sense, Stroke, vec2};
use fmp12::scripts::{
    Calc, DialogButton, FieldRef, FindRequest, LayoutDest, RecordDest, Script, SortOrder, Step,
    StepParams, Target, id, opt, step_name,
};
use script::text::{self, Names};

use crate::Doc;
use crate::i18n::{french, tr};

/// Viewport / window key of the workspace.
pub const KEY: &str = "script_workspace";

/// A step's name as the palette and the step list show it (French in the
/// French UI).
pub fn step_label(id: u16) -> Option<&'static str> {
    if french() {
        text::step_name_fr(id)
    } else {
        step_name(id)
    }
}

/// Step categories of the palette (FileMaker's names), with the step ids
/// they hold; steps not listed go to "Miscellaneous".
const CATEGORIES: &[(&str, &[u16])] = &[
    (
        "Control",
        &[
            1, 164, 210, 62, 103, 90, 68, 125, 69, 70, 71, 72, 73, 85, 86, 141, 148, 142, 205, 206,
            207, 223, 200, 168, 201, 238, 185, 187, 211,
        ],
    ),
    (
        "Navigation",
        &[6, 16, 74, 99, 145, 17, 4, 5, 41, 55, 22, 228, 169],
    ),
    ("Editing", &[45, 46, 47, 48, 49, 50, 130, 128, 129, 167]),
    (
        "Fields",
        &[
            76, 147, 116, 61, 77, 11, 12, 13, 14, 60, 131, 158, 159, 56, 160, 161, 40, 91, 132, 215,
        ],
    ),
    (
        "Records",
        &[
            7, 8, 9, 10, 104, 182, 133, 51, 75, 101, 98, 35, 36, 143, 144, 225,
        ],
    ),
    (
        "Found Sets",
        &[
            23, 27, 25, 26, 28, 24, 126, 127, 39, 154, 21, 155, 150, 218, 221,
        ],
    ),
    (
        "Windows",
        &[
            122, 123, 121, 119, 120, 79, 80, 81, 124, 30, 29, 97, 166, 115,
        ],
    ),
    (
        "Files",
        &[
            82, 33, 34, 139, 37, 3, 95, 43, 42, 181, 188, 189, 190, 191, 192, 193, 194, 195, 196,
            197, 199,
        ],
    ),
    ("Accounts", &[134, 135, 136, 137, 138, 83]),
    (
        "Miscellaneous",
        &[
            89, 87, 93, 66, 63, 111, 224, 117, 175, 146, 237, 57, 67, 102, 44, 239,
        ],
    ),
];

/// The palette's steps, category by category.
pub(crate) fn palette_steps() -> impl Iterator<Item = u16> {
    CATEGORIES.iter().flat_map(|(_, ids)| ids.iter().copied())
}

/// A new script « Nouveau script » (« Nouveau script 2 »… when the name
/// is taken) holding `steps`.
pub(crate) fn fresh_script(scripts: &[Script], id: u32, steps: Vec<Step>) -> Script {
    let base = tr("New Script");
    let name = std::iter::once(base.to_string())
        .chain((2..).map(|n| format!("{base} {n}")))
        .find(|n| scripts.iter().all(|s| &s.name != n))
        .unwrap_or_default();
    Script {
        id,
        name,
        options: 0,
        steps,
    }
}

/// A calculation of the selected step that the editors can change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Slot {
    /// Value, condition, parameter, result, layout/record calculation.
    Main,
    Repetition,
    Title,
    Message,
    /// The path list of a step kept raw (its text field's buffer).
    Path,
    /// Parameter *p* of a step kept raw ([`StepParams::Other`]).
    Param(u32),
    /// Show Custom Dialog's button *i* label, its input field *i*'s label.
    Button(usize),
    InputLabel(usize),
}

fn slot_calc(st: &Step, slot: Slot) -> Option<Calc> {
    if let Slot::Param(p) = slot {
        return st.raw_params.calc(p);
    }
    match (&st.params, slot) {
        (StepParams::ShowCustomDialog { buttons, .. }, Slot::Button(i)) => {
            buttons.get(i).and_then(|b| b.label.clone())
        }
        (StepParams::ShowCustomDialog { inputs, .. }, Slot::InputLabel(i)) => {
            inputs.get(i).and_then(|i| i.label.clone())
        }
        (StepParams::Condition(c), Slot::Main)
        | (StepParams::ExitScript(c), Slot::Main)
        | (StepParams::Pause(c), Slot::Main)
        | (StepParams::Records { count: c, .. }, Slot::Main)
        | (StepParams::PerformScript { parameter: c, .. }, Slot::Main)
        | (StepParams::SetVariable { value: c, .. }, Slot::Main)
        | (StepParams::SetField { value: c, .. }, Slot::Main)
        | (StepParams::GoToObject { name: c, .. }, Slot::Main)
        | (StepParams::SetVariable { repetition: c, .. }, Slot::Repetition)
        | (StepParams::ShowCustomDialog { title: c, .. }, Slot::Title)
        | (StepParams::ShowCustomDialog { message: c, .. }, Slot::Message) => c.clone(),
        (
            StepParams::GoToLayout {
                dest: LayoutDest::NameByCalc(c) | LayoutDest::NumberByCalc(c),
                ..
            },
            Slot::Main,
        )
        | (
            StepParams::GoToRecord {
                dest: RecordDest::ByCalc(c),
                ..
            },
            Slot::Main,
        ) => Some(c.clone()),
        _ => None,
    }
}

fn set_slot(st: &mut Step, slot: Slot, v: Option<Calc>) {
    if let Slot::Param(p) = slot {
        let p0 = v.is_some() && p == 0;
        st.raw_params.set_calc(p, v.as_ref());
        // Go to Portal Row by calculation: `[128]` key 3 = `FFFFFFFF`.
        if p0 && st.id == id::GO_TO_PORTAL_ROW {
            st.raw_params.put(&[128], 3, vec![0xFF; 4]);
        }
        let any = (0..16).any(|q| st.raw_params.calc(q).is_some());
        st.options = (st.options & !opt::CALC) | if any { opt::CALC } else { 0 };
        // Read from Data File's count, Set Data File Position's position.
        if matches!(st.id, 193 | 195) {
            set_bit(&mut st.options, 0x8000, st.raw_params.calc(1).is_some());
        }
        return;
    }
    match (&mut st.params, slot) {
        (StepParams::ShowCustomDialog { buttons, .. }, Slot::Button(i)) => {
            if buttons.len() <= i {
                buttons.resize(
                    i + 1,
                    DialogButton {
                        label: None,
                        commit: false,
                    },
                );
            }
            buttons[i].label = v;
        }
        (StepParams::ShowCustomDialog { inputs, .. }, Slot::InputLabel(i)) => {
            if let Some(i) = inputs.get_mut(i) {
                i.label = v;
            }
        }
        (StepParams::Condition(c), Slot::Main)
        | (StepParams::ExitScript(c), Slot::Main)
        | (StepParams::Pause(c), Slot::Main)
        | (StepParams::Records { count: c, .. }, Slot::Main)
        | (StepParams::PerformScript { parameter: c, .. }, Slot::Main)
        | (StepParams::SetVariable { value: c, .. }, Slot::Main)
        | (StepParams::SetField { value: c, .. }, Slot::Main)
        | (StepParams::GoToObject { name: c, .. }, Slot::Main)
        | (StepParams::SetVariable { repetition: c, .. }, Slot::Repetition)
        | (StepParams::ShowCustomDialog { title: c, .. }, Slot::Title)
        | (StepParams::ShowCustomDialog { message: c, .. }, Slot::Message) => *c = v,
        (
            StepParams::GoToLayout {
                dest: LayoutDest::NameByCalc(c) | LayoutDest::NumberByCalc(c),
                ..
            },
            Slot::Main,
        )
        | (
            StepParams::GoToRecord {
                dest: RecordDest::ByCalc(c),
                ..
            },
            Slot::Main,
        ) => *c = v.unwrap_or_default(),
        _ => {}
    }
}

/// The calculation editor dialog.
#[derive(Clone, Debug)]
struct CalcDialog {
    slot: Slot,
    text: String,
    error: Option<String>,
    search: String,
    /// Table occurrence whose fields are listed.
    to: u32,
}

#[derive(Default)]
pub struct Workspace {
    pub open: bool,
    /// Working copy of the scripts, in display order.
    pub scripts: Vec<Script>,
    /// Edited since the last save.
    pub dirty: bool,
    /// Copy the working scripts into the engine (Save).
    pub save: bool,
    /// Closing with unsaved changes: the "save changes?" question shows.
    pub ask_close: bool,
    /// Script to run (after saving).
    pub run: Option<u32>,
    selected: Option<u32>,
    step: Option<usize>,
    search: String,
    rename: Option<(u32, String)>,
    /// The rename field takes the focus once, when renaming starts.
    rename_focus: bool,
    collapsed: BTreeSet<u32>,
    /// The selected step's options editor.
    ed: StepEditor,
    /// Breakpoints (script id, step index), kept for the session: the
    /// Script Debugger stops before these steps.
    pub breakpoints: BTreeSet<(u32, usize)>,
    /// Run in the Script Debugger (the toolbar's Debug).
    pub debug: bool,
    hide_list: bool,
    hide_steps: bool,
    /// The pane with the focus: script list, editor, Actions.
    focus: u8,
    /// The Actions sorted A–Z without groups.
    flat: bool,
    /// Groups opened or closed against their default (Favorites and
    /// Control open).
    toggled: BTreeSet<&'static str>,
    script_search: String,
}

impl Workspace {
    /// Opens the workspace on the engine's scripts (keeps unsaved edits).
    pub fn show_scripts(&mut self, scripts: &[Script]) {
        if !self.dirty {
            self.scripts = scripts.to_vec();
        }
        self.open = true;
        if self.selected.is_none() {
            self.selected = self
                .scripts
                .iter()
                .find(|s| !s.is_folder() && s.options & 2 == 0)
                .map(|s| s.id);
        }
    }

    fn script_mut(&mut self) -> Option<&mut Script> {
        let id = self.selected?;
        self.scripts.iter_mut().find(|s| s.id == id)
    }

    fn select_step(&mut self, i: Option<usize>) {
        if self.step != i {
            self.step = i;
            self.ed.reset();
        }
    }

    fn changed(&mut self) {
        self.dirty = true;
    }

    /// IO-08: Ctrl+C copies the selected step (`Mac-XMSS`) or, with no
    /// step selected, the selected script (`Mac-XMSC`); Ctrl+V pastes
    /// steps after the selected step (or at the end), and scripts into the
    /// list (« 2 » for a taken name). Both work on the working copy.
    fn clipboard(&mut self, ctx: &egui::Context, doc: &Doc) {
        let (copied, pasted) = crate::fmclip::keys(ctx);
        if !copied && pasted.is_none() {
            return;
        }
        let Ok(mut bytes) = fmp12::scripts_save::save_scripts(&doc.file, &self.scripts) else {
            return;
        };
        if copied && let Some(id) = self.selected {
            use fmstore::clipboard::Selection;
            let step = self.step.map(|s| [s]);
            let sel = match &step {
                Some(p) => Selection::Steps {
                    script: id,
                    positions: p,
                },
                None => Selection::Scripts(&[id]),
            };
            if let Ok(file) = doc.file.replaced(bytes.clone()) {
                let _ = crate::fmclip::copy(Some(ctx), &file, sel);
            }
        }
        let Some(xml) = pasted.and_then(|t| crate::fmclip::snippet(t.as_deref())) else {
            return;
        };
        let target = match self.selected {
            Some(id) => fmstore::clipboard::Target::Script {
                id,
                after: self.step,
            },
            None => fmstore::clipboard::Target::File,
        };
        if crate::fmclip::paste(&mut bytes, &xml, target, &doc.db).is_ok()
            && let Ok(scripts) =
                fmp12::File::from_bytes(bytes).and_then(|f| fmp12::scripts::scripts(&f))
        {
            self.scripts = scripts;
            self.changed();
        }
    }

    /// 🔸 Closing with unsaved changes: Save, Don't Save (the edits are
    /// dropped), Cancel (the workspace stays open).
    fn close_question(&mut self, ctx: &egui::Context) {
        if !self.ask_close {
            return;
        }
        let mut answer = None;
        egui::Modal::new(egui::Id::NULL.with("ws_close_ask")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.label(crate::i18n::close_workspace_question());
            ui.horizontal(|ui| {
                if ui.button(tr("Save")).clicked() {
                    answer = Some(true);
                }
                if ui.button(tr("Don't Save")).clicked() {
                    answer = Some(false);
                }
                if ui.button(tr("Cancel")).clicked() {
                    self.ask_close = false;
                }
            });
        });
        let Some(save) = answer else { return };
        self.ask_close = false;
        self.open = false;
        if save {
            self.save = true;
        } else {
            self.dirty = false;
        }
    }

    fn new_script(&mut self) {
        let id = self.scripts.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let script = fresh_script(&self.scripts, id, Vec::new());
        let name = script.name.clone();
        let at = self
            .selected
            .and_then(|s| self.scripts.iter().position(|x| x.id == s))
            .map_or(self.scripts.len(), |i| i + 1);
        self.scripts.insert(at, script);
        self.selected = Some(id);
        self.select_step(None);
        self.rename = Some((id, name));
        self.rename_focus = true;
        self.changed();
    }

    /// A new folder and its end marker `--` (options 1 and 2, as
    /// `fmstore::scripts::create_folder` writes them), after the selection.
    fn new_folder(&mut self) {
        let id = self.scripts.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let base = tw("New Folder");
        let name = std::iter::once(base.to_string())
            .chain((2..).map(|n| format!("{base} {n}")))
            .find(|n| self.scripts.iter().all(|s| &s.name != n))
            .unwrap_or_default();
        let at = self
            .selected
            .and_then(|s| self.scripts.iter().position(|x| x.id == s))
            .map_or(self.scripts.len(), |i| self.block_end(i) + 1);
        let entry = |id, name, options| Script {
            id,
            name,
            options,
            steps: Vec::new(),
        };
        self.scripts.insert(at, entry(id + 1, "--".into(), 2));
        self.scripts.insert(at, entry(id, name.clone(), 1));
        self.selected = Some(id);
        self.select_step(None);
        self.rename = Some((id, name));
        self.rename_focus = true;
        self.changed();
    }

    /// Moves the selected entry (a folder with its contents) one row up or
    /// down: past a folder's start or end it goes into or out of it.
    fn move_script(&mut self, up: bool) {
        let Some(i) = self
            .selected
            .and_then(|s| self.scripts.iter().position(|x| x.id == s))
        else {
            return;
        };
        let end = self.block_end(i);
        if up && i > 0 {
            let x = self.scripts.remove(i - 1);
            self.scripts.insert(end, x);
        } else if !up && end + 1 < self.scripts.len() {
            let x = self.scripts.remove(end + 1);
            self.scripts.insert(i, x);
        } else {
            return;
        }
        self.changed();
    }

    /// The last index of the entry at `i`: a folder's end marker, else `i`.
    fn block_end(&self, i: usize) -> usize {
        if !self.scripts[i].is_folder() {
            return i;
        }
        let mut depth = 0;
        for (j, s) in self.scripts.iter().enumerate().skip(i) {
            if s.is_folder() {
                depth += 1;
            } else if s.options & 2 != 0 {
                depth -= 1;
                if depth == 0 {
                    return j;
                }
            }
        }
        self.scripts.len() - 1
    }

    fn delete_script(&mut self) {
        let Some(id) = self.selected else { return };
        let Some(i) = self.scripts.iter().position(|s| s.id == id) else {
            return;
        };
        let end = self.block_end(i);
        self.scripts.drain(i..=end);
        self.selected = None;
        self.select_step(None);
        self.changed();
    }

    /// Each step: its indentation, its text, enabled, a comment, and an
    /// ODBC import's query (cut to the pane's width, [`wrap_odbc`]).
    #[allow(clippy::type_complexity)]
    fn step_texts(&self, names: &Names) -> Vec<(usize, String, bool, bool, Option<String>)> {
        let Some(s) = self
            .selected
            .and_then(|id| self.scripts.iter().find(|s| s.id == id))
        else {
            return Vec::new();
        };
        s.steps
            .iter()
            .zip(text::indents(&s.steps))
            .map(|(st, i)| {
                (
                    i,
                    crate::fr_names::display(&text::step_text_in(st, names, french())),
                    st.enabled,
                    st.id == id::COMMENT,
                    odbc_query(st),
                )
            })
            .collect()
    }

    fn move_step(&mut self, from: usize, to: usize) {
        let Some(s) = self.script_mut() else { return };
        if from >= s.steps.len() || to >= s.steps.len() {
            return;
        }
        let st = s.steps.remove(from);
        s.steps.insert(to, st);
        self.step = Some(to);
        self.changed();
    }

    fn delete_step(&mut self, i: usize) {
        let Some(s) = self.script_mut() else { return };
        if i < s.steps.len() {
            s.steps.remove(i);
            let n = s.steps.len();
            self.select_step(if n == 0 { None } else { Some(i.min(n - 1)) });
            self.changed();
        }
    }

    /// VIS-31: a new Show Custom Dialog step in the selected script, its
    /// options dialog open on tab `tab` (VIS-31b: 1).
    #[cfg(test)]
    pub(crate) fn vis_custom_dialog(&mut self, tab: usize) {
        self.add_step(id::SHOW_CUSTOM_DIALOG);
        let st = self
            .selected
            .and_then(|id| self.scripts.iter().find(|s| s.id == id))
            .and_then(|s| s.steps.get(self.step?))
            .cloned();
        if let Some(st) = st {
            self.ed.open_options(&st);
            if let Some(d) = self.ed.scd.as_mut() {
                d.tab = tab;
            }
        }
    }

    fn add_step(&mut self, step: u16) {
        let at = self.step.map(|i| i + 1);
        let mut st = Step::new(step);
        // A step kept raw starts on its first choice (bytes 22–23); Arrange
        // All Windows and Scroll Window on none (SCR-16 v1.4 §2.5.1: 0,
        // flags 0000).
        if st.params == StepParams::Other
            && !matches!(step, 120 | 81)
            && let Some(a) = shape(step).and_then(|s| s.args.first().copied())
        {
            st.arg = a.0;
        }
        // SCR-16 v1.2 §2.4: New Window starts as the dialog's Document.
        if step == id::NEW_WINDOW {
            let v = fmstore::windows::DEFAULTS[0].to_be_bytes().to_vec();
            st.raw_params.put(&[128], 3, v);
        }
        if let StepParams::ShowCustomDialog { buttons, .. } = &mut st.params {
            *buttons = vec![
                DialogButton {
                    label: Some(Calc(fmp12::save::text_literal_tokens("OK"))),
                    commit: true,
                },
                DialogButton {
                    label: Some(Calc(fmp12::save::text_literal_tokens(tr("Cancel")))),
                    commit: false,
                },
            ];
        }
        // If, Loop and (REC-07 v1.5 §2.11) Open Transaction come with
        // their closing step, like FileMaker; the new step is selected, so
        // its options show at once (Open Transaction's three boxes off).
        let close = match step {
            id::IF => Some(id::END_IF),
            id::LOOP => Some(id::END_LOOP),
            id::OPEN_TRANSACTION => Some(id::COMMIT_TRANSACTION),
            _ => None,
        };
        let Some(s) = self.script_mut() else { return };
        if s.is_folder() {
            return;
        }
        let at = at.unwrap_or(s.steps.len()).min(s.steps.len());
        s.steps.insert(at, st);
        if let Some(c) = close {
            s.steps.insert(at + 1, Step::new(c));
        }
        self.select_step(Some(at));
        self.changed();
    }

    /// The parameter editor of the selected step.
    fn params(&mut self, ui: &mut egui::Ui, doc: &Doc) {
        let script_list: Vec<(u32, String)> = self
            .scripts
            .iter()
            .filter(|s| !s.is_folder() && s.options & 2 == 0)
            .map(|s| (s.id, s.name.clone()))
            .collect();
        let Some(i) = self.step else {
            ui.label(RichText::new(tr("Select a step to edit its options")).color(Color32::GRAY));
            return;
        };
        let Some(mut st) = self
            .selected
            .and_then(|id| self.scripts.iter().find(|s| s.id == id))
            .and_then(|s| s.steps.get(i))
            .cloned()
        else {
            return;
        };
        ui.strong(step_label(st.id).unwrap_or("?"));
        let before = st.clone();
        egui::ScrollArea::vertical()
            .id_salt("ws_params_scroll")
            .show(ui, |ui| {
                self.ed.ui(ui, &mut st, doc, &script_list);
            });
        if st != before
            && let Some(s) = self.script_mut()
            && let Some(x) = s.steps.get_mut(i)
        {
            *x = st;
            self.changed();
        }
    }

    /// The calculation dialog of the selected step's editor.
    fn calc_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        if !self.ed.dialog_open() {
            return;
        }
        let Some(i) = self.step else {
            (self.ed.calc, self.ed.scd, self.ed.nw) = (None, None, None);
            return;
        };
        let Some(mut st) = self
            .selected
            .and_then(|id| self.scripts.iter().find(|s| s.id == id))
            .and_then(|s| s.steps.get(i))
            .cloned()
        else {
            (self.ed.calc, self.ed.scd, self.ed.nw) = (None, None, None);
            return;
        };
        if self.ed.calc_dialog(ctx, doc, &mut st)
            && let Some(s) = self.script_mut()
            && let Some(x) = s.steps.get_mut(i)
        {
            *x = st;
            self.changed();
        }
    }
}

// ---- The window as FileMaker draws it on Windows (VIS-07) --------------
//
// Client coordinates in pixels (1 pt = 1 px at 100 %): a 17 px menu bar,
// the 54 px toolbar and its line, then the panes under 24 px headers: the
// script list (216 px), a 4 px splitter, the editor, a splitter and the
// Actions pane (348 px, shown once a script is selected) with its
// Description area at the bottom. Drawn by BaseCraft: no FileMaker artwork.

const WIN: Color32 = rgb(0xF1F1F1);
const LINE: Color32 = rgb(0xC0C0C0);
const TITLE_INK: Color32 = rgb(0x474747);
const GLYPH: Color32 = rgb(0x6D6E71);
const PANE_ON: Color32 = rgb(0x2E83D1);
const PICK: Color32 = rgb(0xC0DDEB);
const PICK_LINE: Color32 = rgb(0x26A0DA);
const LIST_W: f32 = 216.0;
const SPLIT: f32 = 4.0;
const STEPS_W: f32 = 348.0;
/// The toolbar's end; the panes' headers start below its line.
const PANES_Y: f32 = 72.0;
/// A step line, and Consolas 13 px's whole-pixel advance.
const LINE_H: f32 = 17.0;
const ADV: f32 = 7.0;
/// The editor's line-number gutter.
const GUTTER: f32 = 48.0;
/// The Description area under the Actions list.
const DESC_H: f32 = 97.0;
/// Toolbar captions and pane titles. 🔸 VIS-07 deduces Segoe UI 11 px,
/// but its measured caption widths are 10 px Segoe UI's (11 px is about
/// 10 % wider), and so is the capture's text.
const CAPTION_PX: f32 = 10.0;
/// Rows of the script and action lists.
const ROW_H: f32 = 21.0;

/// FileMaker's palette group of favourite steps (Comment, If, Set Field,
/// Set Variable), shown first.
const FAVORITES: &[u16] = &[89, 68, 76, 141];

const fn rgb(hex: u32) -> Color32 {
    crate::chrome::rgb(hex)
}

/// A font and its family name for the visual tests.
type Font = (egui::FontId, &'static str);

fn segoe(px: f32) -> Font {
    (crate::chrome::font(px), "Segoe UI")
}

fn bold(ctx: &egui::Context, px: f32) -> Font {
    (crate::fonts::bold(ctx, px), "Segoe UI")
}

fn semibold(ctx: &egui::Context, px: f32) -> Font {
    (crate::fonts::semibold(ctx, px), crate::fonts::SEMIBOLD)
}

fn mono(ctx: &egui::Context, px: f32) -> Font {
    (crate::fonts::mono(ctx, px), "Consolas")
}

/// `s` laid out as the window draws it: `adv` per character for the
/// fixed-pitch script font; 12 px text with whole-pixel advances, smaller
/// text with the font's own (WPF's layout, VIS-07's captions).
fn galley(
    ui: &egui::Ui,
    s: &str,
    font: &egui::FontId,
    ink: Color32,
    adv: Option<f32>,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::default();
    ui.ctx().fonts_mut(|f| {
        let mut buf = [0; 4];
        for c in s.chars() {
            let w = f.glyph_width(font, c);
            let fmt = egui::TextFormat {
                font_id: font.clone(),
                color: ink,
                extra_letter_spacing: adv
                    .or((font.size >= 12.0).then_some(w.round()))
                    .map_or(0.0, |a| a - w),
                ..Default::default()
            };
            job.append(c.encode_utf8(&mut buf), 0.0, fmt);
        }
    });
    ui.painter().layout_job(job)
}

fn text_width(ui: &egui::Ui, s: &str, font: &Font) -> f32 {
    galley(ui, s, &font.0, Color32::BLACK, None)
        .size()
        .x
        .round()
}

/// `s` drawn in `r` (vertically centred) and named for screen readers and
/// the visual tests: a `Role::Label` run carries it as its value, other
/// roles as their label (what the tests click).
fn run(
    ui: &egui::Ui,
    r: Rect,
    s: &str,
    font: &Font,
    ink: Color32,
    adv: Option<f32>,
    role: egui::accesskit::Role,
) -> egui::Response {
    let id = ui
        .scope_id()
        .with(("ws_run", s, r.min.x as i32, r.min.y as i32));
    let sense = if role == egui::accesskit::Role::Label {
        Sense::hover()
    } else {
        Sense::click_and_drag()
    };
    let resp = ui.interact(r, id, sense);
    resp.widget_info(|| {
        if role == egui::accesskit::Role::Label {
            // A value only (a label's text would also be its name).
            let mut i = egui::WidgetInfo::new(egui::accesskit::Role::Paragraph);
            i.current_text_value = Some(s.to_owned());
            i
        } else {
            egui::WidgetInfo::labeled(role, true, s)
        }
    });
    let g = galley(ui, s, &font.0, ink, adv);
    let at = egui::pos2(r.left(), r.center().y - g.size().y / 2.0).round();
    ui.painter().galley(at, g, ink);
    crate::fonts::note(ui.ctx(), resp.id, font.1, font.0.size);
    resp
}

/// A 1 px horizontal line.
fn hline(p: &egui::Painter, x: impl Into<egui::Rangef>, y: f32, c: Color32) {
    p.rect_filled(Rect::from_x_y_ranges(x, y..=y + 1.0), 0.0, c);
}

/// A pane's 24 px header: the gradient, its line below, the title at 5 px
/// in Semibold 10 px, a region named `name` (95 px, as FileMaker's).
fn header(ui: &egui::Ui, r: Rect, title: &str, name: &str, dark: bool) {
    let p = ui.painter();
    let (top, bottom) = if dark {
        (rgb(0xFEFEFE), rgb(0xE1E1E1))
    } else {
        (Color32::WHITE, WIN)
    };
    crate::wpf::gradient(p, r.with_max_y(r.bottom() - 1.0), top, bottom);
    hline(p, r.x_range(), r.bottom() - 1.0, LINE);
    crate::chrome::region(ui, Rect::from_min_size(r.min, vec2(95.0, 24.0)), name);
    let t = Rect::from_min_size(r.min + vec2(5.0, 5.0), vec2(0.0, 12.0));
    let f = semibold(ui.ctx(), CAPTION_PX);
    let t = t.with_max_x(t.left() + text_width(ui, title, &f));
    run(
        ui,
        t,
        title,
        &f,
        TITLE_INK,
        None,
        egui::accesskit::Role::Label,
    );
}

/// A 16 px header button named `name`, drawn by `paint`.
fn small_button(
    ui: &egui::Ui,
    r: Rect,
    name: &str,
    enabled: bool,
    paint: impl FnOnce(&egui::Painter, Rect),
) -> bool {
    let look = crate::chrome::FLAT;
    crate::chrome::button(ui, r, name, enabled, look, |p, r, _| paint(p, r))
        .on_hover_text(name)
        .clicked()
}

/// A search box: its frame from `frame`, the magnifier, the text at `edit`.
fn search_box(ui: &mut egui::Ui, frame: Rect, edit: Rect, s: &mut String, name: &str) {
    let p = ui.painter();
    p.rect_filled(frame, 0.0, Color32::WHITE);
    p.rect_stroke(
        frame,
        0.0,
        Stroke::new(1.0, rgb(0xABADB3)),
        egui::StrokeKind::Inside,
    );
    let glass = Rect::from_min_size(
        egui::pos2(edit.left() - 15.0, edit.top() + 3.0),
        vec2(12.0, 12.0),
    );
    crate::chrome::glass(p, glass, rgb(0x666666));
    let id = ui.scope_id().with(("ws_search", name));
    let r = ui.put(
        edit,
        egui::TextEdit::singleline(s)
            .id(id)
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::symmetric(2, 1))
            .font(crate::chrome::font(12.0))
            .text_color(Color32::BLACK)
            .min_size(edit.size())
            .desired_width(edit.width() - 4.0),
    );
    let label = name.to_owned();
    ui.ctx()
        .accesskit_node_builder(r.id, |n| n.set_label(label));
    crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 12.0);
}

/// A ◢ (open) or ▷ (closed) group triangle in `r`.
fn triangle(p: &egui::Painter, r: Rect, open: bool) {
    let ink = rgb(0x949494);
    let pts = if open {
        vec![
            r.right_top() + vec2(-2.0, 2.0),
            r.right_bottom() - vec2(2.0, 2.0),
            r.left_bottom() + vec2(2.0, -2.0),
        ]
    } else {
        vec![
            r.left_top() + vec2(3.0, 1.0),
            r.left_bottom() + vec2(3.0, -1.0),
            egui::pos2(r.right() - 2.0, r.center().y),
        ]
    };
    p.add(egui::Shape::convex_polygon(pts, ink, Stroke::NONE));
}

/// The toolbar's 24 px icons.
fn tool_icon(p: &egui::Painter, key: &str, r: Rect, ink: Color32) {
    let c = r.center();
    let s = Stroke::new(1.0, ink);
    match key {
        "New Script" => {
            p.line_segment([c - vec2(7.0, 0.0), c + vec2(7.0, 0.0)], s);
            p.line_segment([c - vec2(0.0, 7.0), c + vec2(0.0, 7.0)], s);
        }
        "Run" => {
            let pts = vec![
                c + vec2(-4.0, -6.0),
                c + vec2(6.0, 0.0),
                c + vec2(-4.0, 6.0),
            ];
            p.add(egui::Shape::convex_polygon(pts, ink, Stroke::NONE));
        }
        "Debug" => {
            p.circle_filled(c + vec2(0.0, 1.5), 4.0, ink);
            p.circle_filled(c + vec2(0.0, -4.0), 2.5, ink);
            for dy in [-1.0, 2.0, 5.0] {
                p.line_segment([c + vec2(-7.0, dy), c + vec2(7.0, dy)], s);
            }
        }
        "Compatibility" => {
            let a = Rect::from_min_size(c + vec2(-7.0, -7.0), vec2(10.0, 10.0));
            let b = a.translate(vec2(4.0, 4.0));
            p.rect_filled(a, 0.0, ink);
            p.rect_filled(b, 0.0, WIN);
            p.rect_stroke(b, 0.0, s, egui::StrokeKind::Inside);
        }
        _ => {
            // The two pane toggles: a window with its left or right pane.
            let f = Rect::from_center_size(c, vec2(18.0, 16.0));
            p.rect_stroke(f, 0.0, Stroke::new(1.5, ink), egui::StrokeKind::Inside);
            let pane = if key == "Scripts" {
                f.with_max_x(f.left() + 6.0)
            } else {
                f.with_min_x(f.right() - 6.0)
            };
            p.rect_filled(pane, 0.0, ink);
        }
    }
}

impl Workspace {
    /// Draws the workspace window (its own OS window on desktop).
    pub fn ui(&mut self, ctx: &egui::Context, doc: &Doc) {
        if !self.open {
            return;
        }
        let mut open = true;
        let title = format!("{} ({})", tr("Script Workspace"), doc.name);
        crate::wpf::tool_window(ctx, KEY, &title, [1044.0, 641.0], &mut open, |ui| {
            // Ctrl+S in the workspace's own window saves the scripts.
            if self.dirty && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, egui::Key::S))
            {
                self.save = true;
            }
            self.clipboard(ui.ctx(), doc);
            self.window(ui, doc);
            // In the workspace's window.
            self.calc_dialog(ui.ctx(), doc);
            // Its OS window stays while the question is asked.
            if self.dirty
                && !ui.ctx().embed_viewports()
                && ui.input(|i| i.viewport().close_requested())
            {
                ui.ctx()
                    .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
            self.close_question(ui.ctx());
        });
        if !open {
            if self.dirty {
                self.ask_close = true;
            } else {
                self.open = false;
            }
        }
    }

    fn window(&mut self, ui: &mut egui::Ui, doc: &Doc) {
        let c = ui.max_rect();
        let (o, w, h) = (c.min, c.width(), c.height());
        let at = |r: [f32; 4]| crate::chrome::at(o, r);
        ui.painter().rect_filled(c, 0.0, WIN);
        self.menu_bar(ui, o);
        self.toolbar(ui, o, w);
        let script = self.selected.is_some();
        let list = !self.hide_list;
        let steps = !self.hide_steps && script;
        let left = if list { LIST_W + SPLIT } else { 0.0 };
        let right = if steps { STEPS_W + SPLIT } else { 0.0 };
        let p = ui.painter().clone();
        if list {
            p.rect_filled(at([LIST_W, PANES_Y, SPLIT, h - PANES_Y]), 0.0, LINE);
        }
        if steps {
            p.rect_filled(at([w - right, PANES_Y, SPLIT, h - PANES_Y]), 0.0, LINE);
        }
        // The pane clicked in has the focus (its header is darker).
        let panes = [
            (list, at([0.0, PANES_Y, LIST_W, h - PANES_Y])),
            (true, at([left, PANES_Y, w - left - right, h - PANES_Y])),
            (steps, at([w - STEPS_W, PANES_Y, STEPS_W, h - PANES_Y])),
        ];
        if let Some(pos) =
            ui.input(|i| i.pointer.press_origin().filter(|_| i.pointer.any_pressed()))
            && let Some(i) = panes.iter().position(|(on, r)| *on && r.contains(pos))
        {
            self.focus = i as u8;
        }
        if list {
            self.script_list(ui, panes[0].1);
        }
        self.editor(ui, panes[1].1, doc);
        if steps {
            self.palette(ui, panes[2].1);
        }
    }

    /// The window's own menu bar (17 px): Fichier, Edition, Affichage,
    /// Fenêtre, Aide, each its caption plus 6 px a side.
    fn menu_bar(&mut self, ui: &mut egui::Ui, o: egui::Pos2) {
        let w = ui.max_rect().width();
        ui.painter().rect_filled(
            crate::chrome::at(o, [0.0, 0.0, w, 17.0]),
            0.0,
            Color32::WHITE,
        );
        let font = segoe(12.0);
        let mut x = 0.0;
        for (i, key) in ["File", "Edit", "View", "Window", "Help"]
            .into_iter()
            .enumerate()
        {
            let s = tw(key);
            let r = crate::chrome::at(o, [x, 0.0, text_width(ui, s, &font) + 14.0, 17.0]);
            x += r.width();
            let resp = ui.interact(r, ui.scope_id().with(("ws_menu", key)), Sense::click());
            // The caption as the menu's value: the main window's menus
            // have the same names.
            resp.widget_info(|| {
                let mut i = egui::WidgetInfo::new(egui::accesskit::Role::MenuItem);
                i.current_text_value = Some(s.to_owned());
                i
            });
            crate::fonts::note(ui.ctx(), resp.id, font.1, 12.0);
            if resp.hovered() {
                ui.painter().rect_filled(r, 0.0, rgb(0xE5F3FF));
            }
            let g = galley(ui, s, &font.0, rgb(0x212121), None);
            let at = egui::pos2(r.left() + 7.0, r.center().y - g.size().y / 2.0).round();
            ui.painter().galley(at, g, rgb(0x212121));
            egui::Popup::menu(&resp).show(|ui| match i {
                0 => self.file_menu(ui),
                1 => self.edit_menu(ui),
                2 => {
                    ui.checkbox(&mut self.hide_list, tw("Hide Scripts Pane"));
                    ui.checkbox(&mut self.hide_steps, tw("Hide Steps Pane"));
                }
                _ => {
                    ui.label(tr("Script Workspace"));
                }
            });
        }
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr("New Script")).clicked() {
            self.new_script();
        }
        if ui.button(tw("New Folder")).clicked() {
            self.new_folder();
        }
        if ui
            .add_enabled(self.dirty, egui::Button::new(tr("Save")))
            .clicked()
        {
            self.save = true;
        }
        if ui
            .add_enabled(self.selected.is_some(), egui::Button::new(tr("Run")))
            .clicked()
        {
            self.save = self.dirty;
            self.run = self.selected;
        }
    }

    fn edit_menu(&mut self, ui: &mut egui::Ui) {
        let has = self.selected.is_some();
        if ui
            .add_enabled(has, egui::Button::new(tr("Rename")))
            .clicked()
            && let Some(s) = self.script_mut()
        {
            let r = (s.id, s.name.clone());
            self.rename = Some(r);
            self.rename_focus = true;
        }
        if ui
            .add_enabled(has, egui::Button::new(tr("Delete Script")))
            .clicked()
        {
            self.delete_script();
        }
        if ui
            .add_enabled(has, egui::Button::new(tr("Move Up")))
            .clicked()
        {
            self.move_script(true);
        }
        if ui
            .add_enabled(has, egui::Button::new(tr("Move Down")))
            .clicked()
        {
            self.move_script(false);
        }
    }

    /// New Script, Run and Debug at the left; Compatibility and the two
    /// pane toggles at the right, 10 px from the edge: 70 px buttons (the
    /// first 76), the icon above an 11 px caption.
    fn toolbar(&mut self, ui: &mut egui::Ui, o: egui::Pos2, w: f32) {
        hline(ui.painter(), o.x..=o.x + w, o.y + PANES_Y - 1.0, LINE);
        let has = self.selected.is_some();
        let tools = [
            ("New Script", 10.0, 76.0, true, false),
            ("Run", 90.0, 70.0, has, false),
            ("Debug", 165.0, 70.0, has, false),
            ("Compatibility", w - 220.0, 70.0, true, false),
            ("Scripts", w - 150.0, 70.0, true, !self.hide_list),
            ("Steps", w - 80.0, 70.0, true, !self.hide_steps),
        ];
        let font = segoe(CAPTION_PX);
        for (key, x, bw, enabled, on) in tools {
            let r = crate::chrome::at(o, [x, 25.0, bw, 40.0]);
            let name = tw(key);
            let ink = if on {
                PANE_ON
            } else if enabled {
                GLYPH
            } else {
                rgb(0xB4B4B4)
            };
            let icon = Rect::from_min_size(
                egui::pos2(r.center().x - 12.0, r.top() + 1.0),
                vec2(24.0, 24.0),
            );
            let resp =
                crate::chrome::button(ui, r, name, enabled, crate::chrome::FLAT, |p, _, _| {
                    tool_icon(p, key, icon, ink);
                });
            let cw = text_width(ui, name, &font);
            let cap = Rect::from_min_size(
                egui::pos2((r.center().x - cw / 2.0).round(), r.top() + 25.0),
                vec2(cw, 12.0),
            );
            let ink = if enabled {
                Color32::BLACK
            } else {
                rgb(0x838383)
            };
            run(
                ui,
                cap,
                name,
                &font,
                ink,
                None,
                egui::accesskit::Role::Label,
            );
            if !resp.on_hover_text(name).clicked() {
                continue;
            }
            match key {
                "New Script" => self.new_script(),
                "Run" | "Debug" => {
                    self.save = self.dirty;
                    self.run = self.selected;
                    self.debug = key == "Debug";
                }
                "Scripts" => self.hide_list = !self.hide_list,
                "Steps" => self.hide_steps = !self.hide_steps,
                // ponytail: no compatibility view (every step is shown as
                // available on Windows).
                _ => {}
            }
        }
    }

    /// The script list: header with Include in Menu, New Folder and New
    /// Separator; the search box; rows of 21 px.
    fn script_list(&mut self, ui: &mut egui::Ui, pane: Rect) {
        let o = pane.min;
        let at = |r: [f32; 4]| crate::chrome::at(o, r);
        let w = pane.width();
        header(
            ui,
            at([0.0, 0.0, w, 24.0]),
            if french() { "Script" } else { "Scripts" },
            tw("Scripts pane header"),
            self.focus == 0,
        );
        small_button(
            ui,
            at([147.0, 4.0, 16.0, 16.0]),
            tw("Include in Menu"),
            true,
            |p, r| {
                let d = r.shrink(2.0);
                p.rect_filled(d, 0.0, rgb(0x2786EA));
                for k in 0..3 {
                    hline(
                        p,
                        d.left() + 2.0..=d.right() - 2.0,
                        d.top() + 3.0 + 3.0 * k as f32,
                        rgb(0xF3F3F3),
                    );
                }
            },
        );
        if small_button(
            ui,
            at([172.0, 4.0, 16.0, 16.0]),
            tw("New Folder"),
            true,
            |p, r| {
                let d = r.shrink(2.0);
                p.rect_stroke(d, 0.0, Stroke::new(1.0, GLYPH), egui::StrokeKind::Inside);
                let c = d.center() + vec2(0.0, 1.0);
                let s = Stroke::new(1.0, GLYPH);
                p.line_segment([c - vec2(3.0, 0.0), c + vec2(3.0, 0.0)], s);
                p.line_segment([c - vec2(0.0, 3.0), c + vec2(0.0, 3.0)], s);
            },
        ) {
            self.new_folder();
        }
        if small_button(
            ui,
            at([197.0, 4.0, 16.0, 16.0]),
            tw("New Separator"),
            true,
            |p, r| {
                for k in 0..3 {
                    hline(
                        p,
                        r.left() + 1.0..=r.right() - 1.0,
                        r.top() + 3.0 + 4.0 * k as f32,
                        GLYPH,
                    );
                }
            },
        ) {
            self.new_separator();
        }
        let mut q = std::mem::take(&mut self.script_search);
        search_box(
            ui,
            at([6.0, 30.0, w - 11.0, 23.0]),
            at([27.0, 33.0, w - 48.0, 19.0]),
            &mut q,
            tw("Search Scripts"),
        );
        self.script_search = q;
        let list = at([0.0, 57.0, w, pane.height() - 57.0]);
        let q = self.script_search.to_lowercase();
        // Visible rows: (depth, index); folders' end markers and the
        // contents of closed folders are not rows.
        let mut rows = Vec::new();
        let mut depth = 0usize;
        let mut hidden_from: Option<usize> = None;
        for (i, s) in self.scripts.iter().enumerate() {
            if s.options & 2 != 0 && !s.is_folder() && s.name != "-" {
                depth = depth.saturating_sub(1);
                if hidden_from == Some(depth) {
                    hidden_from = None;
                }
                continue;
            }
            if hidden_from.is_none() && (q.is_empty() || s.name.to_lowercase().contains(&q)) {
                rows.push((depth, i));
            }
            if s.is_folder() {
                if hidden_from.is_none() && self.collapsed.contains(&s.id) {
                    hidden_from = Some(depth);
                }
                depth += 1;
            }
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list.intersect(ui.clip_rect()));
        let (mut pick, mut toggle, mut renamed, mut run_id, mut rename) =
            (None, None, None, None, None);
        let mut in_menu = None;
        egui::ScrollArea::vertical()
            .id_salt("ws_script_list")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let (all, _) = ui.allocate_exact_size(
                    vec2(list.width(), 2.0 + ROW_H * rows.len() as f32),
                    Sense::hover(),
                );
                let font = segoe(12.0);
                for (k, &(depth, i)) in rows.iter().enumerate() {
                    let s = &self.scripts[i];
                    let row = Rect::from_min_size(
                        all.min + vec2(1.0, 1.0 + ROW_H * k as f32),
                        vec2(list.width() - 2.0, ROW_H),
                    );
                    let x = row.left() + 14.0 * depth as f32;
                    if s.name == "-" && !s.is_folder() {
                        hline(
                            ui.painter(),
                            x + 10.0..=row.right() - 6.0,
                            row.center().y,
                            LINE,
                        );
                        let r =
                            ui.interact(row, ui.scope_id().with(("ws_sep", s.id)), Sense::click());
                        if r.clicked() {
                            pick = Some(s.id);
                        }
                        continue;
                    }
                    let selected = self.selected == Some(s.id);
                    if selected {
                        ui.painter().rect_filled(row, 0.0, PICK);
                        ui.painter().rect_stroke(
                            row,
                            0.0,
                            Stroke::new(1.0, PICK_LINE),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let whole =
                        ui.interact(row, ui.scope_id().with(("ws_row", s.id)), Sense::click());
                    let name_r = Rect::from_min_max(
                        egui::pos2(x + 60.0, row.top() + 3.0),
                        egui::pos2(row.right() - 5.0, row.top() + 18.0),
                    );
                    if s.is_folder() {
                        let open = !self.collapsed.contains(&s.id);
                        let tr_r = Rect::from_min_size(
                            egui::pos2(x + 12.0, row.top() + 6.0),
                            vec2(10.0, 10.0),
                        );
                        triangle(ui.painter(), tr_r, open);
                        let f = Rect::from_min_size(
                            egui::pos2(x + 42.0, row.top() + 5.0),
                            vec2(14.0, 11.0),
                        );
                        ui.painter().rect_stroke(
                            f,
                            1.0,
                            Stroke::new(1.0, rgb(0x878888)),
                            egui::StrokeKind::Inside,
                        );
                        let t = ui.interact(
                            tr_r.expand(3.0),
                            ui.scope_id().with(("ws_fold", s.id)),
                            Sense::click(),
                        );
                        if t.clicked() {
                            toggle = Some(s.id);
                        }
                    } else {
                        // Include in Menu: cleared, the script's `F0` gets
                        // `…08` (SCR-01 §2.1).
                        let b = Rect::from_min_size(
                            egui::pos2(x + 10.0, row.top() + 3.0),
                            vec2(16.0, 15.0),
                        );
                        let label = tw("Include in Menu box");
                        let r = ui.interact(
                            b,
                            ui.scope_id().with(("bc_region", label, s.id)),
                            Sense::click(),
                        );
                        r.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::Role::CheckBox,
                                true,
                                s.in_menu(),
                                label,
                            )
                        });
                        if r.clicked() {
                            in_menu = Some(s.id);
                        }
                        let bx = Rect::from_min_size(b.min + vec2(1.0, 1.0), vec2(13.0, 13.0));
                        ui.painter().rect_filled(bx, 0.0, Color32::WHITE);
                        ui.painter().rect_stroke(
                            bx,
                            0.0,
                            Stroke::new(1.0, rgb(0x333333)),
                            egui::StrokeKind::Inside,
                        );
                        if s.in_menu() {
                            ui.painter().add(egui::Shape::line(
                                vec![
                                    bx.min + vec2(3.0, 6.5),
                                    bx.min + vec2(5.5, 9.0),
                                    bx.min + vec2(10.0, 3.5),
                                ],
                                Stroke::new(1.5, rgb(0x212121)),
                            ));
                        }
                        let ic = Rect::from_min_size(
                            egui::pos2(x + 42.0, row.top() + 3.0),
                            vec2(16.0, 16.0),
                        );
                        let st = Stroke::new(1.5, rgb(0x878888));
                        ui.painter().line_segment(
                            [
                                ic.left_bottom() + vec2(4.0, -3.0),
                                ic.right_top() + vec2(-4.0, 3.0),
                            ],
                            st,
                        );
                        ui.painter().line_segment(
                            [
                                ic.left_bottom() + vec2(8.0, -3.0),
                                ic.right_top() + vec2(0.0, 3.0),
                            ],
                            st,
                        );
                    }
                    if let Some((rid, buf)) = self.rename.as_mut().filter(|r| r.0 == s.id) {
                        let r = ui.put(
                            name_r.expand2(vec2(2.0, 2.0)),
                            egui::TextEdit::singleline(buf).font(crate::chrome::font(12.0)),
                        );
                        if std::mem::take(&mut self.rename_focus) {
                            r.request_focus();
                        }
                        if r.lost_focus() {
                            renamed = Some((*rid, buf.clone()));
                        }
                        continue;
                    }
                    let f = if s.is_folder() {
                        bold(ui.ctx(), 12.0)
                    } else {
                        font.clone()
                    };
                    let r = run(
                        ui,
                        name_r,
                        &s.name,
                        &f,
                        Color32::BLACK,
                        None,
                        egui::accesskit::Role::Button,
                    );
                    if r.clicked() || whole.clicked() {
                        pick = Some(s.id);
                    }
                    if r.double_clicked() || whole.double_clicked() {
                        rename = Some((s.id, s.name.clone()));
                    }
                    if !s.is_folder() {
                        whole.union(r).context_menu(|ui| {
                            if ui.button(tr("Run")).clicked() {
                                run_id = Some(s.id);
                            }
                        });
                    }
                }
            });
        if let Some(id) = toggle
            && !self.collapsed.remove(&id)
        {
            self.collapsed.insert(id);
        }
        if let Some(s) = in_menu.and_then(|id| self.scripts.iter_mut().find(|s| s.id == id)) {
            s.options ^= Script::HIDDEN;
            self.changed();
        }
        if let Some(id) = pick {
            if self.selected != Some(id) {
                self.select_step(None);
            }
            self.selected = Some(id);
        }
        if let Some(r) = rename {
            self.rename = Some(r);
            self.rename_focus = true;
        }
        if let Some(id) = run_id {
            // Like Run: the edited version runs.
            self.save = self.dirty;
            self.run = Some(id);
        }
        if let Some((id, name)) = renamed {
            self.rename = None;
            let name = name.trim().to_string();
            if let Some(s) = self.scripts.iter_mut().find(|s| s.id == id)
                && !name.is_empty()
                && s.name != name
            {
                s.name = name;
                self.dirty = true;
            }
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete))
            && self.focus == 0
            && self.rename.is_none()
            && !ui.ctx().egui_wants_keyboard_input()
        {
            self.delete_script();
        }
    }

    /// A separator « - » after the selection.
    fn new_separator(&mut self) {
        let id = self.scripts.iter().map(|s| s.id).max().unwrap_or(0) + 1;
        let at = self
            .selected
            .and_then(|s| self.scripts.iter().position(|x| x.id == s))
            .map_or(self.scripts.len(), |i| self.block_end(i) + 1);
        self.scripts.insert(
            at,
            Script {
                id,
                name: "-".into(),
                options: 0,
                steps: Vec::new(),
            },
        );
        self.changed();
    }

    /// The editor: the script's tab, its numbered step lines (17 px,
    /// Consolas 13 px, text 7 px after the 48 px gutter), and below them
    /// the selected step's options.
    fn editor(&mut self, ui: &mut egui::Ui, pane: Rect, doc: &Doc) {
        let p = ui.painter().clone();
        let o = pane.min;
        let at = |r: [f32; 4]| crate::chrome::at(o, r);
        let w = pane.width();
        let tab = at([0.0, 0.0, w, 24.0]);
        crate::wpf::gradient(
            &p,
            tab.with_max_y(tab.bottom() - 1.0),
            rgb(0xDDDDDD),
            rgb(0xD1D1D1),
        );
        hline(&p, tab.x_range(), tab.bottom() - 1.0, LINE);
        crate::chrome::region(ui, tab, tw("Script tab bar"));
        let body = at([0.0, 24.0, w, pane.height() - 24.0]);
        crate::chrome::region(ui, body, tw("Script editing area"));
        let Some(sel) = self.selected else {
            p.rect_filled(body, 0.0, rgb(0xE6E6E6));
            let f = segoe(12.0);
            let s = tr("No script selected");
            let tw_ = text_width(ui, s, &f);
            let r = Rect::from_center_size(body.center(), vec2(tw_, 15.0));
            run(
                ui,
                r,
                s,
                &f,
                rgb(0x838383),
                None,
                egui::accesskit::Role::Label,
            );
            return;
        };
        let Some(script) = self.scripts.iter().find(|s| s.id == sel) else {
            return;
        };
        let names = Names {
            db: &doc.db,
            scripts: &self.scripts,
        };
        let texts = self.step_texts(&names);
        // The tab: the eye (preview) and the script's name.
        let eye = at([5.0, 5.0, 15.0, 15.0]);
        small_button(ui, eye, tw("Eye"), true, |p, r| {
            let c = r.center();
            p.add(egui::Shape::ellipse_filled(
                c,
                vec2(6.5, 4.0),
                rgb(0x525252),
            ));
            p.circle_filled(c, 2.0, rgb(0xD4D4D4));
        });
        let name = format!("{}{}", script.name, if self.dirty { "*" } else { "" });
        let folder = script.is_folder();
        run(
            ui,
            at([25.0, 4.0, w - 42.0, 15.0]),
            &name,
            &segoe(12.0),
            Color32::BLACK,
            None,
            egui::accesskit::Role::Label,
        );
        let params = self.step.is_some_and(|i| i < texts.len());
        let params_h = if params { 230.0 } else { 0.0 };
        let lines = body.with_max_y(body.bottom() - params_h);
        p.rect_filled(lines, 0.0, Color32::WHITE);
        p.rect_filled(
            lines.with_max_x(lines.left() + GUTTER - 1.0),
            0.0,
            rgb(0xF0F0F0),
        );
        if folder {
            return;
        }
        let n = texts.len();
        let cur = self.step.filter(|i| *i < n);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(lines));
        child.set_clip_rect(lines.intersect(ui.clip_rect()));
        let (mut clicked, mut moved, mut bp) = (None, None, None);
        let ctx = ui.ctx().clone();
        let (step_font, num_font) = (mono(&ctx, 13.0), mono(&ctx, 11.0));
        egui::ScrollArea::both()
            .id_salt("ws_steps")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                // IO-05 I11: an ODBC import fits the pane's width.
                let cells = ((lines.width() - GUTTER) / ADV).max(0.0) as usize;
                let rows: Vec<Vec<String>> = texts
                    .iter()
                    .map(|(indent, t, _, _, q)| match q {
                        Some(q) => wrap_odbc(t, q, cells.saturating_sub(4 * indent)),
                        None => vec![t.clone()],
                    })
                    .collect();
                let longest = texts
                    .iter()
                    .zip(&rows)
                    .flat_map(|(t, r)| r.iter().map(|r| r.chars().count() + 4 * t.0))
                    .max()
                    .unwrap_or(0);
                let total: usize = rows.iter().map(Vec::len).sum();
                let (all, _) = ui.allocate_exact_size(
                    vec2(
                        lines.width().max(GUTTER + ADV * (longest + 4) as f32),
                        LINE_H * (total as f32 + 1.0),
                    ),
                    Sense::hover(),
                );
                let mut top = 0usize;
                for (i, ((indent, t, enabled, comment, _), rows)) in
                    texts.iter().zip(&rows).enumerate()
                {
                    let y = all.top() + LINE_H * top as f32;
                    top += rows.len();
                    let line_h = LINE_H * rows.len() as f32;
                    let line =
                        Rect::from_min_size(egui::pos2(all.left(), y), vec2(all.width(), line_h));
                    let lr = ui.interact(
                        line,
                        ui.scope_id().with(("ws_line", sel, i)),
                        Sense::click_and_drag(),
                    );
                    lr.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::accesskit::Role::Row,
                            true,
                            format!("{} {}", tw("Line"), i + 1),
                        )
                    });
                    if cur == Some(i) {
                        ui.painter()
                            .rect_filled(line.with_min_x(line.left() + GUTTER), 0.0, PICK);
                    }
                    // The gutter: a click sets or clears a breakpoint.
                    let gut = Rect::from_min_size(
                        egui::pos2(line.left() - 2.0, y + 1.0),
                        vec2(28.0, 13.0),
                    );
                    let g = ui.interact(
                        gut,
                        ui.scope_id().with(("ws_gutter", sel, i)),
                        Sense::click(),
                    );
                    g.widget_info(|| {
                        egui::WidgetInfo::labeled(
                            egui::accesskit::Role::Button,
                            true,
                            tw("Line number gutter"),
                        )
                    });
                    if self.breakpoints.contains(&(sel, i)) {
                        ui.painter().rect_filled(
                            Rect::from_min_max(
                                egui::pos2(line.left() + 4.0, y + 1.0),
                                egui::pos2(line.left() + GUTTER - 4.0, y + 15.0),
                            ),
                            2.0,
                            rgb(0xD83B3B),
                        );
                    }
                    if g.clicked() {
                        bp = Some(i);
                    }
                    let num = (i + 1).to_string();
                    let nw = num.chars().count() as f32 * 6.0;
                    run(
                        ui,
                        Rect::from_min_size(
                            egui::pos2(line.left() + 26.0 - nw, y + 1.0),
                            vec2(nw, 13.0),
                        ),
                        &num,
                        &num_font,
                        rgb(0x666666),
                        Some(6.0),
                        egui::accesskit::Role::Label,
                    );
                    let ink = if !enabled {
                        rgb(0xA0A0A0)
                    } else if *comment {
                        rgb(0x287828)
                    } else {
                        Color32::BLACK
                    };
                    let x0 = line.left() + GUTTER + ADV * (4 * indent) as f32;
                    let widest = rows.iter().map(|r| line_cells(r)).max().unwrap_or(0);
                    let tr_ =
                        Rect::from_min_size(egui::pos2(x0, y), vec2(ADV * widest as f32, line_h));
                    let resp = ui.interact(
                        tr_,
                        ui.scope_id().with(("ws_step", sel, i)),
                        Sense::click_and_drag(),
                    );
                    // The whole text, whatever is shown (IO-05 I11).
                    resp.widget_info(|| {
                        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, t)
                    });
                    crate::fonts::note(ui.ctx(), resp.id, step_font.1, 13.0);
                    // Each row's first character, in the shown text.
                    let mut starts = vec![];
                    let mut at = 0;
                    for (r, row) in rows.iter().enumerate() {
                        let gl = galley(ui, row, &step_font.0, ink, Some(ADV));
                        let ry = y + LINE_H * r as f32;
                        let ty = (ry + (LINE_H - gl.size().y) / 2.0).round();
                        ui.painter().galley(egui::pos2(x0 + ADV, ty), gl, ink);
                        starts.push(at);
                        at += row.chars().count();
                    }
                    let shown = rows.concat();
                    // The options' values are links: after « : », else the
                    // whole bracketed option.
                    for (a, b) in links(&shown) {
                        let s: String = shown.chars().skip(a).take(b - a).collect();
                        let r = starts.iter().rposition(|&st| st <= a).unwrap_or(0);
                        let col = a - starts[r];
                        let r = Rect::from_min_size(
                            egui::pos2(x0 + ADV * (col + 1) as f32, y + LINE_H * r as f32),
                            vec2(ADV * (b - a) as f32, 15.0),
                        );
                        let l = ui.interact(
                            r,
                            ui.scope_id().with(("ws_link", sel, i, a)),
                            Sense::click(),
                        );
                        l.widget_info(|| {
                            let mut w = egui::WidgetInfo::new(egui::accesskit::Role::Link);
                            w.current_text_value = Some(s.clone());
                            w
                        });
                        crate::fonts::note(ui.ctx(), l.id, step_font.1, 13.0);
                        if l.clicked() {
                            clicked = Some(i);
                        }
                    }
                    for r in [&lr, &resp] {
                        if r.clicked() {
                            clicked = Some(i);
                        }
                        if r.drag_started() {
                            r.dnd_set_drag_payload(i);
                        }
                        if let Some(from) = r.dnd_release_payload::<usize>() {
                            moved = Some((*from, i));
                        }
                    }
                }
                if texts.is_empty() {
                    let f = segoe(12.0);
                    let s = tr("Add steps from the list on the right");
                    let r = Rect::from_min_size(
                        all.min + vec2(GUTTER + ADV, 1.0),
                        vec2(text_width(ui, s, &f), 15.0),
                    );
                    run(
                        ui,
                        r,
                        s,
                        &f,
                        rgb(0x8C8C8C),
                        None,
                        egui::accesskit::Role::Label,
                    );
                }
            });
        if let Some(i) = bp
            && !self.breakpoints.remove(&(sel, i))
        {
            self.breakpoints.insert((sel, i));
        }
        if let Some(i) = clicked {
            self.select_step(Some(i));
        }
        if let Some((from, to)) = moved
            && from != to
        {
            self.move_step(from, to);
        }
        if ui.input(|i| i.key_pressed(egui::Key::Delete))
            && self.focus == 1
            && !ui.ctx().egui_wants_keyboard_input()
            && let Some(i) = cur
        {
            self.delete_step(i);
        }
        if params {
            let r = body.with_min_y(body.bottom() - params_h);
            hline(&p, r.x_range(), r.top(), LINE);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(6.0)));
            child.set_clip_rect(r.intersect(ui.clip_rect()));
            self.step_tools(&mut child, n);
            self.params(&mut child, doc);
        }
    }

    /// The selected step's buttons, above its options.
    fn step_tools(&mut self, ui: &mut egui::Ui, n: usize) {
        let Some(i) = self.step.filter(|i| *i < n) else {
            return;
        };
        ui.horizontal(|ui| {
            if ui
                .add_enabled(i > 0, egui::Button::new("\u{2191}"))
                .on_hover_text(tr("Move Up"))
                .clicked()
            {
                self.move_step(i, i - 1);
            }
            if ui
                .add_enabled(i + 1 < n, egui::Button::new("\u{2193}"))
                .on_hover_text(tr("Move Down"))
                .clicked()
            {
                self.move_step(i, i + 1);
            }
            if ui.button(tr("Duplicate")).clicked()
                && let Some(s) = self.script_mut()
            {
                let st = s.steps[i].clone();
                s.steps.insert(i + 1, st);
                self.select_step(Some(i + 1));
                self.changed();
            }
            if ui.button(tr("Disable/Enable")).clicked()
                && let Some(s) = self.script_mut()
            {
                s.steps[i].enabled = !s.steps[i].enabled;
                self.changed();
            }
            if ui.button(tr("Delete")).clicked() {
                self.delete_step(i);
            }
        });
    }

    /// The Actions pane: header with Favorites and the A–Z sort, the
    /// search box, the steps by group (21 px rows, the list clipped by
    /// the Description area), then Description.
    fn palette(&mut self, ui: &mut egui::Ui, pane: Rect) {
        let o = pane.min;
        let at = |r: [f32; 4]| crate::chrome::at(o, r);
        let (w, h) = (pane.width(), pane.height());
        header(
            ui,
            at([0.0, 0.0, w, 24.0]),
            tr("Steps"),
            tw("Steps pane header"),
            self.focus == 2,
        );
        small_button(
            ui,
            at([w - 42.0, 4.0, 16.0, 16.0]),
            tw("Favorites"),
            true,
            |p, r| {
                let c = r.center();
                let pts: Vec<egui::Pos2> = (0..10)
                    .map(|k| {
                        let a =
                            -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
                        let rad = if k % 2 == 0 { 7.0 } else { 3.0 };
                        c + rad * vec2(a.cos(), a.sin())
                    })
                    .collect();
                for k in 0..10 {
                    p.add(egui::Shape::convex_polygon(
                        vec![c, pts[k], pts[(k + 1) % 10]],
                        rgb(0xCBCBCB),
                        Stroke::NONE,
                    ));
                }
            },
        );
        if small_button(
            ui,
            at([w - 20.0, 4.0, 16.0, 16.0]),
            tw("Sort Steps"),
            true,
            |p, r| {
                let s = Stroke::new(1.0, rgb(0x757575));
                let x = r.left() + 4.0;
                p.line_segment(
                    [
                        egui::pos2(x, r.top() + 2.0),
                        egui::pos2(x, r.bottom() - 2.0),
                    ],
                    s,
                );
                p.line_segment(
                    [
                        egui::pos2(x - 3.0, r.bottom() - 5.0),
                        egui::pos2(x, r.bottom() - 2.0),
                    ],
                    s,
                );
                p.line_segment(
                    [
                        egui::pos2(x + 3.0, r.bottom() - 5.0),
                        egui::pos2(x, r.bottom() - 2.0),
                    ],
                    s,
                );
                for (k, c) in ["a", "z"].iter().enumerate() {
                    p.text(
                        egui::pos2(r.right() - 4.0, r.top() + 4.0 + 7.0 * k as f32),
                        egui::Align2::CENTER_CENTER,
                        c,
                        egui::FontId::proportional(8.0),
                        rgb(0x757575),
                    );
                }
            },
        ) {
            self.flat = !self.flat;
        }
        let mut q = std::mem::take(&mut self.search);
        search_box(
            ui,
            at([4.0, 30.0, w - 9.0, 23.0]),
            at([25.0, 33.0, 298.0f32.min(w - 50.0), 19.0]),
            &mut q,
            tw("Find Step"),
        );
        self.search = q;
        let desc = h - DESC_H;
        let list = at([0.0, 57.0, w, desc - 57.0]);
        let q = self.search.to_lowercase();
        let found =
            |i: &u16| step_label(*i).is_some_and(|n| q.is_empty() || n.to_lowercase().contains(&q));
        // Groups: Favorites, FileMaker's categories, then the rest.
        let listed: BTreeSet<u16> = CATEGORIES
            .iter()
            .flat_map(|c| c.1.iter().copied())
            .collect();
        let rest: Vec<u16> = (1..=247u16).filter(|i| !listed.contains(i)).collect();
        let mut groups: Vec<(&'static str, Vec<u16>)> = vec![("Favorites", FAVORITES.to_vec())];
        groups.extend(CATEGORIES.iter().map(|(c, ids)| (*c, ids.to_vec())));
        groups.push(("Other", rest));
        if self.flat {
            let mut all: Vec<u16> = (1..=247u16).filter(|i| step_label(*i).is_some()).collect();
            all.sort_by_key(|i| sort_key(step_label(*i).unwrap_or_default()));
            groups = vec![("", all)];
        }
        let mut rows: Vec<(Option<&'static str>, u16)> = Vec::new();
        for (g, mut ids) in groups {
            ids.retain(found);
            if ids.is_empty() {
                continue;
            }
            // Favorites keep their order.
            if g != "Favorites" {
                ids.sort_by_key(|i| sort_key(step_label(*i).unwrap_or_default()));
            }
            let open = !q.is_empty()
                || g.is_empty()
                || (matches!(g, "Favorites" | "Control") != self.toggled.contains(g));
            if !g.is_empty() {
                rows.push((Some(g), 0));
            }
            if open {
                rows.extend(ids.into_iter().map(|i| (None, i)));
            }
        }
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list));
        child.set_clip_rect(list.intersect(ui.clip_rect()));
        {
            let s = &mut child.style_mut().spacing.scroll;
            *s = egui::style::ScrollStyle::solid();
            s.bar_width = 17.0;
            s.bar_inner_margin = 0.0;
            s.bar_outer_margin = 0.0;
        }
        let (mut add, mut toggle, mut hover) = (None, None, None);
        egui::ScrollArea::vertical()
            .id_salt("ws_palette")
            .auto_shrink([false, false])
            .show(&mut child, |ui| {
                let (all, _) = ui.allocate_exact_size(
                    vec2(list.width() - 17.0, 2.0 + ROW_H * rows.len() as f32),
                    Sense::hover(),
                );
                let font = segoe(12.0);
                let visible = ui.clip_rect();
                for (k, (g, i)) in rows.iter().enumerate() {
                    let row = Rect::from_min_size(
                        all.min + vec2(0.0, 2.0 + ROW_H * k as f32),
                        vec2(all.width(), ROW_H),
                    );
                    if !visible.intersects(row) {
                        continue;
                    }
                    if let Some(g) = g {
                        let name = tw(g);
                        let whole = ui.interact(
                            row,
                            ui.scope_id().with(("ws_group_row", *g)),
                            Sense::click(),
                        );
                        let open = rows.get(k + 1).is_some_and(|r| r.0.is_none());
                        let t = Rect::from_min_size(row.min + vec2(6.0, 5.0), vec2(10.0, 10.0));
                        triangle(ui.painter(), t, open);
                        let b =
                            ui.interact(t, ui.scope_id().with(("ws_group", *g)), Sense::click());
                        b.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, true, name)
                        });
                        let r = run(
                            ui,
                            Rect::from_min_size(row.min + vec2(18.0, 3.0), vec2(348.0, 15.0)),
                            name,
                            &font,
                            Color32::BLACK,
                            None,
                            egui::accesskit::Role::Label,
                        );
                        if b.clicked() || r.clicked() || whole.clicked() {
                            toggle = Some(*g);
                        }
                        continue;
                    }
                    let Some(n) = step_label(*i) else { continue };
                    let x = if self.flat { 18.0 } else { 32.0 };
                    let r = run(
                        ui,
                        Rect::from_min_size(row.min + vec2(x, 3.0), vec2(320.0, 15.0)),
                        n,
                        &font,
                        Color32::BLACK,
                        None,
                        egui::accesskit::Role::Button,
                    );
                    if r.hovered() {
                        hover = Some(*i);
                        ui.painter()
                            .rect_filled(row, 0.0, rgb(0xE5F3FB).gamma_multiply(0.5));
                    }
                    if r.clicked() {
                        add = Some(*i);
                    }
                }
            });
        if let Some(g) = toggle
            && !self.toggled.remove(g)
        {
            self.toggled.insert(g);
        }
        if let Some(i) = add {
            self.add_step(i);
        }
        // Description: the hovered step's, where the specs quote one.
        header(
            ui,
            at([0.0, desc, w, 24.0]),
            tw("Description"),
            tw("Description pane header"),
            false,
        );
        small_button(
            ui,
            at([w - 20.0, desc + 4.0, 16.0, 16.0]),
            tw("Step Help"),
            false,
            |p, r| {
                p.circle_filled(r.center(), 7.0, rgb(0xADADAD));
                p.text(
                    r.center(),
                    egui::Align2::CENTER_CENTER,
                    "?",
                    egui::FontId::proportional(10.0),
                    Color32::WHITE,
                );
            },
        );
        let area = at([0.0, desc + 24.0, w, DESC_H - 24.0]);
        ui.painter().rect_filled(area, 0.0, rgb(0xF0F0F0));
        if let Some(d) = hover.and_then(step_description) {
            ui.put(area.shrink(6.0), egui::Label::new(d).wrap());
            return;
        }
        let f = segoe(12.0);
        let s = tw("No description");
        let r = Rect::from_center_size(area.center(), vec2(text_width(ui, s, &f), 15.0));
        run(
            ui,
            r,
            s,
            &f,
            rgb(0xCECFD9),
            None,
            egui::accesskit::Role::Label,
        );
    }
}

/// The Actions list's description of step `id` (REC-07 v1.5 §2.11
/// quotes Open Transaction's; the others have none yet).
fn step_description(id: u16) -> Option<&'static str> {
    (id == id::OPEN_TRANSACTION).then(|| {
        if french() {
            "Démarre une transaction; les modifications d'enregistrement qui suivent sont conservées dans la transaction jusqu'à ce qu'une action de script Valider la transaction ou Annuler la transaction soit exécutée."
        } else {
            "Starts a transaction; the record changes that follow are kept in the transaction until a Commit Transaction or Revert Transaction script step runs."
        }
    })
}

/// A step line's width in 7 px character cells (VIS-07 v1.2, VIS-61
/// v1.1): the leading space, the text (its option links included) and a
/// trailing space, which FileMaker leaves out when the line ends with an
/// option link filling its whole bracket (« [Premièr(e)] »).
// ponytail: the trailing-space rule is read off three measured lines;
// widen it if another step's sheet disagrees.
pub(crate) fn line_cells(t: &str) -> usize {
    let c: Vec<char> = t.chars().collect();
    let whole = links(t).last().is_some_and(|&(a, b)| {
        c[b..].iter().collect::<String>().trim() == "]"
            && c[..a]
                .iter()
                .rev()
                .find(|x| !x.is_whitespace())
                .is_some_and(|&x| x == '[' || x == ';')
    });
    c.len() + if whole { 1 } else { 2 }
}

/// An Import Records step's ODBC query (IO-05).
fn odbc_query(st: &Step) -> Option<String> {
    // 35: Import Records.
    if st.id != 35 || st.arg != script::io::ODBC {
        return None;
    }
    match script::io::import_source(&st.raw_params)? {
        script::io::StoredSource::Odbc { query, .. } => query,
        script::io::StoredSource::Xml { .. } => None,
    }
}

/// IO-05 v1.1–v1.2 I11, I15: an ODBC import's line `t` in rows of
/// `cells` character cells ([`line_cells`]: a space each side), the
/// continued rows at the step name's column. The bracket's parts are
/// packed in order, as many per row as fit; *DSN* and *Texte SQL* (with
/// the query `q`, in `t`) are one part, cut with « … » at its row's end
/// when too long. 🔸 That part starts a new row when it does not fit the
/// rest of the current one.
fn wrap_odbc(t: &str, q: &str, cells: usize) -> Vec<String> {
    let (Some(at), false) = (t.find(q), q.is_empty()) else {
        return vec![t.to_string()];
    };
    let (pre, post) = (&t[..at], &t[at + q.len()..]);
    let mut parts: Vec<String> = pre.split_inclusive("; ").map(str::to_string).collect();
    let mut label = parts.pop().unwrap_or_default();
    if parts.last().is_some_and(|p| p.starts_with("DSN")) {
        label = parts.pop().unwrap_or_default() + &label;
    }
    let sep = if post.starts_with("; ") { "; " } else { "" };
    let qi = parts.len();
    parts.push(format!("{label}{q}{sep}"));
    parts.extend(post[sep.len()..].split_inclusive("; ").map(str::to_string));
    let room = cells.saturating_sub(2);
    let len = |s: &str| s.chars().count();
    let (mut rows, mut row) = (Vec::new(), String::new());
    for (i, p) in parts.into_iter().enumerate() {
        if !row.is_empty() && len(&row) + len(&p) > room {
            rows.push(std::mem::take(&mut row));
        }
        let p = if i == qi && len(&row) + len(&p) > room {
            let keep = room.saturating_sub(len(&row) + len(sep) + 1);
            let body: String = p.chars().take(len(&p) - len(sep)).take(keep).collect();
            format!("{body}\u{2026}{sep}")
        } else {
            p
        };
        row.push_str(&p);
    }
    rows.push(row);
    rows
}

/// The option values of a step's text that FileMaker draws as links
/// (char ranges): in each bracket, each « ; » option's value after its
/// last « : », else the whole option.
fn links(t: &str) -> Vec<(usize, usize)> {
    let c: Vec<char> = t.chars().collect();
    let mut out = Vec::new();
    let Some(open) = c.iter().position(|&x| x == '[') else {
        return out;
    };
    let Some(close) = c.iter().rposition(|&x| x == ']') else {
        return out;
    };
    let mut start = open + 1;
    for k in open + 1..=close {
        if k == close || c[k] == ';' {
            let part = &c[start..k];
            let from = part.iter().rposition(|&x| x == ':').map_or(0, |p| p + 1);
            let a = start
                + from
                + part[from..]
                    .iter()
                    .take_while(|x| x.is_whitespace())
                    .count();
            let b =
                start + part.len() - part.iter().rev().take_while(|x| x.is_whitespace()).count();
            if a < b {
                out.push((a, b));
            }
            start = k + 1;
        }
    }
    out
}

/// A step name's sort key: FileMaker sorts by name without accents and case.
fn sort_key(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            'é' | 'è' | 'ê' | 'ë' | 'É' | 'È' => 'e',
            'à' | 'â' | 'À' => 'a',
            'î' | 'ï' => 'i',
            'ô' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c.to_ascii_lowercase(),
        })
        .collect()
}

/// The options editor of one step, as the Script Workspace shows it below
/// the steps; « Bouton Action » edits a button's step with it.
#[derive(Clone, Debug, Default)]
pub(crate) struct StepEditor {
    /// Text of each calculation field of the step, and errors.
    bufs: BTreeMap<Slot, String>,
    errors: BTreeMap<Slot, String>,
    calc: Option<CalcDialog>,
    /// Show Custom Dialog's options dialog (VIS-31), while open.
    scd: Option<ScdDialog>,
    /// New Window's options dialog (SCR-16 v1.2 §2.4), while open: the
    /// step as it was (*Annuler* puts it back).
    nw: Option<Step>,
}

/// Show Custom Dialog's options dialog: the step as it was (*Annuler*
/// puts it back), the tab, whether *Titre* took the focus.
#[derive(Clone, Debug)]
struct ScdDialog {
    before: Step,
    tab: usize,
    focused: bool,
}

impl StepEditor {
    /// Forgets the buffers of the step edited before.
    pub(crate) fn reset(&mut self) {
        self.bufs.clear();
        self.errors.clear();
        self.scd = None;
        self.nw = None;
    }

    /// Edits `st` in place: its options and its calculation fields (whose
    /// … button opens [`Self::calc_dialog`]). `scripts`: (id, name) for a
    /// Perform Script step.
    pub(crate) fn ui(
        &mut self,
        ui: &mut egui::Ui,
        st: &mut Step,
        doc: &Doc,
        scripts: &[(u32, String)],
    ) {
        let names = Names {
            db: &doc.db,
            scripts: &[],
        };
        for (label, slot) in self.edit(ui, st, &names, doc, scripts) {
            self.calc_field(ui, label, st, slot, &names, "\u{2026}");
        }
    }

    /// A calculation field: one line of text compiled when it loses focus,
    /// and a button opening the calculation editor.
    fn calc_field(
        &mut self,
        ui: &mut egui::Ui,
        label: &str,
        st: &mut Step,
        slot: Slot,
        names: &Names,
        button: &str,
    ) {
        let current = slot_calc(st, slot).map(|c| crate::fr_names::display(&names.calc(&c)));
        let buf = self
            .bufs
            .entry(slot)
            .or_insert_with(|| current.clone().unwrap_or_default());
        let mut apply = None;
        ui.horizontal(|ui| {
            let l = ui.label(label);
            let r = ui
                .add(egui::TextEdit::singleline(buf).desired_width(ui.available_width() - 40.0))
                .labelled_by(l.id);
            if r.lost_focus() && Some(buf.as_str()) != current.as_deref() {
                apply = Some(buf.clone());
            }
            if ui
                .button(button)
                .on_hover_text(tr("Specify Calculation"))
                .clicked()
            {
                self.calc = Some(CalcDialog {
                    slot,
                    text: buf.clone(),
                    error: None,
                    search: String::new(),
                    to: names.db.occurrences.first().map_or(0, |o| o.id),
                });
            }
        });
        if let Some(e) = self.errors.get(&slot) {
            ui.colored_label(Color32::RED, e);
        }
        if let Some(src) = apply {
            self.apply_calc(st, slot, &src, names);
        }
    }

    fn apply_calc(&mut self, st: &mut Step, slot: Slot, src: &str, names: &Names) {
        if src.trim().is_empty() {
            set_slot(st, slot, None);
            self.errors.remove(&slot);
            return;
        }
        match names.compile_typed(&crate::fr_names::english(src)) {
            Ok(c) => {
                set_slot(st, slot, Some(c));
                self.errors.remove(&slot);
            }
            Err(e) => {
                self.errors.insert(slot, e.to_string());
            }
        }
        self.bufs.insert(slot, src.to_string());
    }

    fn edit(
        &mut self,
        ui: &mut egui::Ui,
        st: &mut Step,
        names: &Names,
        doc: &Doc,
        scripts: &[(u32, String)],
    ) -> Vec<(&'static str, Slot)> {
        if st.id == id::NEW_WINDOW && ui.button(tw("Options…")).clicked() {
            self.nw = Some(st.clone());
        }
        if st.params == StepParams::Other {
            let slots = match shape(st.id) {
                Some(sh) => raw_edit(ui, st, &sh, doc, scripts, &mut self.bufs),
                None => {
                    stored_params(ui, st, names);
                    Vec::new()
                }
            };
            // SCR-16 v1.4 §2.4.1: Go to Related Record in a new window has
            // New Window's options (its style in the same place).
            if st.id == 74 && st.options & 0x2_0000 != 0 && ui.button(tw("Options…")).clicked() {
                self.nw = Some(st.clone());
            }
            return slots;
        }
        let step_id = st.id;
        if matches!(st.params, StepParams::ShowCustomDialog { .. })
            && ui.button(tw("Options…")).clicked()
        {
            self.open_options(st);
        }
        let mut calcs = Vec::new();
        match &mut st.params {
            StepParams::Comment(t) => {
                ui.add(
                    egui::TextEdit::multiline(t)
                        .desired_rows(3)
                        .desired_width(f32::INFINITY),
                );
            }
            StepParams::Switch(on) => {
                ui.checkbox(on, tr("On"));
            }
            StepParams::Condition(_) | StepParams::ExitScript(_) => {
                let label = if step_id == id::EXIT_SCRIPT {
                    tr("Result:")
                } else {
                    tr("Calculation:")
                };
                calcs.push((label, Slot::Main));
            }
            StepParams::SetVariable { name, .. } => {
                ui.horizontal(|ui| {
                    let l = ui.label(tr("Name:"));
                    ui.text_edit_singleline(name).labelled_by(l.id);
                });
                if !name.starts_with('$') {
                    ui.colored_label(Color32::RED, tr("Variable names start with $ or $$"));
                }
                calcs.push((tr("Value:"), Slot::Main));
                calcs.push((tr("Repetition:"), Slot::Repetition));
            }
            StepParams::SetField { field, .. } => {
                ui.horizontal(|ui| {
                    ui.label(tr("Field:"));
                    field_picker(ui, "sf_field", doc, field);
                });
                calcs.push((tr("Value:"), Slot::Main));
            }
            StepParams::GoToField { field, select } => {
                ui.horizontal(|ui| {
                    ui.label(tr("Field:"));
                    field_picker(ui, "gf_field", doc, field);
                });
                ui.checkbox(select, tr("Select/perform"));
            }
            StepParams::InsertText {
                target,
                text,
                select,
            } => {
                ui.checkbox(select, tr("Select entire contents"));
                let mut var = match target {
                    Target::Variable(v) => v.clone(),
                    _ => String::new(),
                };
                let mut f = match target {
                    Target::Field(f) => Some(*f),
                    _ => None,
                };
                ui.horizontal(|ui| {
                    ui.label(tr("Field:"));
                    field_picker(ui, "it_field", doc, &mut f);
                    ui.label(tr("or variable:"));
                    ui.text_edit_singleline(&mut var);
                });
                *target = match (f, var.is_empty()) {
                    (_, false) => Target::Variable(var),
                    (Some(f), true) => Target::Field(f),
                    (None, true) => Target::None,
                };
                ui.add(egui::TextEdit::multiline(text).desired_rows(2));
            }
            StepParams::PerformScript { script, .. } => {
                ui.horizontal(|ui| {
                    ui.label(tr("Script:"));
                    let cur = script
                        .and_then(|s| scripts.iter().find(|x| x.0 == s))
                        .map_or("?", |x| x.1.as_str());
                    egui::ComboBox::from_id_salt("ps_script")
                        .selected_text(cur)
                        .show_ui(ui, |ui| {
                            for (sid, n) in scripts {
                                ui.selectable_value(script, Some(*sid), n);
                            }
                        });
                });
                calcs.push((tr("Parameter:"), Slot::Main));
            }
            StepParams::GoToLayout { dest, .. } => {
                let kinds = [
                    tr("original layout"),
                    tr("Layout"),
                    tr("Layout Name by calculation"),
                    tr("Layout Number by calculation"),
                ];
                let mut k = match dest {
                    LayoutDest::Original => 0,
                    LayoutDest::Layout(_) => 1,
                    LayoutDest::NameByCalc(_) => 2,
                    LayoutDest::NumberByCalc(_) => 3,
                };
                let old = k;
                egui::ComboBox::from_id_salt("gl_kind")
                    .selected_text(kinds[k])
                    .show_ui(ui, |ui| {
                        for (i, n) in kinds.iter().enumerate() {
                            ui.selectable_value(&mut k, i, *n);
                        }
                    });
                if k != old {
                    *dest = match k {
                        0 => LayoutDest::Original,
                        1 => LayoutDest::Layout(doc.layouts.first().map_or(0, |l| l.id)),
                        2 => LayoutDest::NameByCalc(Calc::default()),
                        _ => LayoutDest::NumberByCalc(Calc::default()),
                    };
                    self.bufs.clear();
                }
                match dest {
                    LayoutDest::Layout(l) => {
                        let cur = doc
                            .db
                            .layouts
                            .iter()
                            .find(|x| x.id == *l)
                            .map_or("?", |x| x.name.as_str());
                        egui::ComboBox::from_id_salt("gl_layout")
                            .selected_text(cur)
                            .show_ui(ui, |ui| {
                                for x in &doc.layouts {
                                    ui.selectable_value(l, x.id, &x.name);
                                }
                            });
                    }
                    LayoutDest::Original => {}
                    _ => calcs.push((tr("Calculation:"), Slot::Main)),
                }
            }
            StepParams::GoToRecord {
                dest,
                exit_after_last,
                dialog,
            } => {
                let kinds = [
                    tr("First"),
                    tr("Last"),
                    tr("Previous"),
                    tr("Next"),
                    tr("By Calculation"),
                ];
                let mut k = match dest {
                    RecordDest::First => 0,
                    RecordDest::Last => 1,
                    RecordDest::Previous => 2,
                    RecordDest::Next => 3,
                    RecordDest::ByCalc(_) => 4,
                };
                let old = k;
                egui::ComboBox::from_id_salt("gr_kind")
                    .selected_text(kinds[k])
                    .show_ui(ui, |ui| {
                        for (i, n) in kinds.iter().enumerate() {
                            ui.selectable_value(&mut k, i, *n);
                        }
                    });
                if k != old {
                    *dest = match k {
                        0 => RecordDest::First,
                        1 => RecordDest::Last,
                        2 => RecordDest::Previous,
                        3 => RecordDest::Next,
                        _ => RecordDest::ByCalc(Calc::default()),
                    };
                    self.bufs.clear();
                }
                if matches!(dest, RecordDest::Previous | RecordDest::Next) {
                    ui.checkbox(exit_after_last, tr("Exit after last"));
                }
                ui.checkbox(dialog, tr("With dialog"));
                if matches!(dest, RecordDest::ByCalc(_)) {
                    calcs.push((tr("Calculation:"), Slot::Main));
                }
            }
            StepParams::GoToObject { .. } => {
                calcs.push((tr("Object Name:"), Slot::Main));
            }
            // Edited in its options dialog (VIS-31), opened in `edit`.
            StepParams::ShowCustomDialog { .. } => {}
            StepParams::Records { dialog, .. } => {
                if step_id != id::NEW_RECORD && step_id != id::DUPLICATE_RECORD {
                    ui.checkbox(dialog, tr("With dialog"));
                }
                if step_id == id::OMIT_MULTIPLE {
                    calcs.push((tr("Calculation:"), Slot::Main));
                }
            }
            StepParams::Commit {
                dialog,
                skip_validation,
                force,
            } => {
                ui.checkbox(dialog, tr("With dialog"));
                ui.checkbox(skip_validation, tr("Skip data entry validation"));
                ui.checkbox(force, tr("Override ESS locking conflicts"));
            }
            StepParams::Mode { pause } => {
                ui.checkbox(pause, tr("Pause"));
            }
            StepParams::Pause(d) => {
                let mut timed = d.is_some();
                if ui
                    .checkbox(&mut timed, tr("For duration (seconds)"))
                    .changed()
                {
                    *d = timed.then(Calc::default);
                    self.bufs.clear();
                }
                if timed {
                    calcs.push((tr("Duration:"), Slot::Main));
                }
            }
            StepParams::Sort {
                dialog,
                restore,
                keys,
            } => {
                ui.checkbox(dialog, tr("With dialog"));
                ui.checkbox(restore, tr("Specify sort order"));
                let mut remove = None;
                for (i, (f, o)) in keys.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        let mut ff = Some(*f);
                        field_picker(ui, ("sort", i), doc, &mut ff);
                        if let Some(x) = ff {
                            *f = x;
                        }
                        let mut desc = *o == SortOrder::Descending;
                        if ui.checkbox(&mut desc, tr("Descending")).changed() {
                            *o = if desc {
                                SortOrder::Descending
                            } else {
                                SortOrder::Ascending
                            };
                        }
                        if ui.small_button("\u{2715}").clicked() {
                            remove = Some(i);
                        }
                    });
                }
                if let Some(i) = remove {
                    keys.remove(i);
                }
                if ui.button(tr("Add sort field")).clicked()
                    && let Some(f) = first_field(doc)
                {
                    keys.push((f, SortOrder::Ascending));
                    *restore = true;
                }
            }
            StepParams::Find {
                pause,
                restore,
                requests,
            } => {
                if step_id == id::ENTER_FIND_MODE {
                    ui.checkbox(pause, tr("Pause"));
                }
                ui.checkbox(restore, tr("Specify find requests"));
                find_requests_ui(ui, doc, requests, restore);
            }
            StepParams::RefreshWindow {
                flush_joins,
                flush_external,
            } => {
                ui.checkbox(flush_joins, tr("Flush cached join results"));
                ui.checkbox(flush_external, tr("Flush cached external data"));
            }
            StepParams::None => {
                ui.label(RichText::new(tr("This step has no options")).color(Color32::GRAY));
            }
            StepParams::Other => {}
        }
        calcs
    }

    /// The calculation dialog of a field of `st`, while open; `true` when
    /// OK changed `st`.
    pub(crate) fn calc_dialog(&mut self, ctx: &egui::Context, doc: &Doc, st: &mut Step) -> bool {
        if self.scd.is_some() {
            return self.options_dialog(ctx, doc, st);
        }
        if self.nw.is_some() {
            return self.new_window_dialog(ctx, doc, st);
        }
        self.calc_modal(ctx, doc, st)
    }

    /// Whether one of the editor's dialogs is open.
    pub(crate) fn dialog_open(&self) -> bool {
        self.calc.is_some() || self.scd.is_some() || self.nw.is_some()
    }

    /// SCR-16 v1.2 §2.4: « Options "Nouvelle fenêtre" »: the style list
    /// and its description, the name, the layout, the size and position
    /// (each with *fx*), then the collapsed *Options de la fenêtre* with
    /// its seven boxes, greyed as the style wants. Edits `st` as it goes
    /// (*Annuler* puts it back); `true` when `st` changed.
    fn new_window_dialog(&mut self, ctx: &egui::Context, doc: &Doc, st: &mut Step) -> bool {
        use fmstore::windows::{DEFAULTS, option_enabled, set_option, style_of, value_of};
        let Some(before) = self.nw.take() else {
            return false;
        };
        let names = Names {
            db: &doc.db,
            scripts: &[],
        };
        let entry = st.clone();
        let mut done = None;
        let step = step_label(st.id).unwrap_or("?");
        let title = if french() {
            format!("Options \"{step}\"")
        } else {
            format!("\"{step}\" Options")
        };
        let stored = st.raw_params.get(&[128], 3);
        let mut v = value_of(stored.as_deref());
        let was = v;
        // A style never set (Go to Related Record, v1.4 §2.4.1) is written
        // once one is chosen, even Document's.
        let mut touched = false;
        let this = &mut *self;
        egui::Modal::new(egui::Id::NULL.with("ws_new_window")).show(ctx, |ui| {
            ui.set_width(460.0);
            ui.heading(&title);
            ui.label(tw("Window Style:"));
            let style = style_of(v);
            for (k, n) in NW_STYLES.iter().enumerate() {
                if ui
                    .selectable_label(usize::from(style) == k, tw(n))
                    .clicked()
                {
                    v = DEFAULTS[k];
                    touched = true;
                }
            }
            let about = RichText::new(tw(NW_ABOUT[usize::from(style_of(v))]));
            ui.label(about.color(Color32::GRAY));
            ui.separator();
            let fx = "fx";
            this.calc_field(ui, tw("Window Name:"), st, Slot::Param(0), &names, fx);
            let layout = Shape {
                args: &[(1, "Current Layout"), (5, "Layout")],
                layout: true,
                ..Shape::default()
            };
            ui.horizontal(|ui| {
                ui.label(tw("Layout:"));
                raw_edit(ui, st, &layout, doc, &[], &mut this.bufs);
            });
            for (head, rows) in [
                ("Size", [(1, "Height"), (2, "Width")]),
                ("Position", [(3, "From top"), (4, "From left")]),
            ] {
                ui.label(tw(head));
                for (p, l) in rows {
                    this.calc_field(ui, tw(l), st, Slot::Param(p), &names, fx);
                }
            }
            egui::CollapsingHeader::new(tw("Window Options"))
                .default_open(false)
                .show(ui, |ui| {
                    let style = style_of(v);
                    for (bit, label) in NW_OPTIONS {
                        let mut on = v & bit != 0;
                        let enabled = option_enabled(style, bit);
                        let r = ui.add_enabled(enabled, egui::Checkbox::new(&mut on, tw(label)));
                        if r.changed() {
                            v = set_option(v, bit, on);
                            touched = true;
                        }
                    }
                });
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    done = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() {
                    done = Some(false);
                }
            });
        });
        if v != was || (touched && stored.is_none()) {
            st.raw_params.put(&[128], 3, v.to_be_bytes().to_vec());
        }
        // The calculation of an *fx*, over this dialog.
        if self.calc.is_some() {
            self.calc_modal(ctx, doc, st);
        }
        match done {
            Some(true) => {}
            Some(false) => *st = before,
            None => self.nw = Some(before),
        }
        if !self.dialog_open() {
            self.bufs.clear();
            self.errors.clear();
        }
        *st != entry
    }

    /// Show Custom Dialog's options dialog opens on *Général*.
    fn open_options(&mut self, st: &Step) {
        self.scd = Some(ScdDialog {
            before: st.clone(),
            tab: 0,
            focused: false,
        });
    }

    /// A text box over `r` named `label` holding the calculation `slot`
    /// of `st` (compiled as typed), and its *Définir…* button at `def`.
    #[allow(clippy::too_many_arguments)]
    fn slot_box(
        &mut self,
        ui: &mut egui::Ui,
        r: Rect,
        def: Option<Rect>,
        label: &str,
        st: &mut Step,
        slot: Slot,
        names: &Names,
    ) {
        let buf = self.bufs.entry(slot).or_insert_with(|| {
            slot_calc(st, slot).map_or(String::new(), |c| crate::fr_names::display(&names.calc(&c)))
        });
        if crate::wpf::text_box(ui, r, buf, label, true).changed() {
            let src = buf.clone();
            self.apply_calc(st, slot, &src, names);
        }
        if let Some(d) = def
            && crate::wpf::button(ui, d, tw("Specify..."), true, false).clicked()
        {
            self.calc = Some(CalcDialog {
                slot,
                text: self.bufs.get(&slot).cloned().unwrap_or_default(),
                error: None,
                search: String::new(),
                to: names.db.occurrences.first().map_or(0, |o| o.id),
            });
        }
    }

    /// « Options "Ouvrir boîte de dialogue personnalisée" » at VIS-31's
    /// rectangles: a resizable 594 × 531 px WPF dialog with the tabs
    /// *Général* and *Rubriques de saisie*, editing `st` as it goes
    /// (*Annuler* puts it back); `true` when `st` changed. The window's
    /// size and position, input fields 2 and 3 and the password option
    /// are not stored by BaseCraft (not decoded, SCR-21): greyed.
    fn options_dialog(&mut self, ctx: &egui::Context, doc: &Doc, st: &mut Step) -> bool {
        use crate::wpf::{self, at};
        let Some(mut d) = self.scd.take() else {
            return false;
        };
        let names = Names {
            db: &doc.db,
            scripts: &[],
        };
        let entry = st.clone();
        let mut done = None;
        let step = step_label(st.id).unwrap_or("?");
        let title = if french() {
            format!("Options \"{step}\"")
        } else {
            format!("\"{step}\" Options")
        };
        let size = [594.0, 531.0];
        let this = &mut *self;
        let shut = wpf::sizable_dialog(ctx, "scd_options", &title, size, |ui| {
            let o = wpf::origin(ui);
            let (dw, dh) = (
                ui.max_rect().width() - size[0],
                ui.max_rect().height() - size[1],
            );
            let tabs = [tw("General"), tw("Input Fields")];
            let page = at(o, [6.0, 56.0, 584.0 + dw, 461.0 + dh]);
            wpf::tab_captions(ui, o, 8.0, 36.0, &tabs, d.tab);
            if let Some(i) = wpf::tabs(ui, o, 8.0, 36.0, &tabs, d.tab, page) {
                d.tab = i;
            }
            if d.tab == 0 {
                this.general_tab(ui, o, st, &names, &mut d.focused);
            } else {
                this.inputs_tab(ui, o, st, &names, doc);
            }
            let b = |x: f32| at(o, [x + dw, 527.0 + dh, 94.0, 23.0]);
            if wpf::button(ui, b(378.0), "OK", true, false).clicked() {
                done = Some(true);
            }
            if wpf::button(ui, b(486.0), tr("Cancel"), true, false).clicked() {
                done = Some(false);
            }
            wpf::grip(ui);
            // The calculation of a *Définir…*, over this dialog.
            if this.calc.is_some() {
                this.calc_modal(ui.ctx(), doc, st);
            }
        });
        match done {
            Some(true) => {}
            Some(false) => *st = d.before.clone(),
            None if shut => *st = d.before.clone(),
            None => self.scd = Some(d),
        }
        if !self.dialog_open() {
            self.bufs.clear();
            self.errors.clear();
        }
        *st != entry
    }

    /// *Général*: title, message, the three buttons, size and position.
    fn general_tab(
        &mut self,
        ui: &mut egui::Ui,
        o: egui::Pos2,
        st: &mut Step,
        names: &Names,
        focused: &mut bool,
    ) {
        use crate::wpf::{self, INK, at};
        let (intro, shown) = if french() {
            (
                "Indiquez le titre, le message et les boutons que vous souhaitez afficher dans la boîte de dialogue. Pour le titre et le message, vous pouvez entrer des valeurs spécifiques ou les obtenir à partir d'un calcul.",
                "Indiquez le titre, le message et les boutons que vous souhaitez afficher dans la boîte de dialogue. Pour\nle titre et le message, vous pouvez entrer des valeurs spécifiques ou les obtenir à partir d'un calcul.",
            )
        } else {
            let s = "Specify the title, message and buttons that you wish to display in the dialog. For the title and message, you can enter specific values or get them from a calculation.";
            (s, s)
        };
        wpf::para_lines(ui, at(o, [27.0, 65.0, 542.0, 30.0]), intro, shown);
        let titre = tw("Title");
        wpf::text(ui, o, 32.0, 114.0, titre, INK);
        if !*focused {
            wpf::select_all(ui, titre);
            *focused = true;
        }
        let def = |y: f32| Some(at(o, [499.0, y, 70.0, 23.0]));
        let tr_ = at(o, [27.0, 134.0, 464.0, 23.0]);
        self.slot_box(ui, tr_, def(134.0), titre, st, Slot::Title, names);
        let message = tw("Message");
        wpf::text(ui, o, 32.0, 170.0, message, INK);
        let mr = at(o, [27.0, 190.0, 464.0, 54.0]);
        self.slot_box(ui, mr, def(190.0), message, st, Slot::Message, names);
        // Its greyed scroll bar.
        let sb = at(o, [473.0, 191.0, 17.0, 52.0]);
        let p = ui.painter();
        p.rect_filled(sb, 0.0, crate::chrome::rgb(0xF0F0F0));
        let grey = Stroke::new(1.0, crate::chrome::rgb(0xC0C0C0));
        let (t, b) = (
            sb.center_top() + vec2(0.0, 7.0),
            sb.center_bottom() - vec2(0.0, 7.0),
        );
        p.line_segment([t + vec2(-3.0, 2.0), t], grey);
        p.line_segment([t, t + vec2(3.0, 2.0)], grey);
        p.line_segment([b + vec2(-3.0, -2.0), b], grey);
        p.line_segment([b, b + vec2(3.0, -2.0)], grey);
        let (intro, shown) = if french() {
            (
                "Entrez le texte à utiliser comme étiquette de chaque bouton que vous souhaitez afficher. Les boutons n'apparaîtront que s'ils sont étiquetés.",
                "Entrez le texte à utiliser comme étiquette de chaque bouton que vous souhaitez afficher. Les boutons\nn'apparaîtront que s'ils sont étiquetés.",
            )
        } else {
            let s = "Enter the text to use as the label of each button you wish to display. Buttons appear only if they are labeled.";
            (s, s)
        };
        wpf::para_lines(ui, at(o, [27.0, 264.0, 542.0, 30.0]), intro, shown);
        let rows = [
            (tw("Default Button"), 39.0, 300.0, 307.0),
            (tw("Button 2"), 85.0, 330.0, 334.0),
            (tw("Button 3"), 85.0, 361.0, 365.0),
        ];
        if let StepParams::ShowCustomDialog { buttons, .. } = &mut st.params {
            buttons.resize(
                3,
                DialogButton {
                    label: None,
                    commit: false,
                },
            );
        }
        for (i, (label, x, y, cy)) in rows.into_iter().enumerate() {
            wpf::text(ui, o, x, y + 2.0, label, INK);
            let r = at(o, [145.0, y, 197.0, 23.0]);
            let def = Some(at(o, [356.0, y - 1.0, 70.0, 23.0]));
            self.slot_box(ui, r, def, label, st, Slot::Button(i), names);
            if let StepParams::ShowCustomDialog { buttons, .. } = &mut st.params {
                let cr = at(o, [437.0, cy, 130.0, 15.0]);
                let commit = &mut buttons[i].commit;
                wpf::check_in(ui, cr, tw("Commit data"), true, commit, true);
            }
        }
        wpf::separator(ui, at(o, [27.0, 403.0, 542.0, 1.0]));
        // ponytail: the window's size and position are not stored (not
        // decoded in the step's record), so drawn greyed.
        let rows = [
            (tw("Size"), 422.0, [tw("Height"), tw("Width")]),
            (tw("Position"), 467.0, [tw("From top"), tw("From left")]),
        ];
        for (label, y, parts) in rows {
            wpf::text_right(ui, o, 133.0, y + 5.0, label);
            for ((bx, fx), part) in [(145.0, 259.0), (301.0, 416.0)].into_iter().zip(parts) {
                let r = at(o, [bx, y, 107.0, 22.0]);
                wpf::text_box(ui, r, &mut String::new(), part, false);
                wpf::hint(ui, r, "pt");
                fx_button(ui, at(o, [fx, y + 2.0, 21.0, 18.0]));
                let ink = crate::chrome::rgb(0x020202);
                wpf::small_text(ui, at(o, [bx, y + 25.0, 107.0, 12.0]), part, 10.0, ink);
            }
        }
    }

    /// *Rubriques de saisie* at VIS-31b's rectangles: three blocks (a
    /// check box, *Définir...* and the target, a field or a variable; the
    /// password option; the label), as SCR-21 v1.1 §2.3.1 stores them.
    fn inputs_tab(
        &mut self,
        ui: &mut egui::Ui,
        o: egui::Pos2,
        st: &mut Step,
        names: &Names,
        doc: &Doc,
    ) {
        use crate::wpf::{self, INK, at};
        let (intro, shown) = if french() {
            (
                "Cocher la case et saisir une étiquette pour chaque rubrique de saisie à afficher. Les données saisies par l'utilisateur sont stockées dans la rubrique ou la variable cible.",
                "Cocher la case et saisir une étiquette pour chaque rubrique de saisie à afficher. Les données saisies par\nl'utilisateur sont stockées dans la rubrique ou la variable cible.",
            )
        } else {
            let s = "Select the check box and enter a label for each input field to show. The data the user enters is stored in the target field or variable.";
            (s, s)
        };
        wpf::para_lines(ui, at(o, [27.0, 70.0, 550.0, 30.0]), intro, shown);
        // Check-box row, password row, label box; the password check box's
        // width as measured (VIS-31b).
        let rows = [
            (131.0, 158.0, 178.0, 202.0),
            (218.0, 246.0, 267.0, 218.0),
            (308.0, 338.0, 360.0, 202.0),
        ];
        let current = |st: &Step| match &st.params {
            StepParams::ShowCustomDialog { inputs, .. } => inputs.clone(),
            _ => Default::default(),
        };
        let mut inputs = current(st);
        for (i, (y, py, ly, pw_w)) in rows.into_iter().enumerate() {
            let n = i + 1;
            let show = if french() {
                format!("Affich. rub. de saisie n° {n}")
            } else {
                format!("Show input field {n}")
            };
            let input = &mut inputs[i];
            let mut on = input.target != Target::None;
            let was = on;
            wpf::check(ui, o, 27.0, y, &show, &mut on, true);
            if on && !was {
                // Checked: the first field of the first occurrence, until
                // *Définir...* picks another.
                input.target = doc
                    .db
                    .occurrences
                    .first()
                    .and_then(|o| {
                        let t = doc.db.table_of(o.id)?.fields.first()?;
                        Some(Target::Field(FieldRef {
                            to: o.id,
                            field: t.id,
                            repetition: 1,
                        }))
                    })
                    .unwrap_or(Target::None);
            } else if !on {
                input.target = Target::None;
            }
            let def = at(o, [192.0, y - 4.0, 70.0, 23.0]);
            // VIS-31b: active unticked too (picking a target ticks it).
            let pick = wpf::button(ui, def, tw("Specify..."), true, false);
            let target = at(o, [277.0, y, 296.0, 15.0]);
            wpf::region(ui, target, &format!("{} {n}", tw("target")));
            let mut f = match &input.target {
                Target::Field(f) => Some(*f),
                _ => None,
            };
            let mut var = match &input.target {
                Target::Variable(v) => v.clone(),
                _ => String::new(),
            };
            let (f0, v0) = (f, var.clone());
            // Open while the variable name is typed.
            let menu = egui::Popup::menu(&pick)
                .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
            menu.show(|ui| {
                field_picker(ui, ("scd_input", n), doc, &mut f);
                ui.horizontal(|ui| {
                    let l = ui.label(tr("or variable:"));
                    ui.text_edit_singleline(&mut var).labelled_by(l.id);
                });
            });
            if f != f0
                && let Some(f) = f
            {
                input.target = Target::Field(f);
            } else if var != v0 {
                input.target = if var.is_empty() {
                    Target::None
                } else {
                    Target::Variable(var)
                };
            }
            let shown = match &input.target {
                Target::Field(f) => {
                    let to = doc.db.occurrences.iter().find(|x| x.id == f.to);
                    let field = doc
                        .db
                        .table_of(f.to)
                        .and_then(|t| t.fields.iter().find(|x| x.id == f.field));
                    to.zip(field)
                        .map(|(to, field)| format!("{}::{}", to.name, field.name))
                }
                Target::Variable(v) => Some(v.clone()),
                Target::None => None,
            };
            if let Some(s) = shown {
                wpf::text_in(ui, target, &s, &s, INK);
            }
            let used = input.target != Target::None;
            let pw = tw("Use password character (*)");
            let pr = at(o, [192.0, py, pw_w, 16.0]);
            wpf::check_in(ui, pr, pw, true, &mut input.password, used);
            let label = tw("Label:");
            wpf::text_right(ui, o, 178.0, ly + 5.0, label);
            let lr = at(o, [192.0, ly, 290.0, 23.0]);
            let ld = at(o, [497.0, ly - 1.0, 70.0, 23.0]);
            let name = format!("Label {n}");
            if used {
                if let StepParams::ShowCustomDialog { inputs: x, .. } = &mut st.params {
                    *x = inputs.clone();
                }
                self.slot_box(ui, lr, Some(ld), &name, st, Slot::InputLabel(i), names);
                inputs = current(st);
            } else {
                wpf::text_box(ui, lr, &mut String::new(), &name, false);
                wpf::button(ui, ld, tw("Specify..."), false, false);
            }
        }
        if let StepParams::ShowCustomDialog { inputs: x, .. } = &mut st.params {
            *x = inputs;
        }
    }

    /// The calculation dialog itself, in `ctx`'s window.
    fn calc_modal(&mut self, ctx: &egui::Context, doc: &Doc, st: &mut Step) -> bool {
        let Some(d) = self.calc.as_mut() else {
            return false;
        };
        let names = Names {
            db: &doc.db,
            scripts: &[],
        };
        let mut done: Option<bool> = None;
        egui::Modal::new(egui::Id::NULL.with("ws_calc")).show(ctx, |ui| {
            ui.set_min_width(640.0);
            ui.heading(tr("Specify Calculation"));
            calc_editor(ui, &doc.db, &mut d.to, &mut d.search, &mut d.text);
            if let Some(e) = &d.error {
                ui.colored_label(Color32::RED, e);
            }
            ui.horizontal(|ui| {
                if ui.button("OK").clicked() {
                    done = Some(true);
                }
                if ui.button(tr("Cancel")).clicked() {
                    done = Some(false);
                }
            });
        });
        match done {
            Some(true) => {
                let src = d.text.clone();
                if !src.trim().is_empty()
                    && let Err(e) = names.compile_typed(&src)
                {
                    d.error = Some(e.to_string());
                    return false;
                }
                let slot = d.slot;
                self.calc = None;
                let before = st.clone();
                self.apply_calc(st, slot, &src, &names);
                *st != before
            }
            Some(false) => {
                self.calc = None;
                false
            }
            None => false,
        }
    }
}

/// VIS-31's greyed *fx* button (the size and position are not stored).
fn fx_button(ui: &egui::Ui, r: Rect) {
    let (fam, ..) = crate::fonts::family(Some("Segoe UI"), false, true);
    let font = egui::FontId::new(12.0, fam);
    let fill = [crate::chrome::rgb(0xDDDDDD), crate::chrome::rgb(0x707070)];
    crate::wpf::tool_button(ui, r, "fx", false, fill, |p, r, ink| {
        p.text(r.center(), egui::Align2::CENTER_CENTER, "fx", font, ink);
    });
}

/// [`tr`] with the labels of the editors of steps kept raw and of folders
/// (FileMaker's French wording).
pub(crate) fn tw(key: &'static str) -> &'static str {
    if !french() {
        return key;
    }
    match key {
        "Create folders" => "Créer des dossiers",
        "Window Style:" => "Style de la fenêtre :",
        "Document" => "Document",
        "Floating Document" => "Document flottant",
        "Dialog" => "Boîte de dialogue",
        "Card" => "Carte",
        "Modeless window with the same size, location, and options as the active window by default." => {
            "Fenêtre non modale possédant la même taille, le même emplacement et les mêmes options que la fenêtre active par défaut."
        }
        "Document window that stays on top of the other windows." => {
            "Fenêtre document qui reste au-dessus des autres fenêtres."
        }
        "Window that keeps its parent window disabled until it closes; no minimize button." => {
            "Fenêtre qui désactive sa fenêtre parente jusqu'à sa fermeture ; pas de bouton Réduire."
        }
        "Window without title bar or frame, centred on its parent window, which it dims and disables." => {
            "Fenêtre sans barre de titre ni cadre, centrée sur sa fenêtre parente, qu'elle estompe et désactive."
        }
        "Window Options" => "Options de la fenêtre",
        "Close" => "Fermer",
        "Resize" => "Redimensionner",
        "Menu Bar" => "Barre de menus",
        "Dim parent window" => "Estomper la fenêtre parente",
        "Toolbars" => "Barres d'outils",
        "Options…" => "Options…",
        "General" => "Général",
        "Input Fields" => "Rubriques de saisie",
        "Title" => "Titre",
        "Message" => "Message",
        "Specify..." => "Définir...",
        "Default Button" => "Bouton par défaut",
        "Button 2" => "Bouton 2",
        "Button 3" => "Bouton 3",
        "Commit data" => "Valider les données",
        "Size" => "Taille",
        "Height" => "Hauteur",
        "Width" => "Largeur",
        "From top" => "A partir du haut",
        "From left" => "A partir de la gauche",
        "Label:" => "Label :",
        "target" => "cible",
        "Use password character (*)" => "Util. car. attrib. au mot de passe (•)",
        "Automatically open" => "Ouvrir automatiquement",
        "Current file only" => "Fichier actif uniquement",
        "Show" => "Afficher",
        "Hide" => "Masquer",
        "Toggle" => "Inverser",
        "Current Window" => "Fenêtre active",
        "Window Name" => "Nom de la fenêtre",
        "Window Name:" => "Nom de la fenêtre :",
        "Height:" => "Hauteur :",
        "Width:" => "Largeur :",
        "Top:" => "Haut :",
        "Left:" => "Gauche :",
        "Cycle" => "Alterner",
        "Zoom In" => "Zoom avant",
        "Zoom Out" => "Zoom arrière",
        "Resize to Fit" => "Redimensionner",
        "Maximize" => "Agrandir",
        "Minimize" => "Réduire",
        "Restore" => "Restaurer",
        "Cascade Window" => "Fenêtres en cascade",
        "Bring All to Front" => "Tout ramener au premier plan",
        "Home" => "Début",
        "End" => "Fin",
        "Page Up" => "Page précédente",
        "Page Down" => "Page suivante",
        "To Selection" => "Jusqu'à la sélection",
        // REC-07 v1.5 §2.11: Open Transaction's boxes.
        "Skip auto-enter options" => "Ignorer les options de saisie automatique",
        "Override ESS locking conflicts" => "Outrepasser les conflits de verrouillage ESS",
        "cURL options:" => "Options cURL :",
        "New name:" => "Nouveau nom :",
        "Request:" => "Requête :",
        "Custom debug info:" => "Informations de débogage :",
        "URL:" => "URL :",
        "Target field name:" => "Nom de la rubrique cible :",
        "Search:" => "Rechercher :",
        "Text:" => "Texte :",
        "Phone number:" => "Numéro de téléphone :",
        "To:" => "À :",
        "CC:" => "Cc :",
        "BCC:" => "Cci :",
        "Subject:" => "Objet :",
        "File ID:" => "ID de fichier :",
        "Related table:" => "Table liée :",
        "Show only related records" => "Afficher uniquement les enregistrements liés",
        "Match all records in current found set" => {
            "Faire correspondre tous les enregistrements de l'ensemble trouvé"
        }
        "Show in new window" => "Afficher dans une nouvelle fenêtre",
        "Use external table's layouts" => "Utiliser les modèles de la table externe",
        "The new window's style is kept as stored." => {
            "Le style de la nouvelle fenêtre reste tel quel."
        }
        "Bytes" => "Octets",
        "Append line feed" => "Ajouter un saut de ligne",
        "Amount:" => "Quantité :",
        "New position:" => "Nouvelle position :",
        "Condition" => "Condition",
        "Error code" => "Code d'erreur",
        "Condition:" => "Condition :",
        "Error code:" => "Code d'erreur :",
        "Error message:" => "Message d'erreur :",
        "Reset" => "Réinitialiser",
        "Reload" => "Recharger",
        "Go Forward" => "Avancer",
        "Go Back" => "Reculer",
        "Go to URL" => "Aller à l'URL",
        "Allow folder creation" => "Autoriser la création de dossiers",
        "Target variable:" => "Variable cible :",
        "Dialog title:" => "Titre de la boîte de dialogue :",
        "Default location:" => "Emplacement par défaut :",
        "Interval (seconds):" => "Intervalle (secondes) :",
        "Paste without style" => "Coller sans style",
        "Calculated result:" => "Résultat calculé :",
        "Start:" => "Début :",
        "End:" => "Fin :",
        "Verify SSL Certificates" => "Vérifier les certificats SSL",
        "Do not automatically encode URL" => "Ne pas encoder automatiquement l'URL",
        "Current Layout" => "Modèle actif",
        "New title:" => "Nouveau titre :",
        "Copy of current file" => "Copie du fichier actif",
        "Compacted copy (smaller)" => "Copie compactée (plus petite)",
        "Clone (no records)" => "Clone (sans enregistrements)",
        "Self-contained copy (single file)" => "Copie autonome (fichier unique)",
        "Other options are kept as stored." => "Les autres options restent telles quelles.",
        "Specify import order" => "Définir l'ordre d'importation",
        "Specify export order" => "Définir l'ordre d'exportation",
        "The source and the field mapping are kept as stored." => {
            "La source et la correspondance des rubriques restent telles quelles."
        }
        "The export order is kept as stored." => "L'ordre d'exportation reste tel quel.",
        "New Folder" => "Nouveau dossier",
        "File" => "Fichier",
        "Edit" => "Edition",
        "View" => "Affichage",
        "Window" => "Fenêtre",
        "Help" => "Aide",
        "Hide Scripts Pane" => "Masquer le volet de scripts",
        "Hide Steps Pane" => "Masquer le volet Actions",
        "Debug" => "Mise au point",
        "Compatibility" => "Compatibilité",
        "Scripts pane header" => "En-tête du volet Script",
        "Steps pane header" => "En-tête du volet Actions",
        "Description pane header" => "En-tête du volet Description",
        "Include in Menu" => "Afficher le script dans le menu Scripts",
        "Include in Menu box" => "Afficher dans le menu",
        "New Separator" => "Nouveau séparateur",
        "Search Scripts" => "Chercher script",
        "Script editing area" => "Édition du script",
        "Eye" => "œil",
        "Line" => "Ligne",
        "Script tab bar" => "Barre d'onglets de script",
        "Line number gutter" => "Gouttière des numéros de ligne",
        "Favorites" => "Favoris",
        "Sort Steps" => "Trier les actions",
        "Find Step" => "Trouver l'action",
        "Step Help" => "Aide sur l'action",
        "No description" => "Aucune description",
        "File (one path per line):" => "Fichier (un chemin par ligne) :",
        "BaseCraft keeps this step's options as stored:" => {
            "BaseCraft conserve les options de ce pas telles quelles :"
        }
        _ => tr(key),
    }
}

/// New Window's styles, by `Get ( WindowStyle )` (SCR-16 v1.2 §2.4).
const NW_STYLES: [&str; 4] = ["Document", "Floating Document", "Dialog", "Card"];
/// The description under the style list: Document's is FileMaker's
/// (§2.4); the others are BaseCraft's own words for §2.4's behaviour.
const NW_ABOUT: [&str; 4] = [
    "Modeless window with the same size, location, and options as the active window by default.",
    "Document window that stays on top of the other windows.",
    "Window that keeps its parent window disabled until it closes; no minimize button.",
    "Window without title bar or frame, centred on its parent window, which it dims and disables.",
];
/// *Options de la fenêtre*, in the dialog's order (§2.4).
const NW_OPTIONS: [(u32, &str); 7] = {
    use fmstore::windows::bits;
    [
        (bits::CLOSE, "Close"),
        (bits::RESIZE, "Resize"),
        (bits::MINIMIZE, "Minimize"),
        (bits::MENU_BAR, "Menu Bar"),
        (bits::MAXIMIZE, "Maximize"),
        (bits::DIM, "Dim parent window"),
        (bits::TOOLBARS, "Toolbars"),
    ]
};

/// Target of a step kept raw: none, an inline field, or a field or a
/// variable (`[160]` key 1, as Insert Text).
#[derive(Default, Clone, Copy, PartialEq, Eq)]
enum Tgt {
    #[default]
    None,
    Field,
    FieldOrVariable,
}

/// What a step kept raw ([`StepParams::Other`]) stores, by shape
/// (FORMAT.md §8, "Parameters of the M5 steps"). Labels are English keys
/// of [`tr`].
#[derive(Default)]
struct Shape {
    /// Bytes 22–23: one of these choices.
    args: &'static [(u16, &'static str)],
    /// Option bits; `true` when the box shows the bit off ("With dialog").
    flags: &'static [(u32, &'static str, bool)],
    /// Calculations (position, label); position 0 only shows with
    /// bytes 22–23 = `arg0` when set (by name, by calculation).
    calcs: &'static [(u32, &'static str)],
    arg0: Option<u16>,
    /// Text parameters (position, label).
    texts: &'static [(u32, &'static str)],
    target: Tgt,
    /// An inline layout (with bytes 22–23 = 5), an inline script.
    layout: bool,
    script: bool,
    /// The path list (`[128]` key 130) and the option bit it sets.
    path: Option<u32>,
    /// Stored find requests (`[6].[6]`, as Perform Find).
    find: bool,
    /// The related occurrence (`[128]` key 17, Go to Related Record).
    related: bool,
    /// What the editor leaves as stored.
    note: Option<&'static str>,
}

const DIALOG: (u32, &str, bool) = (opt::NO_DIALOG, "With dialog", true);
const SELECT: (u32, &str, bool) = (opt::SELECT, "Select entire contents", false);
const FOLDERS: (u32, &str, bool) = (0x200, "Create folders", false);
const AUTO_OPEN: (u32, &str, bool) = (0x2000_0000, "Automatically open", false);
const LOCK: (u32, &str, bool) = (0x8_0000, "Lock", false);
const CURRENT_FILE: (u32, &str, bool) = (0x8000_0000, "Current file only", false);
const SHOW_HIDE: &[(u16, &str)] = &[(1, "Show"), (2, "Hide"), (3, "Toggle")];
const WINDOW: &[(u16, &str)] = &[(0, "Current Window"), (1, "Window Name")];
/// Write / Read from Data File (FORMAT.md §8, data file steps).
const CHARSETS: &[(u16, &str)] = &[(1, "UTF-16"), (2, "UTF-8"), (3, "Bytes")];
const GEOMETRY: &[(u32, &str)] = &[
    (0, "Window Name:"),
    (1, "Height:"),
    (2, "Width:"),
    (3, "Top:"),
    (4, "Left:"),
];

/// The editor shape of a step kept raw, `None` for the steps whose
/// parameters BaseCraft cannot write (they are listed as stored).
fn shape(step: u16) -> Option<Shape> {
    let s = Shape::default();
    Some(match step {
        // On/off and one-of-a-list steps.
        29 | 166 => Shape {
            args: SHOW_HIDE,
            flags: &[LOCK],
            ..s
        },
        92 => Shape {
            args: SHOW_HIDE,
            ..s
        },
        30 => Shape {
            args: &[(1, "Form"), (2, "List"), (3, "Table"), (4, "Cycle")],
            ..s
        },
        97 => Shape {
            args: &[
                (1, "25%"),
                (2, "50%"),
                (3, "75%"),
                (4, "100%"),
                (5, "150%"),
                (6, "200%"),
                (7, "300%"),
                (8, "400%"),
                (9, "Zoom In"),
                (10, "Zoom Out"),
            ],
            flags: &[LOCK],
            ..s
        },
        31 => Shape {
            args: &[
                (1, "Resize to Fit"),
                (2, "Maximize"),
                (3, "Minimize"),
                (4, "Restore"),
                (5, "Hide"),
            ],
            ..s
        },
        120 => Shape {
            args: &[
                (1, "Tile Horizontally"),
                (2, "Tile Vertically"),
                (3, "Cascade Window"),
                (4, "Bring All to Front"),
            ],
            ..s
        },
        81 => Shape {
            args: &[
                (1, "Home"),
                (2, "End"),
                (3, "Page Up"),
                (4, "Page Down"),
                (5, "To Selection"),
            ],
            ..s
        },
        45 => Shape {
            args: &[(1, "Undo"), (2, "Redo"), (3, "Toggle")],
            ..s
        },
        168 => Shape {
            flags: &[(opt::ON, "On", false)],
            ..s
        },
        205 => Shape {
            flags: &[
                (0x1000, "Skip auto-enter options", false),
                (0x100, "Skip data entry validation", false),
                (0x200, "Override ESS locking conflicts", false),
            ],
            ..s
        },
        42 | 43 => Shape {
            flags: &[DIALOG],
            ..s
        },
        // A calculation.
        200 => Shape {
            flags: &[(opt::ON, "On", false)],
            calcs: &[(0, "Custom debug info:")],
            ..s
        },
        111 => Shape {
            flags: &[DIALOG],
            calcs: &[(0, "URL:")],
            ..s
        },
        147 => Shape {
            calcs: &[(0, "Target field name:"), (1, "Value:")],
            ..s
        },
        150 => Shape {
            calcs: &[(0, "Search:")],
            ..s
        },
        66 => Shape {
            calcs: &[(0, "Text:")],
            ..s
        },
        65 => Shape {
            flags: &[DIALOG],
            calcs: &[(0, "Phone number:")],
            ..s
        },
        63 => Shape {
            flags: &[DIALOG],
            calcs: &[
                (0, "To:"),
                (1, "CC:"),
                (2, "BCC:"),
                (3, "Subject:"),
                (4, "Message:"),
            ],
            ..s
        },
        196 => Shape {
            calcs: &[(0, "File ID:")],
            ..s
        },
        74 => Shape {
            args: &[(1, "Current Layout"), (5, "Layout")],
            related: true,
            layout: true,
            flags: &[
                (0x200_0000, "Show only related records", false),
                (0x200, "Match all records in current found set", false),
                (0x2_0000, "Show in new window", false),
                (0x100, "Use external table's layouts", false),
            ],
            calcs: GEOMETRY,
            note: Some("The new window's style is kept as stored."),
            ..s
        },
        // Character set in bytes 22–23, the file id at parameter 0, a
        // count or position at parameter 1 (option `0x8000`, `set_slot`).
        192 => Shape {
            args: CHARSETS,
            flags: &[(0x200, "Append line feed", false)],
            target: Tgt::FieldOrVariable,
            calcs: &[(0, "File ID:")],
            ..s
        },
        193 => Shape {
            args: CHARSETS,
            target: Tgt::FieldOrVariable,
            calcs: &[(0, "File ID:"), (1, "Amount:")],
            ..s
        },
        194 => Shape {
            target: Tgt::FieldOrVariable,
            calcs: &[(0, "File ID:")],
            ..s
        },
        195 => Shape {
            calcs: &[(0, "File ID:"), (1, "New position:")],
            ..s
        },
        207 => Shape {
            flags: &[(0x100, "Condition", false), (0x200, "Error code", false)],
            calcs: &[(0, "Condition:"), (1, "Error code:"), (2, "Error message:")],
            ..s
        },
        146 => Shape {
            args: &[
                (1, "Reset"),
                (2, "Reload"),
                (3, "Go Forward"),
                (4, "Go Back"),
                (5, "Go to URL"),
            ],
            calcs: &[(0, "Object Name:"), (1, "URL:")],
            ..s
        },
        181 => Shape {
            flags: &[(0x100, "Allow folder creation", false)],
            texts: &[(0, "Target variable:")],
            calcs: &[(3, "Dialog title:"), (4, "Default location:")],
            ..s
        },
        148 => Shape {
            script: true,
            calcs: &[(0, "Parameter:"), (1, "Interval (seconds):")],
            ..s
        },
        // A target field (and a calculation).
        11 | 12 | 46 | 47 | 49 => Shape {
            flags: &[SELECT],
            target: Tgt::Field,
            ..s
        },
        48 => Shape {
            flags: &[SELECT, (0x200, "Paste without style", false)],
            target: Tgt::Field,
            ..s
        },
        13 | 14 | 60 => Shape {
            flags: &[SELECT],
            target: Tgt::FieldOrVariable,
            ..s
        },
        77 => Shape {
            flags: &[SELECT],
            target: Tgt::FieldOrVariable,
            calcs: &[(0, "Calculated result:")],
            ..s
        },
        116 => Shape {
            target: Tgt::Field,
            calcs: &[(0, "Value:")],
            ..s
        },
        130 => Shape {
            target: Tgt::Field,
            calcs: &[(0, "Start:"), (1, "End:")],
            ..s
        },
        160 => Shape {
            flags: &[
                SELECT,
                DIALOG,
                (0x1000_0000, "Verify SSL Certificates", false),
                (0x100, "Do not automatically encode URL", false),
            ],
            target: Tgt::FieldOrVariable,
            calcs: &[(0, "URL:"), (1, "cURL options:")],
            ..s
        },
        // Layout, record and window choices.
        99 => Shape {
            args: &[
                (1, "First"),
                (2, "Last"),
                (3, "Previous"),
                (4, "Next"),
                (5, "By Calculation"),
            ],
            flags: &[
                SELECT,
                (opt::EXIT_AFTER_LAST, "Exit after last", false),
                DIALOG,
            ],
            calcs: &[(0, "Calculation:")],
            arg0: Some(5),
            ..s
        },
        122 => Shape {
            args: &[(1, "Current Layout"), (5, "Layout")],
            layout: true,
            calcs: GEOMETRY,
            ..s
        },
        121 | 123 => Shape {
            args: WINDOW,
            flags: &[CURRENT_FILE],
            calcs: &[(0, "Window Name:")],
            arg0: Some(1),
            ..s
        },
        119 => Shape {
            args: WINDOW,
            flags: &[CURRENT_FILE],
            calcs: GEOMETRY,
            arg0: Some(1),
            ..s
        },
        124 => Shape {
            args: WINDOW,
            flags: &[CURRENT_FILE],
            calcs: &[(0, "Window Name:"), (1, "New title:")],
            arg0: Some(1),
            ..s
        },
        126 | 127 => Shape {
            flags: &[(opt::RESTORE, "Specify find requests", false)],
            find: true,
            ..s
        },
        // Files and dialogs.
        37 => Shape {
            args: &[
                (1, "Copy of current file"),
                (2, "Compacted copy (smaller)"),
                (3, "Clone (no records)"),
                (4, "Self-contained copy (single file)"),
            ],
            flags: &[AUTO_OPEN, FOLDERS],
            path: Some(0),
            ..s
        },
        143 | 144 => Shape {
            flags: &[DIALOG, FOLDERS],
            path: Some(0),
            note: Some("Other options are kept as stored."),
            ..s
        },
        132 => Shape {
            flags: &[FOLDERS, AUTO_OPEN],
            target: Tgt::Field,
            path: Some(0),
            ..s
        },
        35 => Shape {
            flags: &[
                DIALOG,
                (opt::RESTORE, "Specify import order", false),
                (0x1000_0000, "Verify SSL Certificates", false),
            ],
            path: Some(0),
            note: Some("The source and the field mapping are kept as stored."),
            ..s
        },
        36 => Shape {
            flags: &[
                DIALOG,
                (opt::RESTORE, "Specify export order", false),
                FOLDERS,
                AUTO_OPEN,
            ],
            path: Some(0),
            note: Some("The export order is kept as stored."),
            ..s
        },
        188 | 189 | 191 => Shape {
            target: Tgt::FieldOrVariable,
            path: Some(0x20),
            ..s
        },
        199 => Shape {
            path: Some(0x20),
            calcs: &[(0, "New name:")],
            ..s
        },
        203 => Shape {
            flags: &[SELECT],
            target: Tgt::FieldOrVariable,
            calcs: &[(0, "Request:")],
            ..s
        },
        190 | 197 => Shape {
            flags: &[FOLDERS],
            path: Some(0x20),
            ..s
        },
        _ => return None,
    })
}

fn set_bit(o: &mut u32, bit: u32, on: bool) {
    *o = if on { *o | bit } else { *o & !bit };
}

/// Bytes 6–19 of `st` (its inline references) as `fmp12` writes them for
/// step `tmp` with `params`.
fn inline_from(st: &mut Step, tmp: u16, params: StepParams) {
    let mut t = Step::new(tmp);
    t.params = params;
    t.rewrite();
    // A step record is 28 bytes (the last one read may be trimmed).
    if st.raw.len() < 28 {
        st.raw.resize(28, 0);
    }
    st.raw[6..20].copy_from_slice(&t.raw[6..20]);
}

/// The editor of a step kept raw: writes bytes 22–23, the option bits,
/// the inline references and the parameter tree through `fmp12`'s
/// encoders. Returns the calculations to edit.
fn raw_edit(
    ui: &mut egui::Ui,
    st: &mut Step,
    sh: &Shape,
    doc: &Doc,
    scripts: &[(u32, String)],
    bufs: &mut BTreeMap<Slot, String>,
) -> Vec<(&'static str, Slot)> {
    if sh.related {
        related_ui(ui, st, doc);
    }
    if !sh.args.is_empty() {
        let cur = sh
            .args
            .iter()
            .find(|a| a.0 == st.arg)
            .map_or(if st.arg == 0 { "" } else { "?" }, |a| tw(a.1));
        egui::ComboBox::from_id_salt("raw_arg")
            .selected_text(cur)
            .show_ui(ui, |ui| {
                for (v, n) in sh.args {
                    ui.selectable_value(&mut st.arg, *v, tw(n));
                }
            });
        // SCR-16 v1.4 §2.5.1: an option set has flags 0002.
        if matches!(st.id, 120 | 81) && st.arg != 0 {
            st.options |= 0x2;
        }
    }
    for (bit, label, off) in sh.flags {
        let mut on = (st.options & bit != 0) != *off;
        if ui.checkbox(&mut on, tw(label)).changed() {
            set_bit(&mut st.options, *bit, on != *off);
        }
    }
    if sh.target != Tgt::None {
        target_ui(ui, st, doc, sh.target == Tgt::FieldOrVariable);
    }
    if sh.layout && st.arg == 5 {
        let mut l = st.inline_id();
        let cur = l
            .and_then(|l| doc.db.layouts.iter().find(|x| x.id == l))
            .map_or("?", |x| x.name.as_str());
        egui::ComboBox::from_id_salt("raw_layout")
            .selected_text(cur)
            .show_ui(ui, |ui| {
                for x in &doc.layouts {
                    ui.selectable_value(&mut l, Some(x.id), &x.name);
                }
            });
        if l != st.inline_id()
            && let Some(l) = l
        {
            let dest = LayoutDest::Layout(l);
            let params = StepParams::GoToLayout { dest, animation: 0 };
            inline_from(st, id::GO_TO_LAYOUT, params);
        }
    }
    if sh.script {
        let mut script = st.inline_id();
        ui.horizontal(|ui| {
            ui.label(tr("Script:"));
            let cur = script
                .and_then(|s| scripts.iter().find(|x| x.0 == s))
                .map_or("?", |x| x.1.as_str());
            egui::ComboBox::from_id_salt("raw_script")
                .selected_text(cur)
                .show_ui(ui, |ui| {
                    for (sid, n) in scripts {
                        ui.selectable_value(&mut script, Some(*sid), n);
                    }
                });
        });
        if script != st.inline_id() {
            let parameter = None;
            let params = StepParams::PerformScript { script, parameter };
            inline_from(st, id::PERFORM_SCRIPT, params);
            st.options |= 0x40;
        }
    }
    if let Some(bit) = sh.path {
        path_ui(ui, st, bit, bufs);
    }
    for (p, label) in sh.texts {
        let mut t = st.raw_params.text(*p).unwrap_or_default();
        ui.horizontal(|ui| {
            let l = ui.label(tw(label));
            if ui.text_edit_singleline(&mut t).labelled_by(l.id).changed() {
                let v = (!t.is_empty()).then_some(t.as_str());
                st.raw_params.set_text(*p, v);
            }
        });
    }
    if sh.find {
        let before = fmp12::scripts::find_requests(&st.raw_params);
        let mut requests = before.clone();
        let mut restore = st.options & opt::RESTORE != 0;
        find_requests_ui(ui, doc, &mut requests, &mut restore);
        set_bit(&mut st.options, opt::RESTORE, restore);
        if requests != before {
            // Written as Perform Find writes its requests.
            let mut t = Step::new(id::PERFORM_FIND);
            t.raw_params = std::mem::take(&mut st.raw_params);
            t.params = StepParams::Find {
                pause: false,
                restore,
                requests,
            };
            t.rewrite();
            st.raw_params = t.raw_params;
        }
    }
    if let Some(n) = sh.note {
        ui.label(RichText::new(tw(n)).color(Color32::GRAY));
    }
    sh.calcs
        .iter()
        .filter(|(p, _)| *p != 0 || sh.arg0.is_none_or(|a| a == st.arg))
        .map(|(p, l)| (tw(l), Slot::Param(*p)))
        .collect()
}

/// Go to Related Record's occurrence, `[128]` key 17 = `03 D0 hi lo`
/// (`fmp12::graph::to_ref`); its option `0x8` follows the inline layout.
fn related_ui(ui: &mut egui::Ui, st: &mut Step, doc: &Doc) {
    let key = st.raw_params.get(&[128], 17);
    let cur = key.as_deref().and_then(fmp12::graph::to_ref);
    let mut to = cur;
    ui.horizontal(|ui| {
        let l = ui.label(tw("Related table:"));
        let name = to
            .and_then(|t| doc.db.occurrences.iter().find(|o| o.id == t))
            .map_or("?", |o| o.name.as_str());
        egui::ComboBox::from_id_salt("raw_related")
            .selected_text(name)
            .show_ui(ui, |ui| {
                for o in &doc.db.occurrences {
                    ui.selectable_value(&mut to, Some(o.id), &o.name);
                }
            })
            .response
            .labelled_by(l.id);
    });
    if to != cur
        && let Some(t) = to
    {
        let [hi, lo] = (t.saturating_sub(128) as u16).to_be_bytes();
        st.raw_params.put(&[128], 17, vec![3, 0xD0, hi, lo]);
    }
    set_bit(&mut st.options, 0x8, st.arg == 5);
}

/// A target field, or a variable (`[160]` key 1) when `var`: written as
/// Insert Text writes its target (option `0x1` a target, `0x4` a variable).
fn target_ui(ui: &mut egui::Ui, st: &mut Step, doc: &Doc, var: bool) {
    let v0 = st.raw_params.text(32).filter(|_| var).unwrap_or_default();
    let f0 = st.inline_field().filter(|_| v0.is_empty());
    let (mut f, mut v) = (f0, v0.clone());
    ui.horizontal(|ui| {
        ui.label(tr("Field:"));
        field_picker(ui, "raw_field", doc, &mut f);
        if f.is_some() && ui.small_button("\u{2715}").clicked() {
            f = None;
        }
        if var {
            let l = ui.label(tr("or variable:"));
            ui.text_edit_singleline(&mut v).labelled_by(l.id);
        }
    });
    if f != f0 && f.is_some() {
        v.clear();
    }
    if f == f0 && v == v0 {
        return;
    }
    let target = match (f, v.is_empty()) {
        (_, false) => Target::Variable(v.clone()),
        (Some(f), true) => Target::Field(f),
        (None, true) => Target::None,
    };
    let any = target != Target::None;
    let params = StepParams::InsertText {
        target,
        text: String::new(),
        select: false,
    };
    inline_from(st, id::INSERT_TEXT, params);
    st.raw_params
        .set_text(32, (!v.is_empty()).then_some(v.as_str()));
    set_bit(&mut st.options, 0x1, any);
    set_bit(&mut st.options, 0x4, !v.is_empty());
}

/// The path list (`[128]` key 130), one path per line; `bit` is the
/// option the step sets when it has one.
fn path_ui(ui: &mut egui::Ui, st: &mut Step, bit: u32, bufs: &mut BTreeMap<Slot, String>) {
    let buf = bufs.entry(Slot::Path).or_insert_with(|| {
        st.raw_params
            .get(&[128], 130)
            .map(|b| script::files::decode_path_list(&b).join("\n"))
            .unwrap_or_default()
    });
    let l = ui.label(tw("File (one path per line):"));
    let r = ui
        .add(egui::TextEdit::multiline(buf).desired_rows(2))
        .labelled_by(l.id);
    if !r.changed() {
        return;
    }
    let paths: Vec<&str> = buf
        .lines()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .collect();
    // ponytail: an emptied list leaves an empty `[128]` node behind.
    if paths.is_empty() {
        st.raw_params.kv.remove(&(vec![128], 130));
    } else {
        let b = script::files::encode_path_list(&paths);
        st.raw_params.put(&[128], 130, b);
    }
    set_bit(&mut st.options, bit, !paths.is_empty());
}

/// A step whose parameters BaseCraft cannot write: its parameters as
/// text, left as stored.
fn stored_params(ui: &mut egui::Ui, st: &Step, names: &Names) {
    let p = &st.raw_params;
    // Keys 216/217 of the node: the step's UUIDs.
    let bare = p.long.is_empty()
        && p.kv
            .keys()
            .all(|(path, k)| path.is_empty() && matches!(k, 216 | 217));
    if bare && st.arg == 0 && st.options & !opt::CALC == 0 {
        ui.label(RichText::new(tr("This step has no options")).color(Color32::GRAY));
        return;
    }
    ui.label(
        RichText::new(tw("BaseCraft keeps this step's options as stored:")).color(Color32::GRAY),
    );
    ui.label(RichText::new(text::step_text_in(st, names, french())).monospace());
    for q in 0..64 {
        let v = match (p.calc(q), p.text(q)) {
            (Some(c), _) => names.calc(&c),
            (None, Some(t)) => format!("\"{t}\""),
            _ => continue,
        };
        ui.label(RichText::new(format!("{q}: {v}")).monospace());
    }
}

/// Specify Calculation's body: the fields of a table occurrence, the
/// functions and `Get` flags, the operators and the formula (Script
/// Workspace, Manage Database).
pub(crate) fn calc_editor(
    ui: &mut egui::Ui,
    db: &engine::Database,
    to: &mut u32,
    search: &mut String,
    text: &mut String,
) {
    ui.columns(2, |cols| {
        // Fields of a table occurrence.
        let ui = &mut cols[0];
        let cur = db
            .occurrences
            .iter()
            .find(|o| o.id == *to)
            .map_or("?", |o| o.name.as_str());
        egui::ComboBox::from_id_salt("calc_to")
            .selected_text(cur)
            .show_ui(ui, |ui| {
                for o in &db.occurrences {
                    ui.selectable_value(to, o.id, &o.name);
                }
            });
        let to_name = cur.to_string();
        egui::ScrollArea::vertical()
            .id_salt("calc_fields")
            .max_height(150.0)
            .show(ui, |ui| {
                for f in db
                    .table_of(*to)
                    .map(|t| t.fields.as_slice())
                    .unwrap_or_default()
                {
                    if ui.selectable_label(false, &f.name).double_clicked() {
                        text.push_str(&format!("{to_name}::{}", f.name));
                    }
                }
            });
        // Functions and Get flags.
        let ui = &mut cols[1];
        ui.add(egui::TextEdit::singleline(search).hint_text(tr("Search functions")));
        let (funcs, flags) = fmp12::calc::function_names();
        let q = search.to_lowercase();
        egui::ScrollArea::vertical()
            .id_salt("calc_funcs")
            .max_height(150.0)
            .show(ui, |ui| {
                for f in funcs.iter().filter(|f| f.to_lowercase().contains(&q)) {
                    if ui.selectable_label(false, *f).double_clicked() {
                        text.push_str(&format!("{f} ( )"));
                    }
                }
                for f in flags.iter().filter(|f| f.to_lowercase().contains(&q)) {
                    let g = format!("Get ( {f} )");
                    if ui.selectable_label(false, &g).double_clicked() {
                        text.push_str(&g);
                    }
                }
            });
    });
    ui.horizontal_wrapped(|ui| {
        for op in [
            "+", "-", "*", "/", "^", "&", "=", "\u{2260}", "<", ">", "\u{2264}", "\u{2265}", "and",
            "or", "not", "\"\"", "\u{B6}", "( )",
        ] {
            if ui.small_button(op).clicked() {
                text.push_str(&format!(" {op} "));
            }
        }
    });
    ui.add(
        egui::TextEdit::multiline(text)
            .code_editor()
            .desired_rows(6)
            .desired_width(f32::INFINITY),
    );
}

/// The stored find requests of Perform Find, Enter Find Mode and
/// Constrain / Extend Found Set.
fn find_requests_ui(
    ui: &mut egui::Ui,
    doc: &Doc,
    requests: &mut Vec<FindRequest>,
    restore: &mut bool,
) {
    let mut remove = None;
    for (r, q) in requests.iter_mut().enumerate() {
        ui.horizontal(|ui| {
            ui.label(format!("{} {}", tr("Request"), r + 1));
            ui.checkbox(&mut q.omit, tr("Omit"));
            if ui.small_button("\u{2715}").clicked() {
                remove = Some(r);
            }
        });
        let mut drop = None;
        for (k, (f, t)) in q.criteria.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                ui.add_space(16.0);
                let mut ff = Some(*f);
                field_picker(ui, ("find", r, k), doc, &mut ff);
                if let Some(x) = ff {
                    *f = x;
                }
                ui.text_edit_singleline(t);
                if ui.small_button("\u{2715}").clicked() {
                    drop = Some(k);
                }
            });
        }
        if let Some(k) = drop {
            q.criteria.remove(k);
        }
        ui.horizontal(|ui| {
            ui.add_space(16.0);
            if ui.small_button(tr("Add criterion")).clicked()
                && let Some(f) = first_field(doc)
            {
                q.criteria.push((f, String::new()));
            }
        });
    }
    if let Some(r) = remove {
        requests.remove(r);
    }
    if ui.button(tr("New Request")).clicked() {
        requests.push(FindRequest::default());
        *restore = true;
    }
}

/// The first field of the first table occurrence (new sort keys, criteria).
fn first_field(doc: &Doc) -> Option<FieldRef> {
    let l = doc.layouts.first()?;
    let to = (l.table_occurrence & 0xFFF) as u32;
    let f = doc.db.table_of(to)?.fields.first()?;
    Some(FieldRef {
        to,
        field: f.id,
        repetition: 1,
    })
}

/// Table occurrence and field pop-up menus.
fn field_picker(
    ui: &mut egui::Ui,
    salt: impl std::hash::Hash + Copy + std::fmt::Debug,
    doc: &Doc,
    f: &mut Option<FieldRef>,
) {
    let to = f
        .map(|x| x.to)
        .or_else(|| doc.db.occurrences.first().map(|o| o.id));
    let to_name = to
        .and_then(|t| doc.db.occurrences.iter().find(|o| o.id == t))
        .map_or("?", |o| o.name.as_str());
    let mut new_to = to;
    egui::ComboBox::from_id_salt(("fp_to", salt))
        .selected_text(to_name)
        .show_ui(ui, |ui| {
            for o in &doc.db.occurrences {
                ui.selectable_value(&mut new_to, Some(o.id), &o.name);
            }
        });
    let Some(t) = new_to else { return };
    let fields = doc
        .db
        .table_of(t)
        .map(|x| x.fields.as_slice())
        .unwrap_or_default();
    let cur = f
        .filter(|x| x.to == t)
        .and_then(|x| fields.iter().find(|y| y.id == x.field))
        .map_or("?", |y| y.name.as_str());
    egui::ComboBox::from_id_salt(("fp_field", salt))
        .selected_text(cur)
        .show_ui(ui, |ui| {
            for y in fields {
                if ui
                    .selectable_label(f.is_some_and(|x| x.to == t && x.field == y.id), &y.name)
                    .clicked()
                {
                    *f = Some(FieldRef {
                        to: t,
                        field: y.id,
                        repetition: 1,
                    });
                }
            }
        });
}

/// The tests' click on `item` of the workspace's own menu `menu`.
#[cfg(test)]
pub(crate) fn click_menu(
    h: &mut egui_kittest::Harness<'_, crate::App>,
    menu: &'static str,
    item: &str,
) {
    use egui_kittest::kittest::Queryable;
    h.get_all_by_value(tw(menu)).last().unwrap().click();
    h.run_steps(2);
    h.get_by_label(item).click();
    h.run_steps(2);
}

#[cfg(test)]
mod kittests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    use super::*;
    use crate::App;

    /// Tasks with the Script Workspace open.
    fn workspace() -> Option<Harness<'static, App>> {
        let mut app = crate::tests::template("Tasks")?;
        app.doc.as_mut()?.path = None;
        let mut h = crate::ui_tests::harness_for(app);
        h.run_steps(3);
        h.key_press_modifiers(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::S,
        );
        h.run_steps(3);
        assert!(h.state().workspace.open);
        Some(h)
    }

    /// Adds step `id` from the palette (searched by name).
    fn add(h: &mut Harness<'_, App>, id: u16) {
        h.state_mut().workspace.search.clear();
        h.run_steps(1);
        h.get_by_label(tw("Find Step")).focus();
        h.run_steps(1);
        h.get_by_label(tw("Find Step"))
            .type_text(&step_label(id).unwrap().to_lowercase());
        h.run_steps(2);
        // Favorites and its category list some steps twice.
        h.get_all_by_label(step_label(id).unwrap())
            .next()
            .unwrap()
            .click();
        h.run_steps(2);
    }

    /// Replaces the text of the field labelled `label`, then leaves it.
    /// The text box named `label` (a caption may share its name).
    fn text_box<'a>(h: &'a Harness<'_, App>, label: &'a str) -> egui_kittest::Node<'a> {
        use egui::accesskit::Role;
        h.get_all_by_label(label)
            .find(|n| {
                matches!(
                    n.accesskit_node().role(),
                    Role::TextInput | Role::MultilineTextInput
                )
            })
            .unwrap()
    }

    fn retype(h: &mut Harness<'_, App>, label: &str, text: &str) {
        h.get_by_label(label).focus();
        h.run_steps(1);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(1);
        h.get_by_label(label).type_text(text);
        h.run_steps(1);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
    }

    fn steps(h: &Harness<'_, App>, name: &str) -> Vec<Step> {
        let ws = &h.state().workspace;
        let s = ws.scripts.iter().find(|s| s.name == name).unwrap();
        s.steps.clone()
    }

    /// The workspace's scripts saved (as its Save does), then File › Save
    /// to a copy, read back from the file.
    fn save_and_read(h: &mut Harness<'_, App>, file: &str) -> Vec<Script> {
        h.state_mut().workspace.save = true;
        h.run_steps(2);
        let out = std::env::temp_dir().join(file);
        h.state_mut().doc.as_mut().unwrap().path = Some(out.clone());
        let ctx = h.ctx.clone();
        h.state_mut().save(&ctx);
        h.run_steps(3);
        assert!(h.state().messages.is_empty(), "{:?}", h.state().messages);
        let back = fmp12::scripts::scripts(&fmp12::File::open(&out).unwrap()).unwrap();
        let _ = std::fs::remove_file(out);
        back
    }

    fn calc_text(h: &Harness<'_, App>, c: Option<&Calc>) -> String {
        let db = &h.state().doc.as_ref().unwrap().db;
        let names = Names { db, scripts: &[] };
        c.map(|c| names.calc(c)).unwrap_or_default()
    }

    /// VIS-07 v1.2: 26, 41 and 54 cells.
    #[test]
    fn step_line_cells() {
        assert_eq!(super::line_cells("Afficher tous les enreg."), 26);
        assert_eq!(
            super::line_cells("Afficher enreg/requête/page [Premièr(e)]"),
            41
        );
        assert_eq!(
            super::line_cells("Valider enreg./requêtes [Avec boîte de dialogue:Non]"),
            54
        );
    }

    /// IO-05 v1.1 I11: an ODBC import's query is cut by width with « … »;
    /// the line wraps part by part; a short query is shown whole.
    #[test]
    fn odbc_line_by_width() {
        let line = |dsn: &str, q: &str| {
            format!(
                "Importer enregistrements [Avec boîte de dialogue:Non; Table: fnd; DSN : {dsn}; Texte SQL : {q}; Ajouter; Windows ANSI]"
            )
        };
        let q = "SELECT abcdefghijklmnopqrstuvwxyz0123456789";
        let t = line("BCTEST", q);
        assert_eq!(super::wrap_odbc(&t, q, 400), vec![t.clone()]);
        let cut = |cells: usize, n: usize| {
            let rows = super::wrap_odbc(&t, q, cells);
            assert!(rows[1..].iter().all(|r| super::line_cells(r) <= cells));
            assert!(rows.iter().any(|r| r.starts_with("Table: ")));
            // I15: the method and the character set share a row.
            assert!(rows.iter().any(|r| r == "Ajouter; Windows ANSI]"));
            rows.contains(&format!("DSN : BCTEST; Texte SQL : {}\u{2026}; ", &q[..n]))
        };
        // Narrower, fewer characters of the query.
        assert!(cut(50, 19));
        assert!(cut(46, 15));
        // I15: a 130-character DSN is cut inside; no *Texte SQL*.
        let dsn = "d".repeat(130);
        let rows = super::wrap_odbc(&line(&dsn, q), q, 50);
        assert!(
            rows.iter()
                .any(|r| r.starts_with("DSN : ddd") && r.ends_with("\u{2026}; "))
        );
        assert!(!rows.iter().any(|r| r.contains("Texte SQL")));
        let short = "SELECT nom FROM clients";
        let rows = super::wrap_odbc(&line("BCTEST", short), short, 60);
        assert!(
            rows.iter()
                .any(|r| r.contains(&format!("Texte SQL : {short}; ")))
        );
    }

    /// SCR-16 v1.2 §2.4 (W12–W16): New Window's options dialog. Each
    /// style writes its default and greys the boxes §2.4 greys; the
    /// options start collapsed; clearing *Estomper* on a Card writes
    /// `C0010010`; *Annuler* puts the step back.
    #[test]
    fn new_window_options_dialog() {
        use fmstore::windows::{DEFAULTS, option_enabled, value_of};
        let Some(mut h) = workspace() else {
            return;
        };
        h.get_by_label(tr("New Script")).click();
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        let name = tr("New Script");
        add(&mut h, id::NEW_WINDOW);
        let style = |h: &Harness<'_, App>| {
            let st = &steps(h, name)[0];
            value_of(st.raw_params.get(&[128], 3).as_deref())
        };
        assert_eq!(style(&h), DEFAULTS[0]);
        h.get_by_label(tw("Options…")).click();
        h.run_steps(3);
        let label = |l: &'static str| tw(l);
        // *Options de la fenêtre* starts collapsed.
        assert!(
            h.query_all_by_label(label("Dim parent window"))
                .next()
                .is_none()
        );
        h.get_by_label(label("Window Options")).click();
        h.run_steps(2);
        let enabled = |h: &Harness<'_, App>, l: &'static str| {
            !h.get_all_by_label(label(l))
                .last()
                .unwrap()
                .accesskit_node()
                .is_disabled()
        };
        for (k, n) in NW_STYLES.iter().enumerate() {
            h.get_all_by_label(label(n)).last().unwrap().click();
            h.run_steps(2);
            assert_eq!(style(&h), DEFAULTS[k], "{n}");
            for (bit, l) in NW_OPTIONS {
                assert_eq!(enabled(&h, l), option_enabled(k as u8, bit), "{n} {l}");
            }
        }
        // Card: only *Fermer* and *Estomper* can change.
        assert!(enabled(&h, "Close") && enabled(&h, "Dim parent window"));
        assert!(!enabled(&h, "Resize") && !enabled(&h, "Toolbars"));
        h.get_all_by_label(label("Dim parent window"))
            .last()
            .unwrap()
            .click();
        h.run_steps(2);
        assert_eq!(style(&h), 0xC001_0010);
        crate::ui_tests::shot(&mut h, "ws_new_window_options");
        h.get_by_label("OK").click();
        h.run_steps(3);
        assert!(!h.state().workspace.ed.dialog_open());
        assert_eq!(style(&h), 0xC001_0010);
        // *Annuler* gives the step back.
        h.get_by_label(tw("Options…")).click();
        h.run_steps(3);
        h.get_all_by_label(label("Document"))
            .last()
            .unwrap()
            .click();
        h.run_steps(2);
        assert_eq!(style(&h), DEFAULTS[0]);
        h.get_all_by_label(tr("Cancel")).last().unwrap().click();
        h.run_steps(3);
        assert_eq!(style(&h), 0xC001_0010);
    }

    /// SCR-16 v1.4 §2.4.1 (W20, W21): Go to Related Record in a new window
    /// opens the New Window options; OK with the style untouched writes
    /// nothing (never set), Card writes its default. §2.5.1 (W22, W23): a
    /// new Arrange All Windows / Scroll Window has no option and flags 0;
    /// one picked is stored with flags 0002.
    #[test]
    fn related_window_style_and_window_options() {
        use fmstore::windows::DEFAULTS;
        let Some(mut h) = workspace() else {
            return;
        };
        h.get_by_label(tr("New Script")).click();
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        let name = tr("New Script");
        add(&mut h, 74);
        let key3 = |h: &Harness<'_, App>| steps(h, name)[0].raw_params.get(&[128], 3);
        assert!(h.query_by_label(tw("Options…")).is_none());
        h.get_by_label(tw("Show in new window")).click();
        h.run_steps(2);
        h.get_by_label(tw("Options…")).click();
        h.run_steps(3);
        h.get_by_label("OK").click();
        h.run_steps(3);
        assert_eq!(key3(&h), None, "W21");
        h.get_by_label(tw("Options…")).click();
        h.run_steps(3);
        h.get_all_by_label(tw("Card")).last().unwrap().click();
        h.run_steps(2);
        h.get_by_label("OK").click();
        h.run_steps(3);
        assert_eq!(key3(&h), Some(DEFAULTS[3].to_be_bytes().to_vec()), "W20");
        for (code, pick, want) in [(120, "Tile Vertically", 2), (81, "Page Down", 4)] {
            add(&mut h, code);
            let last = |h: &Harness<'_, App>| {
                let st = steps(h, name);
                let s = st.iter().find(|s| s.id == code).unwrap().clone();
                (s.arg, s.options)
            };
            assert_eq!(last(&h), (0, 0), "{code} new");
            h.get_all_by_role(egui::accesskit::Role::ComboBox)
                .last()
                .unwrap()
                .click();
            h.run_steps(2);
            h.get_all_by_label(tw(pick)).last().unwrap().click();
            h.run_steps(2);
            assert_eq!(last(&h), (want, 2), "{code} {pick}");
        }
    }

    /// REC-07 v1.5 §2.11 T40–T41: Open Transaction comes with Commit
    /// Transaction (as If with End If, Loop with End Loop); the new step
    /// is selected and its options show at once, the three boxes off.
    #[test]
    fn open_transaction_adds_commit() {
        let Some(mut h) = workspace() else {
            return;
        };
        // Open Transaction last: its script stays selected.
        let pairs = [
            (id::IF, id::END_IF),
            (id::LOOP, id::END_LOOP),
            (id::OPEN_TRANSACTION, id::COMMIT_TRANSACTION),
        ];
        for (open, close) in pairs {
            // The list soon holds a « New Script » too: the toolbar's action.
            h.state_mut().workspace.new_script();
            h.run_steps(2);
            h.key_press(egui::Key::Enter);
            h.run_steps(2);
            add(&mut h, open);
            let ws = &h.state().workspace;
            let s = ws
                .scripts
                .iter()
                .find(|s| Some(s.id) == ws.selected)
                .unwrap();
            let ids: Vec<u16> = s.steps.iter().map(|s| s.id).collect();
            assert_eq!(ids, [open, close]);
            assert_eq!(ws.step, Some(0));
            assert_eq!(s.steps[0].options, 0);
        }
        for l in [
            "Skip auto-enter options",
            "Skip data entry validation",
            "Override ESS locking conflicts",
        ] {
            let n = h.get_by_label(tw(l));
            assert_eq!(
                n.accesskit_node().toggled(),
                Some(egui::accesskit::Toggled::False),
                "{l}"
            );
        }
    }

    /// Set Error Capture [Off], Show Custom Dialog (title, message, two
    /// buttons), Go to Record [Next; Exit after last] and Open URL [No
    /// dialog; URL] edited in the parameter panel, saved, read back.
    #[test]
    fn step_options_edited_and_saved() {
        let Some(mut h) = workspace() else {
            return;
        };
        h.get_by_label(tr("New Script")).click();
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        let name = tr("New Script");

        add(&mut h, id::SET_ERROR_CAPTURE);
        assert_eq!(steps(&h, name)[0].params, StepParams::Switch(true));
        h.get_by_label(tr("On")).click();
        h.run_steps(2);
        assert_eq!(steps(&h, name)[0].params, StepParams::Switch(false));

        add(&mut h, id::SHOW_CUSTOM_DIALOG);
        // VIS-31: its options dialog; the button labels are calculations.
        h.get_by_label(tw("Options…")).click();
        h.run_steps(3);
        for (label, text) in [
            (tw("Title"), "\"Hello\""),
            (tw("Message"), "\"Continue?\""),
            (tw("Default Button"), "\"Yes\""),
            (tw("Button 2"), "\"No\""),
        ] {
            text_box(&h, label).focus();
            h.run_steps(1);
            h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            h.run_steps(1);
            text_box(&h, label).type_text(text);
            h.run_steps(2);
        }
        crate::ui_tests::shot(&mut h, "ws_raw_custom_dialog");
        h.get_by_label("OK").click();
        h.run_steps(3);

        add(&mut h, id::GO_TO_RECORD);
        for (cur, pick) in [("Next", "First"), ("First", "Next")] {
            h.get_all_by_role(egui::accesskit::Role::ComboBox)
                .find(|n| n.accesskit_node().value().as_deref() == Some(tr(cur)))
                .unwrap()
                .click();
            h.run_steps(2);
            h.get_all_by_label(tr(pick)).last().unwrap().click();
            h.run_steps(2);
        }
        h.get_by_label(tr("Exit after last")).click();
        h.run_steps(2);

        add(&mut h, 111);
        h.get_by_label(tr("With dialog")).click();
        h.run_steps(1);
        retype(&mut h, tw("URL:"), "\"https://example.com\"");
        crate::ui_tests::shot(&mut h, "ws_raw_open_url");

        let check = |h: &Harness<'_, App>, st: &[Step]| {
            assert_eq!(st.len(), 4);
            assert_eq!(st[0].params, StepParams::Switch(false));
            let StepParams::ShowCustomDialog {
                title,
                message,
                buttons,
                ..
            } = &st[1].params
            else {
                panic!("{:?}", st[1].params)
            };
            assert_eq!(calc_text(h, title.as_ref()), "\"Hello\"");
            assert_eq!(calc_text(h, message.as_ref()), "\"Continue?\"");
            let labels: Vec<String> = buttons
                .iter()
                .filter_map(|b| b.label.as_ref())
                .map(|l| calc_text(h, Some(l)))
                .collect();
            assert_eq!(labels, ["\"Yes\"", "\"No\""]);
            let StepParams::GoToRecord {
                dest,
                exit_after_last,
                ..
            } = &st[2].params
            else {
                panic!("{:?}", st[2].params)
            };
            assert_eq!((dest, *exit_after_last), (&RecordDest::Next, true));
            assert_eq!(st[3].id, 111);
            assert_eq!(st[3].options & opt::NO_DIALOG, opt::NO_DIALOG);
            assert_eq!(
                calc_text(h, st[3].raw_params.calc(0).as_ref()),
                "\"https://example.com\""
            );
            assert_ne!(st[3].options & opt::CALC, 0);
        };
        check(&h, &steps(&h, name));
        let back = save_and_read(&mut h, "basecraft_ws_raw_steps.fmp12");
        let s = back.iter().find(|s| s.name == name).unwrap();
        check(&h, &s.steps);
    }

    /// Book A8: Go to Related Record and the data file steps are edited
    /// (they were listed as stored) and read back from the saved file.
    #[test]
    fn related_record_and_data_file_editors() {
        let Some(mut h) = workspace() else {
            return;
        };
        h.get_by_label(tr("New Script")).click();
        h.run_steps(2);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        let name = tr("New Script");
        let (to, to_name) = {
            let db = &h.state().doc.as_ref().unwrap().db;
            let o = db.occurrences.last().unwrap();
            (o.id, o.name.clone())
        };
        let combo = |h: &mut Harness<'_, App>, cur: &str, pick: &str| {
            h.get_all_by_role(egui::accesskit::Role::ComboBox)
                .find(|n| n.accesskit_node().value().as_deref() == Some(cur))
                .unwrap()
                .click();
            h.run_steps(2);
            h.get_all_by_label(pick).last().unwrap().click();
            h.run_steps(2);
        };

        add(&mut h, 74);
        combo(&mut h, "?", &to_name);
        h.get_by_label(tw("Show only related records")).click();
        h.run_steps(1);
        h.get_by_label(tw("Show in new window")).click();
        h.run_steps(1);
        retype(&mut h, tw("Window Name:"), "\"Related\"");
        crate::ui_tests::shot(&mut h, "ws_raw_related_record");

        add(&mut h, 193);
        combo(&mut h, "UTF-16", "UTF-8");
        retype(&mut h, tw("File ID:"), "1");
        retype(&mut h, tw("Amount:"), "5");
        h.get_by_label(tr("or variable:")).focus();
        h.run_steps(1);
        h.get_by_label(tr("or variable:")).type_text("$data");
        h.run_steps(2);

        add(&mut h, 195);
        retype(&mut h, tw("File ID:"), "1");
        retype(&mut h, tw("New position:"), "0");
        crate::ui_tests::shot(&mut h, "ws_raw_data_file_position");

        let check = |h: &Harness<'_, App>, st: &[Step]| {
            assert_eq!(st.len(), 3);
            assert_eq!(st[0].id, 74);
            let key = st[0].raw_params.get(&[128], 17);
            assert_eq!(key.as_deref().and_then(fmp12::graph::to_ref), Some(to));
            assert_eq!(st[0].options & 0x202_0100, 0x202_0000);
            assert_eq!(
                calc_text(h, st[0].raw_params.calc(0).as_ref()),
                "\"Related\""
            );
            assert_eq!((st[1].id, st[1].arg), (193, 2));
            assert_eq!(st[1].raw_params.text(32).as_deref(), Some("$data"));
            assert_eq!(calc_text(h, st[1].raw_params.calc(1).as_ref()), "5");
            assert_eq!(st[1].options & 0xC000, 0xC000);
            assert_eq!(st[2].id, 195);
            assert_eq!(st[2].options & 0xC000, 0xC000);
            assert_eq!(calc_text(h, st[2].raw_params.calc(0).as_ref()), "1");
        };
        check(&h, &steps(&h, name));
        let back = save_and_read(&mut h, "basecraft_ws_related_data.fmp12");
        let s = back.iter().find(|s| s.name == name).unwrap();
        check(&h, &s.steps);
    }

    /// Every label of the editors of steps kept raw has its French.
    #[test]
    fn raw_shapes_have_french() {
        crate::i18n::set_french(Some(true));
        let mut missing = Vec::new();
        for sh in (1..=247).filter_map(shape) {
            let labels = sh.args.iter().map(|a| a.1);
            let labels = labels
                .chain(sh.flags.iter().map(|f| f.1))
                .chain(sh.calcs.iter().map(|c| c.1))
                .chain(sh.texts.iter().map(|t| t.1))
                .chain(sh.note);
            for l in labels {
                let same = l == "Condition" || l.starts_with("UTF");
                if l.chars().any(char::is_alphabetic) && !same && tw(l) == l {
                    missing.push(l);
                }
            }
        }
        crate::i18n::set_french(None);
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// New Folder (renamed), a script moved into it and out again, the
    /// folder deleted; the folder is saved as options 1 and its end `--`
    /// as options 2.
    #[test]
    fn script_folders() {
        let Some(mut h) = workspace() else {
            return;
        };
        let order = |h: &Harness<'_, App>| -> Vec<String> {
            let ws = &h.state().workspace;
            ws.scripts.iter().map(|s| s.name.clone()).collect()
        };
        h.get_by_label("Sort by Name").click();
        h.run_steps(2);
        h.get_by_label(tw("New Folder")).click();
        h.run_steps(2);
        h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        h.run_steps(1);
        h.event(egui::Event::Text("Utils".into()));
        h.run_steps(1);
        h.key_press(egui::Key::Enter);
        h.run_steps(2);
        let at = |h: &Harness<'_, App>, n: &str| order(h).iter().position(|x| x == n).unwrap();
        let f = at(&h, "Utils");
        assert_eq!(f, at(&h, "Sort by Name") + 1);

        // Into the folder: ▼ past its start.
        h.get_by_label("Sort by Name").click();
        h.run_steps(2);
        super::click_menu(&mut h, "Edit", tr("Move Down"));
        assert_eq!(order(&h)[f - 1..f + 2], ["Utils", "Sort by Name", "--"]);
        crate::ui_tests::shot(&mut h, "ws_folder");

        let back = save_and_read(&mut h, "basecraft_ws_folders.fmp12");
        let i = back.iter().position(|s| s.name == "Utils").unwrap();
        assert!(back[i].is_folder());
        assert_eq!(back[i + 1].name, "Sort by Name");
        assert_eq!((back[i + 2].name.as_str(), back[i + 2].options), ("--", 2));

        // Out again: ▲ past its start, then the folder deleted.
        super::click_menu(&mut h, "Edit", tr("Move Up"));
        assert_eq!(order(&h)[f - 1..f + 2], ["Sort by Name", "Utils", "--"]);
        let ends = |h: &Harness<'_, App>| order(h).iter().filter(|n| *n == "--").count();
        let n = ends(&h);
        h.get_by_label("Utils").click();
        h.run_steps(2);
        super::click_menu(&mut h, "Edit", tr("Delete Script"));
        assert!(!order(&h).iter().any(|n| n == "Utils"));
        assert_eq!(ends(&h), n - 1);
        assert!(order(&h).iter().any(|n| n == "Sort by Name"));
    }

    /// SCR-01 §2.1: the script list's « include in menu » box flips the
    /// script's `F0` bit 8, saved and read back.
    #[test]
    fn include_in_menu_box_is_saved() {
        let Some(mut h) = workspace() else {
            return;
        };
        let flags = |h: &Harness<'_, App>| -> Vec<(u32, bool)> {
            let ws = &h.state().workspace;
            ws.scripts.iter().map(|s| (s.id, s.in_menu())).collect()
        };
        let before = flags(&h);
        h.get_all_by_label(tw("Include in Menu box"))
            .next()
            .unwrap()
            .click();
        h.run_steps(2);
        let after = flags(&h);
        let (id, on) = *after.iter().find(|f| !before.contains(f)).unwrap();
        let back = save_and_read(&mut h, "basecraft_ws_in_menu.fmp12");
        let s = back.iter().find(|s| s.id == id).unwrap();
        assert_eq!(s.in_menu(), on);
    }

    /// REC-07 §2.1 (X14): a block without Commit Transaction is not saved;
    /// « Action de script incorrecte. » shows and the workspace stays open.
    #[test]
    fn unbalanced_transaction_not_saved() {
        let Some(mut h) = workspace() else { return };
        let before = h.state().engine.as_ref().unwrap().scripts.clone();
        let ws = &mut h.state_mut().workspace;
        ws.scripts[0].steps.push(Step::new(205));
        ws.dirty = true;
        ws.save = true;
        h.run_steps(2);
        let app = h.state();
        assert_eq!(
            app.messages.first().map(|m| m.1.as_str()),
            Some("Action de script incorrecte.")
        );
        assert_eq!(app.engine.as_ref().unwrap().scripts, before);
        assert!(app.workspace.open && app.workspace.dirty);
    }
}
