//! Layout mode for popovers, slide controls, button bars and web viewers
//! (Insert menu and tools), data formatting, placeholders, tooltips and
//! "hide object when" (Inspector), conditional formatting (Format menu)
//! and the tab order (Arrange › Set Tab Order…).

use std::collections::BTreeMap;

use eframe::egui::{self, Color32, Rect, Stroke, StrokeKind, Vec2};
use fmformula::script_calc::{operand_source, operator_source, stored_value};
use fmp12::formats::{DateFormat, Format, Lead, Negative, Notation, NumberStyle, TimeStyle};
use fmp12::layouts::{self as ly, Bounds, Condition, Layout, LayoutObject, kind, op};
use fmp12::theme::{self, NORMAL, ObjectStyle, SELF};
use fmstore::charts::{self as ch, Chart, ChartKind as Kind, Source};
use fmstore::fields::DataType;
use fmstore::layouts::{Effects, MASK_TEXT_COLOR};
use fmstore::scripts::{Calc, SortEntry};
use fmstore::undo::Action;

use super::{Designer, new_style, rgba};
use crate::i18n::tr;
use crate::look::Look;
use crate::{Doc, wpf};

/// Style types (FORMAT.md §12) of the objects added here.
const POPOVER_BUTTON_TYPE: u8 = 80;
const POPOVER_TYPE: u8 = 89;
const SLIDE_TYPE: u8 = 91;
const SLIDE_PANEL_TYPE: u8 = 92;
const WEB_TYPE: u8 = 86;
const CHART_TYPE: u8 = 85;
/// External object options of a chart (field 11.3, every chart seen).
const CHART_FLAGS: u64 = 19;
const BAR_TYPE: u8 = 78;
const SEGMENT_TYPE: u8 = 79;
/// Web viewer options of a new one in FileMaker 26 (interaction allowed,
/// progress bar, status messages, encoded URL).
const WEB_FLAGS: u64 = 32781;
/// Seen on new popover buttons and button bar segments (meaning unknown).
const NEW_BUTTON_BIT: u64 = 0x8;

/// Set Script Triggers: object, triggers, event selected, parameter texts.
type TriggerEdit = (
    u64,
    Vec<fmp12::triggers::Trigger>,
    u16,
    BTreeMap<u16, String>,
);

/// Dialogs and editing buffers of this module.
#[derive(Default)]
pub(super) struct Extra {
    /// Conditional Formatting: object, conditions being edited, selected row.
    cond: Option<(u64, Vec<CondRow>, usize)>,
    /// Set Tab Order: its panel open, the arrows' numbers being edited.
    pub(super) tabs: Option<TabEdit>,
    /// Web Viewer Setup: rectangle (or the object edited), address.
    web: Option<(Bounds, Option<u64>, String)>,
    /// Calculation text being typed per (object, slot).
    pub(super) calcs: BTreeMap<(u64, &'static str), String>,
    /// Chart Setup: the chart being edited.
    chart: Option<ChartEdit>,
    /// LAY-02 v1.19 §2.11: Specify Calculation open for *Défini par
    /// calcul* of these field objects.
    pub(super) entry_calc: Option<(Vec<u64>, super::controls_ui::CalcEdit)>,
    /// LAY-09 v1.11 §2.1.4: *Insertion › Calcul du modèle…* open.
    pub(super) layout_calc: Option<super::controls_ui::CalcEdit>,
    /// LAY-09 v1.12 §2.1.5: its « Le résultat du calcul est » choice, an
    /// index of [`super::controls_ui::RESULT_TYPES`]. ponytail: 🔸 its
    /// default and its storage are not known: Texte, kept for the session.
    pub(super) layout_calc_result: usize,
    /// LAY-09 v1.11 §2.1.3: *Autre symbole…* open, the row selected.
    pub(super) symbol: Option<usize>,
    /// Scripts of the file (id, name), for the script trigger pickers.
    pub(super) scripts: Vec<(u32, String)>,
    /// Script trigger parameters being typed per (object, event).
    params: BTreeMap<(u64, u16), String>,
    /// Format › Set Script Triggers…: the object, its triggers being
    /// edited, the event selected, the parameter texts being typed.
    trig: Option<TriggerEdit>,
    /// Button icons added in Layout mode, by store id, not yet in the
    /// document (`Designer::apply` moves them to `Database::pictures`).
    pub(super) pictures: BTreeMap<u32, fmp12::containers::Stored>,
}

/// Chart Setup's fields: the calculations as text; the type, source,
/// legend, grid and pie options straight in the chart's settings block
/// (`fmstore::charts::Settings`).
struct ChartEdit {
    id: u64,
    /// A new chart (the Chart tool): where it goes.
    rect: Option<Bounds>,
    chart: Chart,
    title: String,
    x_title: String,
    y_title: String,
    x: String,
    series: Vec<SeriesEdit>,
    error: Option<String>,
    /// The inspector's open section (VIS-48): 0 Graphique, 1 Styles, 2
    /// Source de données.
    section: u8,
    /// The Y series the inspector shows.
    sel: usize,
    /// *Indiquer le calcul* open for a box ([`ChartEdit::text`]'s index).
    calc: Option<(u8, super::controls_ui::CalcEdit)>,
}

/// One Y series of Chart Setup; the last three are *Bulles*' (CHT-01 v1.1
/// §2.4).
#[derive(Default)]
struct SeriesEdit {
    /// As read (`None`: added in the dialog).
    orig: Option<ch::SeriesCalcs>,
    data: String,
    name: String,
    x: String,
    radius: String,
    labels: String,
}

/// Objects that get a tab-order arrow (LAY-06 v1.10 §2.2.1: fields, the
/// popover button, the slide control; 🔸 the other kinds as before).
fn tab_kind(k: u64) -> bool {
    matches!(
        k,
        kind::FIELD
            | kind::BUTTON
            | kind::BUTTON_BAR
            | kind::POPOVER_BUTTON
            | kind::TAB_CONTROL
            | kind::SLIDE_CONTROL
            | kind::EXTERNAL
    )
}

/// *Ajouter restant :* choices and the kinds each adds (« Boutons
/// uniquement » counts the popover button, §2.2.1).
const ADD_CHOICES: [(&[u64], &str); 3] = [
    (
        &[
            kind::FIELD,
            kind::BUTTON,
            kind::BUTTON_BAR,
            kind::POPOVER_BUTTON,
            kind::TAB_CONTROL,
            kind::SLIDE_CONTROL,
            kind::EXTERNAL,
        ],
        "Objects",
    ),
    (&[kind::FIELD], "Fields only"),
    (
        &[kind::BUTTON, kind::BUTTON_BAR, kind::POPOVER_BUTTON],
        "Buttons only",
    ),
];

/// *Supprimer :* choices.
const REMOVE_CHOICES: [(&[u64], &str); 2] = [
    (&[kind::FIELD], "All fields"),
    (
        &[kind::BUTTON, kind::BUTTON_BAR, kind::POPOVER_BUTTON],
        "All buttons",
    ),
];

/// LAY-06 v1.10 §2.2.1: Set Tab Order while its panel is open.
#[derive(Default, Debug)]
pub(super) struct TabEdit {
    /// The number each object's arrow shows; an object absent has an
    /// empty arrow.
    pub(super) nums: BTreeMap<u64, u32>,
    /// The arrow selected and what is typed in it (`None`: its number
    /// shown selected, not typed over yet).
    pub(super) sel: Option<(u64, Option<String>)>,
    /// The *Ajouter restant :* and *Supprimer :* choices.
    add: usize,
    remove: usize,
}

impl TabEdit {
    /// The number an arrow clicked or added next takes: after the highest
    /// (🔸 whether the gaps *Supprimer* leaves are filled first).
    fn next(&self) -> u32 {
        self.nums.values().max().map_or(1, |m| m + 1)
    }

    /// What `id`'s arrow shows.
    fn shown(&self, id: u64) -> String {
        match &self.sel {
            Some((s, Some(typed))) if *s == id => typed.clone(),
            _ => self.nums.get(&id).map(u32::to_string).unwrap_or_default(),
        }
    }

    /// A click on `id`'s arrow: an empty one takes the next number, a
    /// numbered one keeps it; either is selected.
    pub(super) fn click(&mut self, id: u64) {
        self.commit();
        if !self.nums.contains_key(&id) {
            let n = self.next();
            self.nums.insert(id, n);
        }
        self.sel = Some((id, None));
    }

    /// Digits typed over the selected number; letters are ignored.
    pub(super) fn type_text(&mut self, s: &str) {
        let Some((_, typed)) = &mut self.sel else {
            return;
        };
        for c in s.chars().filter(char::is_ascii_digit) {
            let t = typed.get_or_insert_with(String::new);
            // ponytail: four digits, past any layout's object count.
            if t.len() < 4 {
                t.push(c);
            }
        }
    }

    /// Backspace or Delete: the selected number goes, else the last digit.
    pub(super) fn erase(&mut self) {
        if let Some((_, typed)) = &mut self.sel {
            typed.get_or_insert_with(String::new).pop();
        }
    }

    /// The typing done: no number takes the object out (the others keep
    /// theirs); a number from 1 to the count moves it there, the ones
    /// in between shifting by one; another is kept as typed.
    pub(super) fn commit(&mut self) {
        let Some((id, typed)) = &mut self.sel else {
            return;
        };
        let (id, Some(typed)) = (*id, typed.take()) else {
            return;
        };
        let Ok(n) = typed.parse::<u32>() else {
            self.nums.remove(&id);
            return;
        };
        let count = self.nums.len() as u32 + u32::from(!self.nums.contains_key(&id));
        if (1..=count).contains(&n) {
            let old = self.nums.get(&id).copied();
            for (_, v) in self.nums.iter_mut().filter(|(k, _)| **k != id) {
                match old {
                    Some(o) if n > o && o < *v && *v <= n => *v -= 1,
                    Some(o) if n < o && n <= *v && *v < o => *v += 1,
                    None if *v >= n => *v += 1,
                    _ => {}
                }
            }
        }
        self.nums.insert(id, n);
    }

    /// Tab: the arrow holding the next number after the one the edited
    /// object had before the typing, numbers as they were.
    pub(super) fn tab(&mut self) {
        let Some((id, _)) = self.sel else {
            return;
        };
        let from = self.nums.get(&id).copied().unwrap_or(0);
        let by_num = |(k, v): (&u64, &u32)| (*v, *k);
        let to = self
            .nums
            .iter()
            .filter(|(k, v)| **v > from && **k != id)
            .map(by_num)
            .min()
            .or_else(|| self.nums.iter().map(by_num).min())
            .map(|(_, k)| k);
        self.commit();
        self.sel = to.map(|k| (k, None));
    }

    /// Enter: the typing done, the same arrow still selected.
    pub(super) fn enter(&mut self) {
        self.commit();
    }

    /// The order shown, by number: what OK keeps, numbered 1…n.
    pub(super) fn order(&self) -> Vec<u64> {
        let mut v: Vec<(u32, u64)> = self.nums.iter().map(|(k, n)| (*n, *k)).collect();
        v.sort_unstable();
        v.into_iter().map(|(_, k)| k).collect()
    }
}

/// VIS-78b §3–4: the arrow of an object at `r` (screen): a 24 × 16 body
/// and a 13 × 25 head, its top 1 px above the object's. Pointing right,
/// the body ends at the object's left edge; pointing left (the popover
/// button), its tip is there. The outline, and the body.
fn arrow_shape(r: Rect, left: bool) -> (Vec<egui::Pos2>, Rect) {
    use egui::pos2;
    let (x, t) = (r.left(), r.top() - 1.0);
    let (a, b) = (t + 4.0, t + 20.0);
    if left {
        let pts = vec![
            pos2(x, t + 12.5),
            pos2(x + 13.0, t),
            pos2(x + 13.0, a),
            pos2(x + 37.0, a),
            pos2(x + 37.0, b),
            pos2(x + 13.0, b),
            pos2(x + 13.0, t + 25.0),
        ];
        (
            pts,
            Rect::from_min_max(pos2(x + 13.0, a), pos2(x + 37.0, b)),
        )
    } else {
        let pts = vec![
            pos2(x - 24.0, a),
            pos2(x, a),
            pos2(x, t),
            pos2(x + 13.0, t + 12.5),
            pos2(x, t + 25.0),
            pos2(x, b),
            pos2(x - 24.0, b),
        ];
        (pts, Rect::from_min_max(pos2(x - 24.0, a), pos2(x, b)))
    }
}

/// VIS-78b §3, §5: white, a 2 px black outline, the number top-left in
/// the body; selected, on #84B2D6 inside the outline.
fn paint_arrow(p: &egui::Painter, outline: &[egui::Pos2], body: Rect, n: &str, selected: bool) {
    let head = if outline[0].x < outline[1].x {
        [outline[0], outline[1], outline[6]]
    } else {
        [outline[2], outline[3], outline[4]]
    };
    p.rect_filled(body, 0.0, Color32::WHITE);
    p.add(egui::Shape::convex_polygon(
        head.to_vec(),
        Color32::WHITE,
        Stroke::NONE,
    ));
    if selected {
        p.rect_filled(body.shrink(1.0), 0.0, crate::chrome::rgb(0x84B2D6));
    }
    p.add(egui::Shape::closed_line(
        outline.to_vec(),
        Stroke::new(2.0, Color32::BLACK),
    ));
    if !n.is_empty() {
        p.text(
            body.min + Vec2::new(3.0, 2.0),
            egui::Align2::LEFT_TOP,
            n,
            egui::FontId::proportional(10.0),
            Color32::BLACK,
        );
    }
}

const CHART_KINDS: [(Kind, &str); 10] = [
    (Kind::Column, "Column"),
    (Kind::Bar, "Bar"),
    (Kind::Line, "Line"),
    (Kind::Area, "Area"),
    (Kind::Pie, "Pie"),
    (Kind::PositiveNegativeColumn, "Positive/Negative"),
    (Kind::StackedColumn, "Stacked Column"),
    (Kind::StackedBar, "Stacked Bar"),
    (Kind::Bubble, "Bubble"),
    (Kind::Scatter, "Scatter"),
];

/// A chart type's name: the chart context of the shared keys ("Line" is
/// the line tool's "Trait" elsewhere, FileMaker's chart type "Courbe").
fn chart_kind_tr(n: &'static str) -> &'static str {
    match n {
        "Line" if crate::i18n::french() => "Courbe",
        _ => tr(n),
    }
}

/// An icon to pick: its store id if stored, its name, its SVG.
type IconChoice = (Option<u32>, String, Vec<u8>);

/// Slide control options (Inspector › Position), each on when its bit
/// ([`ly::slide`]) is clear.
const SLIDE_OPTIONS: [(u64, &str); 3] = [
    (ly::slide::NO_DOTS, "Show navigation dots"),
    (ly::slide::NO_SWIPE, "Enable swipe gestures"),
    (ly::slide::NO_ANIMATION, "Animate panel changes"),
];

/// Label positions of a button icon (Button Setup).
pub(super) const ICON_POSITIONS: [(u32, &str); 6] = [
    (ly::icon_position::LABEL_ONLY, "Label only"),
    (ly::icon_position::ICON_ONLY, "Icon only"),
    (ly::icon_position::TOP, "Icon on top"),
    (ly::icon_position::BOTTOM, "Icon at bottom"),
    (ly::icon_position::LEFT, "Icon at left"),
    (ly::icon_position::RIGHT, "Icon at right"),
];

/// SCR-04 §2.4: the object dialog's note for the events a script can
/// cancel.
const CANCEL_NOTE: &str = "If the script returns True, the original event proceeds normally; otherwise the event is canceled.";

/// Object events FileMaker offers for an object of `kind` (Format › Set
/// Script Triggers…), in its order.
fn object_events(k: u64) -> &'static [u16] {
    // `ev`, not `event`: coverage_tests counts `event::` uses as triggers
    // the app fires; this only lists them.
    use fmp12::triggers::event as ev;
    match k {
        kind::FIELD => &[
            ev::OBJECT_ENTER,
            ev::OBJECT_KEYSTROKE,
            ev::OBJECT_MODIFY,
            ev::OBJECT_VALIDATE,
            ev::OBJECT_SAVE,
            ev::OBJECT_EXIT,
            ev::OBJECT_AVPLAYER_CHANGE,
        ],
        kind::TAB_CONTROL | kind::SLIDE_CONTROL => &[
            ev::OBJECT_ENTER,
            ev::OBJECT_KEYSTROKE,
            ev::PANEL_SWITCH,
            ev::OBJECT_EXIT,
        ],
        _ => &[ev::OBJECT_ENTER, ev::OBJECT_KEYSTROKE, ev::OBJECT_EXIT],
    }
}

/// Web Viewer Setup's options (FORMAT.md §10, [`ly::web`]); the URL one is
/// on when its bit is clear.
const WEB_OPTIONS: [(u64, &str); 6] = [
    (
        ly::web::INTERACTION,
        "Allow interaction with web viewer content",
    ),
    (
        ly::web::JAVASCRIPT,
        "Allow JavaScript to perform FileMaker scripts",
    ),
    (ly::web::FIND_MODE, "Display content in Find mode"),
    (ly::web::PROGRESS_BAR, "Display progress bar"),
    (ly::web::STATUS, "Display status messages"),
    (ly::web::NO_ENCODE_URL, "Automatically encode URL"),
];

impl ChartEdit {
    /// A *Bulles* series without radius data draws the size BaseCraft wrote
    /// in sub-node `0004` before CHT-01 v1.1: its radius box shows it.
    fn read(doc: &Doc, id: u64, c: &Chart) -> ChartEdit {
        let t = |sub: u16| {
            c.calc(sub)
                .map(|k| calc_text(doc, &k.source))
                .unwrap_or_default()
        };
        let shown = |k: &Option<Calc>| {
            k.as_ref()
                .map(|k| calc_text(doc, &k.source))
                .unwrap_or_default()
        };
        ChartEdit {
            id,
            rect: None,
            chart: c.clone(),
            title: t(ch::TITLE),
            x_title: t(ch::X_TITLE),
            y_title: t(ch::Y_TITLE),
            x: t(ch::X_DATA),
            series: c
                .series_list()
                .into_iter()
                .map(|s| SeriesEdit {
                    data: shown(&s.data),
                    name: shown(&s.name),
                    x: shown(&s.x),
                    radius: match s.radius {
                        Some(_) => shown(&s.radius),
                        None => t(ch::SUB_0004),
                    },
                    labels: shown(&s.labels),
                    orig: Some(s),
                })
                .collect(),
            error: None,
            section: 0,
            sel: 0,
            calc: None,
        }
    }

    /// A new chart in `rect`: CHT-02's default block with BaseCraft's
    /// chart theme, one series to fill in.
    fn new(rect: Bounds) -> Option<ChartEdit> {
        let s = ch::Settings::default_block(&ch::ChartTheme::basecraft_default());
        let b = fmstore::layouts::Bounds {
            top: rect.top,
            left: rect.left,
            bottom: rect.bottom,
            right: rect.right,
        };
        Some(ChartEdit {
            id: 0,
            rect: Some(rect),
            chart: Chart::new(b, s).ok()?,
            title: String::new(),
            x_title: String::new(),
            y_title: String::new(),
            x: String::new(),
            series: vec![SeriesEdit::default()],
            error: None,
            section: 0,
            sel: 0,
            calc: None,
        })
    }

    fn settings(&mut self) -> Option<&mut ch::Settings> {
        self.chart.settings.as_mut()
    }

    fn kind(&self) -> Kind {
        print::chart::kind(&self.chart)
    }

    /// The chart with the changed calculations compiled (an emptied one is
    /// removed; a series' values are required), its series sub-nodes
    /// numbered from the whole list and the block's series as many as the
    /// dialog's. What was not changed keeps its bytes. A radius changed
    /// moves the old size (`0004`, see [`ChartEdit::read`]) to the radius of
    /// each series that still shows it.
    fn build(&self, doc: &Doc) -> Result<Chart, String> {
        let calc = |orig: Option<&Calc>, s: &str| -> Result<Option<Calc>, String> {
            if let Some(o) = orig.filter(|o| calc_text(doc, &o.source) == s) {
                return Ok(Some(o.clone()));
            }
            if s.trim().is_empty() {
                return Ok(None);
            }
            let source = compile(doc, s)?;
            let exec = fmp12::calc::compiled(&source).unwrap_or_else(|_| source.clone());
            Ok(Some(Calc { source, exec }))
        };
        let mut c = self.chart.clone();
        for (sub, text) in [
            (ch::TITLE, &self.title),
            (ch::X_TITLE, &self.x_title),
            (ch::Y_TITLE, &self.y_title),
            (ch::X_DATA, &self.x),
        ] {
            c.set_calc(sub, calc(self.chart.calc(sub), text)?);
        }
        let old = self.chart.calc(ch::SUB_0004);
        let size = |e: &SeriesEdit| {
            let own = e.orig.as_ref().and_then(|o| o.radius.clone());
            own.or_else(|| old.cloned())
        };
        let bubble = self.kind() == Kind::Bubble;
        let resized = self.series.iter().any(|e| {
            // A new series has no radius to change unless it is drawn.
            let seen = e.orig.is_some() || bubble || !e.radius.is_empty();
            let was = size(e).map_or(String::new(), |k| calc_text(doc, &k.source));
            seen && was != e.radius
        });
        if resized {
            c.set_calc(ch::SUB_0004, None);
        }
        let mut list = vec![];
        for e in &self.series {
            let o = e.orig.clone().unwrap_or_default();
            let data = calc(o.data.as_ref(), &e.data)?;
            // A series FileMaker saved without values may stay so.
            if data.is_none() && (e.orig.is_none() || o.data.is_some()) {
                return Err(tr("Specify a calculation for each series.").to_string());
            }
            list.push(ch::SeriesCalcs {
                data,
                name: calc(o.name.as_ref(), &e.name)?,
                x: calc(o.x.as_ref(), &e.x)?,
                radius: match resized {
                    true => calc(size(e).as_ref(), &e.radius)?,
                    false => o.radius,
                },
                labels: calc(o.labels.as_ref(), &e.labels)?,
                unseen: o.unseen,
            });
        }
        let blocks = usize::from(c.series_count());
        for (sub, _) in ch::series_calcs(&c.series_list()) {
            c.set_calc(sub, None);
        }
        for (sub, k) in ch::series_calcs(&list) {
            c.set_calc(sub, Some(k));
        }
        let err = |e: ch::ChartError| e.to_string();
        let s = c.settings.as_mut().ok_or("no chart settings")?;
        for _ in blocks..list.len() {
            s.add_y_series().map_err(err)?;
        }
        for _ in list.len()..blocks {
            s.remove_y_series().map_err(err)?;
        }
        Ok(c)
    }
}

impl ChartEdit {
    /// Chart Setup's calculation box `i`: 0 the title, 1 the X title, 2
    /// the X data, 3 the Y title, then the shown series' data (4), name (5)
    /// and *Bulles* X data, radius and labels.
    fn text(&mut self, i: u8) -> &mut String {
        let s = self.sel.min(self.series.len().saturating_sub(1));
        match i {
            0 => &mut self.title,
            1 => &mut self.x_title,
            2 => &mut self.x,
            3 => &mut self.y_title,
            4 => &mut self.series[s].data,
            5 => &mut self.series[s].name,
            6 => &mut self.series[s].x,
            7 => &mut self.series[s].radius,
            _ => &mut self.series[s].labels,
        }
    }
}

/// A ▼ (`'v'`), ▲ (`'^'`) or ▶ centred on `c`.
fn triangle(p: &egui::Painter, c: egui::Pos2, dir: char, ink: Color32) {
    let v = |x: f32, y: f32| c + egui::vec2(x, y);
    let pts = match dir {
        'v' => vec![v(-4.0, -2.0), v(4.0, -2.0), v(0.0, 3.0)],
        '^' => vec![v(-4.0, 2.0), v(4.0, 2.0), v(0.0, -3.0)],
        _ => vec![v(-2.0, -4.0), v(3.0, 0.0), v(-2.0, 4.0)],
    };
    p.add(egui::Shape::convex_polygon(pts, ink, egui::Stroke::NONE));
}

/// How a chart block refers to table occurrence `id`: `OCC_REF | id`.
const OCC_REF: u32 = 0x10_4000;

/// Chart Setup's data source rows: found set, current record or related
/// records of a table (`related`: occurrence, name) sorted by its fields.
fn chart_source_rows(ui: &mut egui::Ui, doc: &Doc, e: &mut ChartEdit, related: &[(u32, String)]) {
    let Some(s) = e.settings() else {
        return;
    };
    ui.label(tr("Data source"));
    let source = s.source().unwrap_or(Source::FoundSet);
    let mut src = source;
    // The block refers to occurrence `id` as `0x104000 | id`.
    let table = s.related_table().map(|t| t & 0xFFF);
    let mut sort = s.related_sort().unwrap_or_default();
    let before = (table, sort.clone());
    let mut to = table.or(related.first().map(|r| r.0));
    ui.vertical(|ui| {
        ui.radio_value(&mut src, Source::FoundSet, tr("Current Found Set"));
        ui.radio_value(
            &mut src,
            Source::CurrentRecord,
            tr("Current Record (delimited data)"),
        );
        ui.add_enabled_ui(!related.is_empty(), |ui| {
            ui.radio_value(&mut src, Source::Related, tr("Related Records"));
        });
        if src != Source::Related {
            return;
        }
        egui::ComboBox::from_id_salt("chart_to")
            .selected_text(
                related
                    .iter()
                    .find(|r| Some(r.0) == to)
                    .map_or("", |r| r.1.as_str()),
            )
            .show_ui(ui, |ui| {
                for (id, n) in related {
                    ui.selectable_value(&mut to, Some(*id), n);
                }
            });
        // The related sort: one row per criterion.
        let fields: Vec<(u32, String)> = to
            .and_then(|o| doc.db.table_of(o))
            .map(|t| t.fields.iter().map(|f| (f.id, f.name.clone())).collect())
            .unwrap_or_default();
        ui.label(tr("Sort related records by"));
        let mut drop = None;
        for (i, k) in sort.iter_mut().enumerate() {
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt(("chart_sort", i))
                    .selected_text(
                        fields
                            .iter()
                            .find(|f| f.0 == k.field)
                            .map_or("", |f| f.1.as_str()),
                    )
                    .show_ui(ui, |ui| {
                        for (id, n) in &fields {
                            ui.selectable_value(&mut k.field, *id, n);
                        }
                    });
                let mut desc = k.direction == fmstore::relations::DESCENDING;
                if ui.checkbox(&mut desc, tr("Descending")).changed() {
                    *k = SortEntry::new(k.occ, k.field, desc);
                }
                if ui.button("−").clicked() {
                    drop = Some(i);
                }
            });
        }
        if let Some(i) = drop {
            sort.remove(i);
        }
        if let (Some(o), Some(f)) = (to, fields.first())
            && ui.button(tr("Add Sort Field")).clicked()
        {
            sort.push(SortEntry::new(OCC_REF | o, f.0, false));
        }
    });
    ui.end_row();
    let Some(s) = e.settings() else {
        return;
    };
    // A setter refuses only an unreadable block: then nothing changes.
    if src != source {
        let _ = s.set_source(src);
    }
    if src == Source::Related {
        // Another table drops the sort on the previous one.
        if to != before.0 {
            sort.retain(|k| Some(k.occ & 0xFFF) == to);
            let _ = s.set_related_table(to.map(|o| OCC_REF | o));
        }
        if sort != before.1 {
            let _ = s.set_related_sort(&sort);
        }
    }
}

/// A labelled list of Chart Setup's Styles; the choice made. A value that
/// is not listed shows as « — » and stays as stored.
fn chart_pick<T: Copy + PartialEq>(
    ui: &mut egui::Ui,
    label: &'static str,
    cur: Option<T>,
    items: &[(T, &'static str)],
) -> Option<T> {
    let mut picked = None;
    ui.horizontal(|ui| {
        let name = ui.label(tr(label));
        let shown = items.iter().find(|i| Some(i.0) == cur);
        egui::ComboBox::from_id_salt(("chart_pick", label))
            .selected_text(shown.map_or("—", |i| tr(i.1)))
            .show_ui(ui, |ui| {
                for (v, n) in items {
                    if ui.selectable_label(Some(*v) == cur, tr(n)).clicked() {
                        picked = Some(*v);
                    }
                }
            })
            .response
            .labelled_by(name.id);
    });
    picked.filter(|v| Some(*v) != cur)
}

type Setter<T> = fn(&mut ch::Settings, T) -> Result<(), ch::ChartError>;

/// Chart Setup's options in the block (CHT-02 §2.2, §2.5): style, colours,
/// background, legend, data points, and the pie's labels or the other
/// types' major grid. Only the values the spec gives are offered. A setter
/// refuses only an unreadable block: then nothing changes.
fn chart_options(ui: &mut egui::Ui, s: &mut ch::Settings, kind: Kind) {
    use ch::{Background, LegendFrame, LegendPosition, Rgba};
    fn check(
        ui: &mut egui::Ui,
        s: &mut ch::Settings,
        label: &'static str,
        get: fn(&ch::Settings) -> Option<bool>,
        set: Setter<bool>,
    ) {
        let mut on = get(s).unwrap_or(false);
        if ui.checkbox(&mut on, tr(label)).changed() {
            let _ = set(s, on);
        }
    }
    fn colour(
        ui: &mut egui::Ui,
        s: &mut ch::Settings,
        label: &'static str,
        get: fn(&ch::Settings) -> Option<Rgba>,
        set: Setter<Rgba>,
    ) {
        let Some(mut c) = get(s) else { return };
        ui.horizontal(|ui| {
            let name = ui.label(tr(label));
            // No opacity to pick: the PDF has none (GAPS B13). The stored
            // one is kept, but a colour picked is never invisible.
            let mut rgb = [c[0], c[1], c[2]];
            let b = ui.color_edit_button_srgb(&mut rgb);
            if b.labelled_by(name.id).changed() {
                c[..3].copy_from_slice(&rgb);
                if c[3] == 0 {
                    c[3] = 255;
                }
                let _ = set(s, c);
            }
        });
    }
    let style = s.shaded().zip(s.three_d());
    let styles = [
        ((false, false), "Solid - Flat"),
        ((true, false), "Shaded - Flat"),
        ((false, true), "Solid - 3D"),
        ((true, true), "Shaded - 3D"),
    ];
    if let Some((shaded, three_d)) = chart_pick(ui, "Chart style", style, &styles) {
        let _ = s.set_shaded(shaded);
        let _ = s.set_three_d(three_d);
    }
    // 🔸 The other positions of FileMaker's list are not known.
    let themes = [(0, "FileMaker Colors"), (3, "Earth"), (5, "Pastel")];
    if let Some(t) = chart_pick(ui, "Color scheme", s.colour_theme(), &themes) {
        let _ = s.set_colour_theme(t);
    }
    let backs = [
        (Background::Transparent, "Transparent"),
        (Background::Solid, "Solid fill"),
    ];
    // Charts pasted in FileMaker hold 2, 1: transparent too, kept as stored.
    let back = s.background().map(|b| match b {
        Background::Other(2, _) => Background::Transparent,
        b => b,
    });
    if let Some(b) = chart_pick(ui, "Chart background", back, &backs) {
        let _ = s.set_background(b);
    }
    colour(
        ui,
        s,
        "Background color",
        ch::Settings::background_colour,
        ch::Settings::set_background_colour,
    );
    ui.separator();
    check(
        ui,
        s,
        "Show legend",
        ch::Settings::legend,
        ch::Settings::set_legend,
    );
    let places = [
        (LegendPosition::Top, "Top"),
        (LegendPosition::Bottom, "Bottom"),
    ];
    if let Some(p) = chart_pick(ui, "Legend position", s.legend_position(), &places) {
        let _ = s.set_legend_position(p);
    }
    let frames = [
        (LegendFrame::None, "No frame"),
        (LegendFrame::Rectangle, "Rectangular frame"),
    ];
    if let Some(f) = chart_pick(ui, "Legend frame", s.legend_frame(), &frames) {
        let _ = s.set_legend_frame(f);
    }
    colour(
        ui,
        s,
        "Frame color",
        ch::Settings::legend_frame_colour,
        ch::Settings::set_legend_frame_colour,
    );
    colour(
        ui,
        s,
        "Legend background",
        ch::Settings::legend_background,
        ch::Settings::set_legend_background,
    );
    ui.separator();
    let points = if kind == Kind::Pie {
        "Show values on chart"
    } else {
        "Show data points on chart"
    };
    check(
        ui,
        s,
        points,
        ch::Settings::data_labels,
        ch::Settings::set_data_labels,
    );
    if kind != Kind::Pie {
        check(
            ui,
            s,
            "Major grid",
            ch::Settings::major_grid,
            ch::Settings::set_major_grid,
        );
        return;
    }
    check(
        ui,
        s,
        "Percentages",
        ch::Settings::percentages,
        ch::Settings::set_percentages,
    );
    // Greyed until *Pourcentages* is on (§2.5).
    let mut dec = s.decimals().unwrap_or(0);
    ui.add_enabled_ui(s.percentages() == Some(true), |ui| {
        ui.horizontal(|ui| {
            let name = ui.label(tr("Decimal places"));
            let max = dec.max(10);
            let b = ui.add(egui::DragValue::new(&mut dec).range(0..=max));
            if b.labelled_by(name.id).changed() {
                let _ = s.set_decimals(dec);
            }
        });
    });
    check(
        ui,
        s,
        "Values",
        ch::Settings::real_values,
        ch::Settings::set_real_values,
    );
}

/// A condition as the dialog edits it.
#[derive(Clone)]
struct CondRow {
    op: u64,
    formula: String,
    value1: String,
    value2: String,
    color: Option<Color32>,
    fill: Option<Color32>,
    bold: bool,
    italic: bool,
    underline: bool,
    strike: bool,
    icon: Option<Color32>,
    /// LAY-05 v1.2: the row's checkbox (mask bit 1).
    enabled: bool,
    /// The condition as read (kept when nothing changed).
    orig: Option<Condition>,
}

const OPS: [(u64, &str); 21] = [
    (op::FORMULA, "Formula is"),
    (op::BETWEEN, "Value is between"),
    (op::NOT_BETWEEN, "Value is not between"),
    (op::EQUAL, "Value is equal to"),
    (op::NOT_EQUAL, "Value is not equal to"),
    (op::GREATER, "Value is greater than"),
    (op::LESS, "Value is less than"),
    (op::GREATER_EQUAL, "Value is greater than or equal to"),
    (op::LESS_EQUAL, "Value is less than or equal to"),
    (op::CONTAINING, "Value is containing"),
    (op::NOT_CONTAINING, "Value is not containing"),
    (op::BEGINNING, "Value is beginning with"),
    (op::ENDING, "Value is ending with"),
    (op::EMPTY, "Value is empty"),
    (op::BEFORE_TODAY, "Value is before today"),
    (op::TODAY, "Value is today"),
    (op::AFTER_TODAY, "Value is after today"),
    (op::MORE_DAYS_AFTER, "Value is more than x days after"),
    (op::MORE_DAYS_BEFORE, "Value is more than x days before"),
    (op::LESS_DAYS_AFTER, "Value is less than x days after"),
    (op::LESS_DAYS_BEFORE, "Value is less than x days before"),
];

fn names(doc: &Doc) -> script::text::Names<'_> {
    script::text::Names {
        db: &doc.db,
        scripts: &[],
    }
}

/// Calculation text of a token stream (context 0: `TO::Field`).
/// LAY-09 v1.11 §2.1.3: *Autre symbole…*'s list: the `Get` parameters,
/// under their French names in the French UI, alphabetical (accents and
/// case aside), with their symbol numbers (1000 + the CAL-42b code).
/// 🔸 Only the first rows of FileMaker's list were read.
pub(crate) fn other_symbols() -> Vec<(String, u32)> {
    let fr = crate::i18n::french();
    let mut v: Vec<(String, u32)> = fmformula::codes_table::GET_PARAMS
        .iter()
        .map(|&(c, en)| {
            let name = crate::fr_names::GET
                .iter()
                .find(|g| g.0 == en && fr)
                .map_or(en, |g| g.1);
            (name.to_string(), 1000 + u32::from(c))
        })
        .collect();
    let fold = |s: &str| -> String {
        s.to_lowercase()
            .chars()
            .map(|c| match c {
                'à' | 'â' | 'ä' => 'a',
                'é' | 'è' | 'ê' | 'ë' => 'e',
                'î' | 'ï' => 'i',
                'ô' | 'ö' => 'o',
                'ù' | 'û' | 'ü' => 'u',
                'ç' => 'c',
                c => c,
            })
            .collect()
    };
    v.sort_by_cached_key(|(n, _)| fold(n));
    v
}

pub(crate) fn calc_text(doc: &Doc, tokens: &[u8]) -> String {
    fmp12::calc::decompile(tokens, 0, &names(doc)).unwrap_or_default()
}

/// [`calc_text`] for display only (a line break typed inside quotes reads
/// `¶`): never compile it back.
pub(crate) fn calc_shown(doc: &Doc, tokens: &[u8]) -> String {
    fmp12::calc::shown(tokens, 0, &names(doc)).unwrap_or_default()
}

/// The data type of the field object `o` shows; text for other objects.
fn field_type(doc: &Doc, o: Option<&LayoutObject>) -> DataType {
    o.and_then(|o| o.field)
        .and_then(|(to, f, _)| {
            let t = doc.db.table_of((to & 0xFFF) as u32)?;
            t.field(f as u32)?.def.definition().data_type()
        })
        .unwrap_or(DataType::Text)
}

pub(crate) fn compile(doc: &Doc, src: &str) -> Result<Vec<u8>, String> {
    names(doc)
        .compile_typed(src)
        .map(|c| c.0)
        .map_err(|e| e.to_string())
}

fn color32(c: theme::Rgba) -> Color32 {
    let f = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
    Color32::from_rgb(f(c.r), f(c.g), f(c.b))
}

impl CondRow {
    fn read(doc: &Doc, k: &Condition) -> CondRow {
        let rules = theme::rules(
            fmp12::pb::Msg::parse(&k.style())
                .and_then(|m| m.bytes(1))
                .unwrap_or_default(),
        );
        let props = rules.get(&(SELF, NORMAL)).cloned().unwrap_or_default();
        // LAY-05 v1.2 §2.5: on under mask bit 1, the text colour counts
        // under bit 2, the fill under bit 4.
        let mask = Effects::decode(&k.format).map_or(ly::MASK_ON, |e| e.mask);
        let (text_on, fill_on) = (mask & MASK_TEXT_COLOR != 0, mask & ly::MASK_FILL != 0);
        use theme::PropsExt;
        CondRow {
            op: k.op,
            formula: if k.op == op::FORMULA {
                k.calc
                    .as_ref()
                    .map(|t| calc_text(doc, t))
                    .unwrap_or_default()
            } else {
                String::new()
            },
            value1: k.value1.clone(),
            value2: k.value2.clone(),
            color: props
                .color(theme::prop::COLOR)
                .filter(|_| text_on)
                .map(color32),
            fill: props
                .color(theme::prop::BACKGROUND_COLOR)
                .filter(|_| fill_on)
                .map(color32),
            bold: props.enum_value(theme::prop::FONT_WEIGHT) == Some(2),
            italic: props.enum_value(theme::prop::FONT_STYLE) == Some(2),
            underline: props.enum_value(theme::prop::UNDERLINE) == Some(1),
            strike: props.enum_value(theme::prop::STRIKETHROUGH) == Some(1),
            icon: rules
                .get(&(theme::ICON, NORMAL))
                .and_then(|p| p.color(theme::prop::ICON_COLOR))
                .map(color32),
            enabled: mask & ly::MASK_ON != 0,
            orig: Some(k.clone()),
        }
    }

    fn new() -> CondRow {
        CondRow {
            op: op::EQUAL,
            formula: String::new(),
            value1: String::new(),
            value2: String::new(),
            color: Some(Color32::from_rgb(255, 0, 0)),
            fill: None,
            bold: false,
            italic: false,
            underline: false,
            strike: false,
            icon: None,
            enabled: true,
            orig: None,
        }
    }

    /// The condition, its style built as FileMaker's dialog does (local
    /// properties of `.self` in the normal state, mask 1 when on, + 2 with
    /// a text colour, + 4 with a fill); its formula compiled. A value condition
    /// (LAY-05 §2.4) stores its operand in `05` and its values in `01` /
    /// `06` (a date as month/day/year), read for a field of type `ty`
    /// ([`operand_source`], [`stored_value`]); kept as read while the
    /// row's test is unchanged.
    fn build(&self, doc: &Doc, ty: DataType) -> Result<Condition, String> {
        let mut style: Vec<u8> = Vec::new();
        let mut set = |id: u32, v: Option<theme::Value>| {
            style = theme::with_local_prop(&style, SELF, NORMAL, id, v.as_ref());
        };
        set(
            theme::prop::COLOR,
            self.color.map(|c| theme::Value::Color(rgba(c))),
        );
        set(
            theme::prop::BACKGROUND_COLOR,
            self.fill.map(|c| theme::Value::Color(rgba(c))),
        );
        if self.bold {
            set(theme::prop::FONT_WEIGHT, Some(theme::Value::Enum(2)));
        }
        if self.italic {
            set(theme::prop::FONT_STYLE, Some(theme::Value::Enum(2)));
        }
        if self.underline {
            set(theme::prop::UNDERLINE, Some(theme::Value::Enum(1)));
        }
        if self.strike {
            set(theme::prop::STRIKETHROUGH, Some(theme::Value::Enum(1)));
        }
        if let Some(c) = self.icon {
            let v = theme::Value::Color(rgba(c));
            style = theme::with_local_prop(
                &style,
                theme::ICON,
                NORMAL,
                theme::prop::ICON_COLOR,
                Some(&v),
            );
        }
        let base = self.orig.clone().unwrap_or_default();
        let same = self.orig.is_some()
            && (self.op, self.value1.as_str(), self.value2.as_str())
                == (base.op, base.value1.as_str(), base.value2.as_str())
            && (self.op != op::FORMULA
                || base.calc.as_ref().map(|t| calc_text(doc, t)).as_ref() == Some(&self.formula));
        let mut k = if same {
            base
        } else {
            let loc = doc.db.active_locale();
            let stored = |v: &str| stored_value(v, ty, loc);
            let operand = |t| Some(operand_source(&self.value1, t, loc));
            let (src, value1, value2) = match self.op {
                op::FORMULA => (Some(self.formula.clone()), String::new(), String::new()),
                // LAY-05 v1.4: 13–20 store their whole test.
                op::EMPTY..=op::AFTER_TODAY => (
                    operator_source(self.op, "", loc),
                    String::new(),
                    String::new(),
                ),
                op::MORE_DAYS_AFTER..=op::LESS_DAYS_BEFORE => (
                    operator_source(self.op, &self.value1, loc),
                    self.value1.clone(),
                    String::new(),
                ),
                op::BETWEEN | op::NOT_BETWEEN => {
                    (operand(ty), stored(&self.value1), stored(&self.value2))
                }
                _ => (operand(ty), stored(&self.value1), String::new()),
            };
            Condition {
                op: self.op,
                calc: src.map(|s| compile(doc, &s)).transpose()?,
                value1,
                value2,
                format: base.format,
            }
        };
        let mask = if self.enabled { ly::MASK_ON } else { 0 }
            | if self.color.is_some() {
                MASK_TEXT_COLOR
            } else {
                0
            }
            | if self.fill.is_some() {
                ly::MASK_FILL
            } else {
                0
            };
        k.format = k.with_style(&style, mask);
        Ok(k)
    }
}

/// Number format choices of the Inspector (LAY-03 §2.2).
const NUMBER_FORMATS: [&str; 6] = [
    "As entered",
    "General",
    "Decimal",
    "Currency",
    "Percent",
    "Boolean",
];
const NUMBER_STYLES: [NumberStyle; 6] = [
    NumberStyle::AsEntered,
    NumberStyle::General,
    NumberStyle::Decimal,
    NumberStyle::Currency,
    NumberStyle::Percent,
    NumberStyle::Boolean,
];
/// The negative styles of the inspector's list (§2.3); 6 and 7 are kept.
const NEGATIVES: [Negative; 6] = [
    Negative::Minus,
    Negative::Trailing,
    Negative::Parens,
    Negative::Angle,
    Negative::Cr,
    Negative::Triangle,
];
const NEGATIVE_NAMES: [&str; 6] = [
    "-1234",
    "1234-",
    "(1234)",
    "<1234>",
    "1234 CR",
    "\u{25B2}1234",
];
/// The inspector's date list order (§2.8.4).
const DATE_FORMATS: [DateFormat; 10] = {
    use DateFormat::*;
    [
        AsEntered,
        Short2,
        Short4,
        AbbrevMonth,
        LongMonth,
        AbbrevWeekday,
        LongWeekday,
        SystemShort,
        SystemLong,
        Custom,
    ]
};
const LEADS: [Lead; 3] = [Lead::None, Lead::Zero, Lead::Space];
/// Time styles and their hours / minutes / seconds bits (§2.8.6).
const TIME_PARTS: [(TimeStyle, u8); 6] = [
    (TimeStyle::Hms, 7),
    (TimeStyle::Hm, 3),
    (TimeStyle::Ms, 6),
    (TimeStyle::H, 1),
    (TimeStyle::M, 2),
    (TimeStyle::S, 4),
];

/// A combo box `caption` over `values`, shown `name(i)`; `v` changes only when one
/// is picked (a value outside the list is kept).
fn pick<T: PartialEq + Copy>(
    ui: &mut egui::Ui,
    (salt, caption): (&str, &str),
    values: &[T],
    v: &mut T,
    name: impl Fn(usize) -> String,
) {
    let cur = values.iter().position(|x| x == v);
    let r = egui::ComboBox::from_id_salt(salt)
        .selected_text(cur.map(&name).unwrap_or_default())
        .show_ui(ui, |ui| {
            for (i, x) in values.iter().enumerate() {
                if ui.selectable_label(cur == Some(i), name(i)).clicked() {
                    *v = *x;
                }
            }
        });
    crate::chrome::named(r.response, caption);
}

const DATE_ELEMENTS: [&str; 11] = [
    "None",
    "Day",
    "Weekday (abbreviated)",
    "Weekday",
    "Month (number)",
    "Month (abbreviated)",
    "Month",
    "Year (2 digits)",
    "Year (4 digits)",
    "Quarter (short)",
    "Quarter",
];
const PADS: [&str; 3] = ["None", "Leading zero", "Leading space"];

fn char_edit(ui: &mut egui::Ui, name: &str, c: &mut char) -> bool {
    let mut s = if *c == '\0' {
        String::new()
    } else {
        c.to_string()
    };
    let r = ui.add(egui::TextEdit::singleline(&mut s).desired_width(24.0));
    let r = crate::chrome::named(r, name);
    if r.changed() {
        *c = s.chars().next().unwrap_or('\0');
        return true;
    }
    false
}

impl Designer {
    /// Inserts `o` as the last child of `parent` (after the container and
    /// its other children in the object list, as FileMaker stores them).
    pub(super) fn add_child(&mut self, parent: u64, mut o: LayoutObject) -> u64 {
        o.id = self.alloc_id();
        o.parent = Some(parent);
        if o.options == 0 {
            o.options = ly::anchor::LEFT | ly::anchor::TOP;
        }
        let at = self
            .layout
            .objects
            .iter()
            .rposition(|x| x.id == parent || x.parent == Some(parent))
            .map_or(self.layout.objects.len(), |p| p + 1);
        let id = o.id;
        self.layout.objects.insert(at, o);
        id
    }

    /// Insert › Popover Button: the button, and its popover. APP-09 v1.2
    /// §2.6: the popover 290 × 400, 11 pt right of the button and
    /// starting 185 pt above it.
    pub(super) fn insert_popover_button(&mut self, rect: Bounds) {
        self.checkpoint();
        let pop = Bounds {
            top: rect.top - 185.0,
            left: rect.right + 11.0,
            bottom: rect.top + 215.0,
            right: rect.right + 301.0,
        };
        let p = self.add(LayoutObject {
            kind: kind::POPOVER,
            bounds: pop,
            style_raw: new_style(POPOVER_TYPE),
            label: Some(fmp12::save::text_literal_tokens(tr("Popover"))),
            ..Default::default()
        });
        let b = self.add(LayoutObject {
            kind: kind::POPOVER_BUTTON,
            bounds: rect,
            options: ly::anchor::LEFT | ly::anchor::TOP | NEW_BUTTON_BIT,
            style_raw: new_style(POPOVER_BUTTON_TYPE),
            text: Some(tr("Popover").to_string()),
            popover: Some(p),
            ..Default::default()
        });
        if let Some(x) = self.object_mut(p) {
            x.popover = Some(b);
        }
        // APP-09 v1.1 §2.5: the button selected, its setup panel open.
        self.sel = [b].into();
        self.open_panel(Some(b), None);
    }

    /// Insert › Slide Control: three panels.
    pub(super) fn insert_slide_control(&mut self, rect: Bounds) {
        self.checkpoint();
        let sc = self.add(LayoutObject {
            kind: kind::SLIDE_CONTROL,
            bounds: rect.clone(),
            style_raw: new_style(SLIDE_TYPE),
            ..Default::default()
        });
        let inner = Bounds {
            top: 0.0,
            left: 0.0,
            bottom: rect.bottom - rect.top,
            right: rect.right - rect.left,
        };
        let mut first = None;
        for _ in 0..3 {
            let id = self.add_child(
                sc,
                LayoutObject {
                    kind: kind::SLIDE_PANEL,
                    bounds: inner.clone(),
                    style_raw: new_style(SLIDE_PANEL_TYPE),
                    ..Default::default()
                },
            );
            first.get_or_insert(id);
        }
        self.place_inside(sc);
        self.sel = [sc].into();
        // VIS-77: its setup panel opens at once.
        self.open_panel(None, None);
        self.controls.slide = Some((sc, 0));
    }

    /// Insert › Button Bar: three segments without actions (Button Setup
    /// gives them one).
    pub(super) fn insert_button_bar(&mut self, rect: Bounds) {
        self.checkpoint();
        let bar = self.add(LayoutObject {
            kind: kind::BUTTON_BAR,
            bounds: rect.clone(),
            style_raw: new_style(BAR_TYPE),
            ..Default::default()
        });
        for i in 0..3 {
            let label = format!("{} {}", tr("Button"), i + 1);
            self.add_child(
                bar,
                LayoutObject {
                    kind: kind::BUTTON,
                    // Placed by `relayout_bar` below.
                    bounds: Bounds {
                        left: f64::from(i as u8),
                        ..Default::default()
                    },
                    options: ly::anchor::LEFT | ly::anchor::TOP | NEW_BUTTON_BIT,
                    style_raw: new_style(SEGMENT_TYPE),
                    label: Some(fmp12::save::text_literal_tokens(&label)),
                    text: Some(label),
                    ..Default::default()
                },
            );
        }
        self.relayout_bar(bar);
        self.place_inside(bar);
        self.sel = [bar].into();
        // APP-09 v1.1 §2.5 (B14): its setup panel, « 1 sur 3 ».
        self.open_panel(None, Some((bar, 0)));
    }

    /// Web Viewer Setup, opened by the tool or a double-click.
    pub(super) fn open_web_setup(&mut self, rect: Bounds, edit: Option<u64>, doc: &Doc) {
        let url = edit
            .and_then(|id| self.object(id))
            .and_then(|o| o.url.as_ref())
            .map(|t| calc_text(doc, t))
            .unwrap_or_else(|| "\"https://\"".into());
        self.extra.web = Some((rect, edit, url));
    }

    /// Web Viewer Setup for a new web viewer.
    pub(crate) fn new_web_setup(&mut self, rect: Bounds) {
        self.extra.web = Some((rect, None, "\"https://\"".into()));
    }

    fn insert_web_viewer(&mut self, rect: Bounds, url: Vec<u8>) {
        self.checkpoint();
        let id = self.add(LayoutObject {
            kind: kind::EXTERNAL,
            bounds: rect,
            style_raw: new_style(WEB_TYPE),
            external: Some((ly::WEB_VIEWER, WEB_FLAGS)),
            url: Some(url),
            ..Default::default()
        });
        self.place_inside(id);
    }

    /// Chart Setup for a chart object (double-click, Format menu, Inspector).
    pub(super) fn open_chart_setup(&mut self, id: u64, doc: &Doc) {
        if let Some(c) = self.object(id).and_then(|o| o.chart.as_deref()) {
            self.extra.chart = Some(ChartEdit::read(doc, id, c));
        }
    }

    /// The Chart tool / Insert › Chart…: Chart Setup for a new chart in
    /// `rect` (one series to fill in); OK inserts it.
    pub(super) fn new_chart_setup(&mut self, rect: Bounds) {
        self.extra.chart = ChartEdit::new(rect);
    }

    /// VIS-48: Chart Setup for a new chart in the body.
    #[cfg(test)]
    pub(crate) fn vis_new_chart(&mut self) {
        self.new_chart_setup(Bounds {
            top: 370.0,
            left: 138.0,
            bottom: 570.0,
            right: 458.0,
        });
    }

    /// Adds chart `c` in `rect` (one `Nouveau` step); `fmp12::save` writes
    /// its calculations and block through `fmstore::charts`.
    fn insert_chart(&mut self, rect: Bounds, c: Chart) -> u64 {
        self.checkpoint();
        let id = self.add(LayoutObject {
            kind: kind::EXTERNAL,
            bounds: rect,
            style_raw: new_style(CHART_TYPE),
            external: Some((ly::CHART, CHART_FLAGS)),
            chart: Some(Box::new(c)),
            ..Default::default()
        });
        self.place_inside(id);
        id
    }

    /// The segments of button bar `bar`, left to right.
    pub(super) fn segments(&self, bar: u64) -> Vec<u64> {
        let mut s: Vec<&LayoutObject> = self
            .layout
            .objects
            .iter()
            .filter(|o| o.parent == Some(bar))
            .collect();
        s.sort_by(|a, b| a.bounds.left.total_cmp(&b.bounds.left));
        s.iter().map(|o| o.id).collect()
    }

    /// Segments share the bar's width equally, inset by 1 pt (LAY-10
    /// §2.3, `fmstore::layouts::segment_edges`); APP-09 v1.2 §2.6: and
    /// by 1 pt at the top and bottom (99 × 42 at (1, 1) in a 300 × 44 bar).
    fn relayout_bar(&mut self, bar: u64) {
        let Some(b) = self.object(bar).map(|o| o.bounds.clone()) else {
            return;
        };
        let segs = self.segments(bar);
        let edges = fmstore::layouts::segment_edges(b.right - b.left, segs.len());
        for (i, id) in segs.into_iter().enumerate() {
            if let Some(o) = self.object_mut(id) {
                o.bounds = Bounds {
                    top: 1.0,
                    left: edges[i],
                    bottom: (b.bottom - b.top - 1.0).max(1.0),
                    right: edges[i + 1],
                };
            }
        }
    }

    /// Button bar › Add segment (a label, no action yet).
    pub(super) fn add_segment(&mut self, bar: u64) {
        self.checkpoint();
        let label = format!("{} {}", tr("Button"), self.segments(bar).len() + 1);
        self.add_child(
            bar,
            LayoutObject {
                kind: kind::BUTTON,
                options: ly::anchor::LEFT | ly::anchor::TOP | NEW_BUTTON_BIT,
                style_raw: new_style(SEGMENT_TYPE),
                label: Some(fmp12::save::text_literal_tokens(&label)),
                text: Some(label),
                ..Default::default()
            },
        );
        self.relayout_bar(bar);
    }

    /// Button bar › Delete segment (a bar keeps at least one); the active
    /// segment moves to the first one if it was this one.
    pub(super) fn delete_segment(&mut self, bar: u64, seg: u64) {
        if self.segments(bar).len() < 2 {
            return;
        }
        self.checkpoint();
        self.layout.objects.retain(|o| o.id != seg);
        self.layout.tab_order.retain(|id| *id != seg);
        let first = self.segments(bar).first().copied();
        if let Some(b) = self.object_mut(bar)
            && b.selected == Some(seg)
        {
            b.selected = first;
        }
        self.relayout_bar(bar);
    }

    /// Inspector › Data of web viewers, button bars and charts; `false` for
    /// other objects.
    pub(super) fn object_data(&mut self, ui: &mut egui::Ui, doc: &Doc, o: &LayoutObject) -> bool {
        match o.kind {
            kind::EXTERNAL if o.external.is_some_and(|e| e.0 == ly::WEB_VIEWER) => {
                ui.label(tr("Web address"));
                self.calc_field(ui, doc, o.id, "url", |o| o.url.as_ref(), |o, t| o.url = t);
                let flags = o.external.map_or(0, |e| e.1);
                for (bit, name) in WEB_OPTIONS {
                    let mut on = (flags & bit != 0) != (bit == ly::web::NO_ENCODE_URL);
                    if ui.checkbox(&mut on, tr(name)).changed() {
                        self.touch("web_options");
                        if let Some(x) = self.object_mut(o.id)
                            && let Some(e) = x.external.as_mut()
                        {
                            e.1 ^= bit;
                        }
                    }
                }
                if ui.button(tr("Web Viewer Setup…")).clicked() {
                    self.open_web_setup(o.bounds.clone(), Some(o.id), doc);
                }
            }
            kind::EXTERNAL if o.chart.is_some() => {
                if ui.button(tr("Chart Setup…")).clicked() {
                    self.open_chart_setup(o.id, doc);
                }
            }
            kind::BUTTON_BAR => {
                let segs = self.segments(o.id);
                let to = (self.layout.table_occurrence & 0xFFF) as u32;
                let table = doc.db.table_of(to).map(|t| t.id).unwrap_or(0);
                let name = |s: &LayoutObject| match &s.label {
                    Some(t) => doc.db.eval_tokens(t, table, to, None).to_text(),
                    None => s.text.clone().unwrap_or_default(),
                };
                let names: Vec<(u64, String)> = segs
                    .iter()
                    .filter_map(|id| self.object(*id))
                    .map(|s| (s.id, name(s)))
                    .collect();
                ui.label(tr("Active segment"));
                let mut sel = o.selected;
                let shown = |v: Option<u64>| {
                    names
                        .iter()
                        .find(|n| Some(n.0) == v)
                        .map_or(tr("<None>").to_string(), |n| n.1.clone())
                };
                let r = egui::ComboBox::from_id_salt("bar_active")
                    .selected_text(shown(sel))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut sel, None, tr("<None>"));
                        for (id, n) in &names {
                            ui.selectable_value(&mut sel, Some(*id), n);
                        }
                    });
                crate::chrome::named(r.response, tr("Active segment"));
                if sel != o.selected {
                    self.touch("bar_active");
                    if let Some(x) = self.object_mut(o.id) {
                        x.selected = sel;
                    }
                }
                ui.separator();
                for (i, (id, _)) in names.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(format!("{} {}", tr("Segment"), i + 1));
                        if ui.button(tr("Action…")).clicked() {
                            self.open_button_setup(*id, doc);
                        }
                        if ui
                            .add_enabled(names.len() > 1, egui::Button::new(tr("Delete")))
                            .clicked()
                        {
                            self.delete_segment(o.id, *id);
                        }
                    });
                    self.calc_field(
                        ui,
                        doc,
                        *id,
                        "label",
                        |o| o.label.as_ref(),
                        |o, t| o.label = t,
                    );
                }
                if ui.button(tr("Add segment")).clicked() {
                    self.add_segment(o.id);
                }
            }
            _ => return false,
        }
        ui.separator();
        true
    }

    /// Chart Setup as measured (VIS-48): a Win32 window in Segoe UI 11 px,
    /// BaseCraft's placeholder preview on the left (no live chart yet), the
    /// chart inspector on the right with its three sections.
    fn chart_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        use crate::chrome::rgb;
        use crate::wpf::{self, INK, at};
        let Some(mut e) = self.extra.chart.take() else {
            return;
        };
        let mut done = None;
        let layout_to = (self.layout.table_occurrence & 0xFFF) as u32;
        let related = super::related(doc, layout_to);
        // A setter refuses only an unreadable block: then nothing changes.
        let ok = |r: Result<(), ch::ChartError>| r.is_ok();
        let fr = crate::i18n::french();
        let l = |f: &'static str, en: &'static str| if fr { f } else { en };
        let shut = wpf::dialog(
            ctx,
            "chart_setup",
            tr("Chart Setup"),
            [1022.0, 645.0],
            |ui| {
                let o = wpf::origin(ui);
                let p = ui.painter().clone();
                let preview = at(o, [1.0, 31.0, 729.0, 562.0]);
                p.rect_filled(preview, 0.0, rgb(0xF9F9F9));
                wpf::w32_region(ui, preview, l("aperçu du graphique", "chart preview"));
                // The placeholders, in Georgia 15 px (read at run time).
                let georgia = crate::fonts::georgia(ui.ctx(), 15.0);
                let ink = rgb(0x3C5A78);
                for (r, s, vertical) in [
                    (
                        [6.0, 32.0, 719.0, 21.0],
                        l("Titre du graphique", "Chart Title"),
                        false,
                    ),
                    (
                        [174.0, 57.0, 402.0, 33.0],
                        l("Légende du graphique", "Chart Legend"),
                        false,
                    ),
                    (
                        [76.0, 54.0, 20.0, 473.0],
                        l("Y - Etiquettes", "Y - Labels"),
                        true,
                    ),
                    (
                        [47.0, 252.0, 20.0, 100.0],
                        l("Y - Titre", "Y - Title"),
                        true,
                    ),
                    (
                        [97.0, 528.0, 579.0, 20.0],
                        l("X - Etiquettes", "X - Labels"),
                        false,
                    ),
                    (
                        [325.0, 557.0, 100.0, 20.0],
                        l("X - Titre", "X - Title"),
                        false,
                    ),
                ] {
                    let r = at(o, r);
                    p.rect_filled(r, 0.0, rgb(0xEAEAEA));
                    let id = ui.scope_id().with(("chart_placeholder", s));
                    let resp = ui.interact(r, id, egui::Sense::hover());
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, s));
                    crate::fonts::note(ui.ctx(), id, crate::fonts::GEORGIA, 15.0);
                    let g = p.layout_no_wrap(s.to_string(), georgia.clone(), ink);
                    if vertical {
                        let at = egui::pos2(
                            r.center().x - g.size().y / 2.0,
                            r.center().y + g.size().x / 2.0,
                        );
                        let t = egui::epaint::TextShape::new(at, g, ink)
                            .with_angle(-std::f32::consts::FRAC_PI_2);
                        p.add(t);
                    } else {
                        p.galley(
                            egui::Align2::CENTER_CENTER
                                .anchor_size(r.center(), g.size())
                                .min,
                            g,
                            ink,
                        );
                    }
                }
                // The bar under the preview.
                let bar = at(o, [1.0, 594.0, 729.0, 30.0]);
                p.rect_filled(bar, 0.0, rgb(0xDEE4EA));
                p.hline(bar.x_range(), bar.top() + 0.5, (1.0, rgb(0xA2B1CB)));
                let named = l("barre sous l'aperçu", "bar under the preview");
                wpf::w32_region(ui, at(o, [1.0, 595.0, 729.0, 29.0]), named);
                let blue = rgb(0x8997BC);
                let look = Some((blue, rgb(0x8A98BC), Color32::WHITE));
                let r = at(o, [12.0, 603.0, 98.0, 15.0]);
                if wpf::w32_button(
                    ui,
                    r,
                    l("Permuter les axes", "Swap Axes"),
                    true,
                    false,
                    look,
                )
                .clicked()
                {
                    std::mem::swap(&mut e.x_title, &mut e.y_title);
                    if let Some(s) = e.series.first_mut() {
                        std::mem::swap(&mut e.x, &mut s.data);
                    }
                }
                // ponytail: the preview is not generated, so nothing to pause.
                let r = at(o, [508.0, 598.0, 23.0, 24.0]);
                wpf::w32_region(ui, r, "Pause");
                for dx in [8.0, 13.0] {
                    p.rect_filled(at(o, [508.0 + dx, 605.0, 2.0, 10.0]), 0.0, blue);
                }
                let real = l("Utiliser les données réelles", "Use Real Data");
                let r = at(o, [534.0, 600.0, 188.0, 21.0]);
                let (fill, line) = (rgb(0xFDFDFD), rgb(0xD2D2D2));
                wpf::w32_combo(
                    ui,
                    r,
                    "chart_data",
                    real,
                    true,
                    &[(0u8, real, true)],
                    fill,
                    line,
                );
                // The inspector: three sections, one open.
                let inspector = at(o, [730.0, 31.0, 294.0, 593.0]);
                wpf::w32_region(
                    ui,
                    inspector,
                    l("inspecteur du graphique", "chart inspector"),
                );
                let names = [
                    l("Graphique", "Chart"),
                    "Styles",
                    l("Source de données", "Data Source"),
                ];
                let ys: [f32; 3] = match e.section {
                    0 => [31.0, 584.0, 604.0],
                    1 => [31.0, 51.0, 604.0],
                    _ => [31.0, 51.0, 71.0],
                };
                for (i, name) in names.into_iter().enumerate() {
                    let r = at(o, [730.0, ys[i], 294.0, 20.0]);
                    p.rect_filled(r, 0.0, rgb(0x909FC0));
                    p.rect_stroke(r, 0.0, (1.0, rgb(0xA4B0CB)), egui::StrokeKind::Inside);
                    let open = usize::from(e.section) == i;
                    triangle(
                        &p,
                        egui::pos2(r.left() + 13.0, r.center().y),
                        if open { 'v' } else { '>' },
                        Color32::WHITE,
                    );
                    let t = r.with_min_x(r.left() + 24.0);
                    if wpf::w32_button(
                        ui,
                        r,
                        "",
                        true,
                        false,
                        Some((Color32::TRANSPARENT, Color32::TRANSPARENT, Color32::WHITE)),
                    )
                    .on_hover_text(name)
                    .clicked()
                    {
                        e.section = i as u8;
                    }
                    wpf::w32_region(ui, r, name);
                    p.text(
                        t.left_center(),
                        egui::Align2::LEFT_CENTER,
                        name,
                        crate::chrome::font(wpf::W32_PX),
                        Color32::WHITE,
                    );
                }
                let text = |ui: &egui::Ui, r: [f32; 4], s: &str, on: bool| {
                    let ink = if on { INK } else { rgb(0xA0A0A0) };
                    wpf::w32_text(ui, at(o, r), s, ink)
                };
                let line = |y: f32| {
                    p.hline(
                        at(o, [731.0, y, 293.0, 1.0]).x_range(),
                        o.y + y + 0.5,
                        (1.0, rgb(0xDADADA)),
                    )
                };
                match e.section {
                    0 => {
                        let n = e.series.len();
                        e.sel = e.sel.min(n - 1);
                        let legend = e.settings().and_then(|s| s.legend()).unwrap_or(false);
                        text(ui, [739.0, 66.0, 23.0, 13.0], tr("Title"), true);
                        text(ui, [739.0, 92.0, 24.0, 13.0], "Type", true);
                        line(123.0);
                        text(
                            ui,
                            [739.0, 137.0, 129.0, 13.0],
                            l("Axe des X (horizontal)", "X-Axis (horizontal)"),
                            true,
                        );
                        text(ui, [739.0, 157.0, 23.0, 13.0], tr("Title"), true);
                        text(ui, [739.0, 201.0, 45.0, 15.0], l("Données", "Data"), true);
                        line(248.0);
                        text(
                            ui,
                            [739.0, 261.0, 98.0, 13.0],
                            l("Axe des Y (vertical)", "Y-Axis (vertical)"),
                            true,
                        );
                        text(ui, [739.0, 281.0, 24.0, 13.0], tr("Title"), true);
                        text(ui, [739.0, 326.0, 45.0, 13.0], l("Données", "Data"), true);
                        text(ui, [755.0, 419.0, 197.0, 13.0], tr("Series name"), legend);
                        line(468.0);
                        // The calculations, each with its « … » (Specify Calculation).
                        for (i, x, y, w, name, on) in [
                            (
                                0u8,
                                766.0,
                                62.0,
                                212.0,
                                l("Titre du graphique", "Chart title"),
                                true,
                            ),
                            (
                                1,
                                739.0,
                                175.0,
                                239.0,
                                l("Titre de l’axe X", "X-axis title"),
                                true,
                            ),
                            (
                                2,
                                739.0,
                                219.0,
                                239.0,
                                l("Données de l’axe X", "X-axis data"),
                                true,
                            ),
                            (
                                3,
                                739.0,
                                299.0,
                                239.0,
                                l("Titre de l’axe Y", "Y-axis title"),
                                true,
                            ),
                            (
                                4,
                                739.0,
                                344.0,
                                239.0,
                                l("Données de l’axe Y", "Y-axis data"),
                                true,
                            ),
                            (5, 758.0, 437.0, 219.0, tr("Series name"), legend),
                        ] {
                            let r = at(o, [x, y, w, 20.0]);
                            let sel = e.sel;
                            if on || !e.text(i).is_empty() {
                                wpf::w32_box(ui, r, e.text(i), name, on);
                            } else {
                                // FileMaker's default name, greyed with the legend off.
                                let mut shown = format!("\"{} {}\"", l("Série", "Series"), sel + 1);
                                wpf::w32_box(ui, r, &mut shown, name, false);
                            }
                            let r = at(o, [982.0, y, 21.0, 20.0]);
                            if wpf::w32_button(ui, r, "…", on, false, None).clicked() {
                                e.calc = Some((i, (e.text(i).clone(), layout_to, String::new())));
                            }
                        }
                        let kind = e.kind();
                        let names: Vec<(Kind, &str)> = CHART_KINDS
                            .iter()
                            .map(|(k, n)| (*k, chart_kind_tr(n)))
                            .collect();
                        let items: Vec<_> =
                            names.iter().map(|(k, n)| (*k, *n, *k == kind)).collect();
                        let cur = names.iter().find(|x| x.0 == kind).map_or("", |x| x.1);
                        let r = at(o, [766.0, 90.0, 212.0, 21.0]);
                        let (fill, edge) = (Color32::WHITE, rgb(0x8D8D8D));
                        if let Some(k) =
                            wpf::w32_combo(ui, r, "chart_kind", cur, true, &items, fill, edge)
                            && k != kind
                            && let Some(s) = e.settings()
                        {
                            ok(s.set_kind(k));
                        }
                        wpf::w32_region(ui, r, l("liste Type", "Type list"));
                        // More than one series: which one the boxes show.
                        if n > 1 {
                            let labels: Vec<String> = (1..=n)
                                .map(|i| format!("{} {i}", l("Série", "Series")))
                                .collect();
                            let items: Vec<_> = labels
                                .iter()
                                .enumerate()
                                .map(|(i, s)| (i, s.as_str(), i == e.sel))
                                .collect();
                            let r = at(o, [860.0, 257.0, 118.0, 20.0]);
                            if let Some(i) = wpf::w32_combo(
                                ui,
                                r,
                                "chart_series",
                                &labels[e.sel],
                                true,
                                &items,
                                fill,
                                edge,
                            ) {
                                e.sel = i;
                            }
                            // FileMaker keeps at least one series.
                            if wpf::w32_button(
                                ui,
                                at(o, [982.0, 257.0, 21.0, 20.0]),
                                "−",
                                true,
                                false,
                                None,
                            )
                            .clicked()
                            {
                                e.series.remove(e.sel);
                                e.sel = e.sel.saturating_sub(1);
                            }
                        }
                        let r = at(o, [739.0, 370.0, 128.0, 23.0]);
                        if wpf::w32_button(
                            ui,
                            r,
                            l("Ajouter une série de Y", "Add Y Series"),
                            true,
                            false,
                            None,
                        )
                        .clicked()
                        {
                            e.series.push(SeriesEdit::default());
                            e.sel = e.series.len() - 1;
                        }
                        let mut on = legend;
                        let r = at(o, [739.0, 400.0, 113.0, 13.0]);
                        if wpf::w32_check(ui, r, tr("Show legend"), &mut on, true).clicked()
                            && let Some(s) = e.settings()
                        {
                            ok(s.set_legend(on));
                        }
                        let r = at(o, [739.0, 480.0, 11.0, 11.0]);
                        triangle(&p, r.center(), 'v', INK);
                        wpf::w32_region(ui, r, l("Options des axes", "Axis Options"));
                        text(
                            ui,
                            [754.0, 478.0, 180.0, 13.0],
                            l("Options des axes", "Axis Options"),
                            true,
                        );
                        let mut points =
                            e.settings().and_then(|s| s.data_labels()).unwrap_or(false);
                        let r = at(o, [739.0, 507.0, 264.0, 16.0]);
                        if wpf::w32_check(ui, r, tr("Show data points on chart"), &mut points, true)
                            .clicked()
                            && let Some(s) = e.settings()
                        {
                            ok(s.set_data_labels(points));
                        }
                        // The axis tabs: X in front (🔸 the Y tab's options).
                        let tabs = at(o, [739.0, 532.0, 264.0, 102.0]);
                        wpf::w32_region(
                            ui,
                            tabs,
                            l("onglets Axe des X / Axe des Y", "X-Axis / Y-Axis tabs"),
                        );
                        let page = at(o, [739.0, 552.0, 264.0, 50.0]);
                        p.rect_stroke(page, 0.0, (1.0, rgb(0xD9D9D9)), egui::StrokeKind::Inside);
                        for (i, s) in [l("Axe des X", "X-Axis"), l("Axe des Y", "Y-Axis")]
                            .into_iter()
                            .enumerate()
                        {
                            let t = at(o, [739.0 + 66.0 * i as f32, 532.0, 66.0, 21.0]);
                            p.rect_filled(
                                t,
                                0.0,
                                if i == 0 {
                                    Color32::WHITE
                                } else {
                                    rgb(0xF0F0F0)
                                },
                            );
                            p.rect_stroke(t, 0.0, (1.0, rgb(0xD9D9D9)), egui::StrokeKind::Inside);
                            p.text(
                                t.center(),
                                egui::Align2::CENTER_CENTER,
                                s,
                                crate::chrome::font(wpf::W32_PX),
                                INK,
                            );
                        }
                        let angle = l("Angle d'étiquette :", "Label angle:");
                        text(ui, [751.0, 567.0, 105.0, 13.0], angle, true);
                        // Byte 161 (CHT-02 §2.2).
                        let turn = e.settings().and_then(|s| s.x_label_angle()).unwrap_or(0);
                        let mut typed = turn.to_string();
                        let r = at(o, [884.0, 562.0, 33.0, 23.0]);
                        let name = angle.trim_end_matches([' ', ':']);
                        let mut new = turn;
                        if wpf::w32_box(ui, r, &mut typed, name, true).changed() {
                            new = match typed.trim() {
                                "" => 0,
                                t => t.parse::<u8>().map_or(turn, |a| a.min(90)),
                            };
                        }
                        let arrows = at(o, [925.0, 562.0, 17.0, 23.0]);
                        p.rect_filled(arrows, 0.0, rgb(0xFAFAFA));
                        triangle(
                            &p,
                            egui::pos2(arrows.center().x, arrows.top() + 6.0),
                            '^',
                            rgb(0x1A1A1A),
                        );
                        triangle(
                            &p,
                            egui::pos2(arrows.center().x, arrows.bottom() - 6.0),
                            'v',
                            rgb(0x1A1A1A),
                        );
                        let step = ui.interact(
                            arrows,
                            ui.scope_id().with("chart_angle"),
                            egui::Sense::click(),
                        );
                        if let Some(p) = step.interact_pointer_pos().filter(|_| step.clicked()) {
                            new = match p.y < arrows.center().y {
                                true => turn.saturating_add(1).min(90),
                                false => turn.saturating_sub(1),
                            };
                        }
                        if new != turn
                            && let Some(s) = e.settings()
                        {
                            ok(s.set_x_label_angle(new));
                        }
                    }
                    // Styles and Source de données: BaseCraft's own options.
                    section => {
                        let top = if section == 1 { 75.0 } else { 95.0 };
                        let bottom = if section == 1 { 600.0 } else { 620.0 };
                        let r = at(o, [738.0, top, 280.0, bottom - top]);
                        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
                        child.style_mut().override_font_id = Some(crate::chrome::font(wpf::W32_PX));
                        egui::ScrollArea::vertical()
                            .id_salt(("chart_section", section))
                            .auto_shrink(false)
                            .show(&mut child, |ui| {
                                let kind = e.kind();
                                if section == 1 {
                                    if let Some(s) = e.settings() {
                                        chart_options(ui, s, kind);
                                    }
                                    return;
                                }
                                egui::Grid::new("chart_source")
                                    .num_columns(2)
                                    .show(ui, |ui| {
                                        // The shown series' own data
                                        // (CHT-01 v1.1 §2.4).
                                        let own = [
                                            (6, "X-axis data"),
                                            (7, "Radius data"),
                                            (8, "Label data"),
                                        ];
                                        for (i, n) in own {
                                            if kind != Kind::Bubble {
                                                break;
                                            }
                                            let name = ui.label(format!(
                                                "{} ({} {})",
                                                tr(n),
                                                l("Série", "Series"),
                                                e.sel + 1
                                            ));
                                            ui.add(
                                                egui::TextEdit::singleline(e.text(i))
                                                    .desired_width(110.0),
                                            )
                                            .labelled_by(name.id);
                                            ui.end_row();
                                        }
                                        chart_source_rows(ui, doc, &mut e, &related);
                                    });
                            });
                    }
                }
                // ponytail: no help pages to open yet.
                let r = at(o, [12.0, 647.0, 98.0, 20.0]);
                let link = rgb(0x0066CC);
                wpf::w32_text(ui, r, l("En savoir plus...", "Learn More..."), link);
                let w = p
                    .layout_no_wrap(
                        l("En savoir plus...", "Learn More...").into(),
                        crate::chrome::font(wpf::W32_PX),
                        link,
                    )
                    .size()
                    .x;
                p.hline(r.left()..=r.left() + w, r.top() + 12.5, (1.0, link));
                if let Some(err) = &e.error {
                    wpf::w32_text(
                        ui,
                        at(o, [130.0, 647.0, 700.0, 13.0]),
                        err,
                        Color32::from_rgb(190, 40, 40),
                    );
                }
                if wpf::w32_button(
                    ui,
                    at(o, [849.0, 642.0, 75.0, 23.0]),
                    l("Fin", "Done"),
                    true,
                    true,
                    None,
                )
                .clicked()
                {
                    done = Some(true);
                }
                if wpf::w32_button(
                    ui,
                    at(o, [931.0, 642.0, 75.0, 23.0]),
                    tr("Cancel"),
                    true,
                    false,
                    None,
                )
                .clicked()
                {
                    done = Some(false);
                }
            },
        );
        if shut {
            done = Some(false);
        }
        if let Some((i, c)) = e.calc.take() {
            let mut open = Some(c);
            if let Some(t) = super::controls_ui::calc_dialog(ctx, doc, &mut open) {
                *e.text(i) = t;
            }
            if let Some(c) = open {
                e.calc = Some((i, c));
            }
        }

        match done {
            Some(true) => match e.build(doc) {
                Ok(c) => match e.rect.take() {
                    Some(r) => {
                        self.insert_chart(r, c);
                    }
                    None => self.set_chart(e.id, c),
                },
                Err(err) => {
                    e.error = Some(err);
                    self.extra.chart = Some(e);
                }
            },
            Some(false) => {}
            None => self.extra.chart = Some(e),
        }
    }

    /// Replaces the chart of object `id` (one `Formatage` step).
    fn set_chart(&mut self, id: u64, c: Chart) {
        if self.object(id).and_then(|o| o.chart.as_deref()) == Some(&c) {
            return;
        }
        self.checkpoint_as(Action::Format);
        if let Some(o) = self.object_mut(id) {
            o.chart = Some(Box::new(c));
        }
    }

    /// Format › Conditional Formatting…: one object selected.
    pub fn can_conditional(&self) -> bool {
        self.sel.len() == 1
    }

    /// Format › Set Script Triggers… (SCR-04): one object selected.
    pub fn can_set_triggers(&self) -> bool {
        self.sel.len() == 1
    }

    /// Opens Set Script Triggers on the object selected, on a copy of its
    /// triggers: OK writes them where Inspector › Data does.
    pub fn open_triggers(&mut self) {
        if !self.can_set_triggers() {
            return;
        }
        if let Some(o) = self.sel.first().and_then(|id| self.object(*id)) {
            let first = object_events(o.kind)[0];
            self.extra.trig = Some((o.id, o.triggers.clone(), first, BTreeMap::new()));
        }
    }

    /// The object's triggers become `ts` (an Inspector edit: one undo
    /// step), the Inspector's parameter texts read again.
    fn set_triggers(&mut self, id: u64, ts: Vec<fmp12::triggers::Trigger>) {
        if self.object(id).is_none_or(|o| o.triggers == ts) {
            return;
        }
        self.touch("triggers");
        self.extra.params.retain(|k, _| k.0 != id);
        if let Some(x) = self.object_mut(id) {
            x.triggers = ts;
        }
    }

    pub fn open_conditional(&mut self, doc: &Doc) {
        if !self.can_conditional() {
            return;
        }
        if let Some(o) = self.sel.first().and_then(|id| self.object(*id)).cloned() {
            let rows = o.conditions.iter().map(|k| CondRow::read(doc, k)).collect();
            self.extra.cond = Some((o.id, rows, 0));
        }
    }

    /// The one web viewer selected (Format › Web Viewer Setup…).
    fn web_selected(&self) -> Option<LayoutObject> {
        self.sel
            .first()
            .and_then(|id| self.object(*id))
            .filter(|o| o.external.is_some_and(|e| e.0 == ly::WEB_VIEWER) && self.sel.len() == 1)
            .cloned()
    }

    pub fn can_web_setup(&self) -> bool {
        self.web_selected().is_some()
    }

    pub fn open_web_setup_selected(&mut self, doc: &Doc) {
        if let Some(o) = self.web_selected() {
            self.open_web_setup(o.bounds.clone(), Some(o.id), doc);
        }
    }

    /// The one chart selected (Format › Chart Setup…).
    fn chart_selected(&self) -> Option<u64> {
        self.sel
            .first()
            .filter(|id| {
                self.sel.len() == 1 && self.object(**id).is_some_and(|o| o.chart.is_some())
            })
            .copied()
    }

    pub fn can_chart_setup(&self) -> bool {
        self.chart_selected().is_some()
    }

    pub fn open_chart_setup_selected(&mut self, doc: &Doc) {
        if let Some(id) = self.chart_selected() {
            self.open_chart_setup(id, doc);
        }
    }

    /// Layouts › Set Tab Order… (LAY-06 v1.10 §2.2.1): the floating
    /// panel, and an arrow on every object that can take part, numbered
    /// from the layout's order.
    pub fn open_tab_order(&mut self) {
        self.end_text_edit();
        let nums = self
            .layout
            .tab_order
            .iter()
            .filter(|id| self.object(**id).is_some())
            .zip(1..)
            .map(|(id, n)| (*id, n))
            .collect();
        self.extra.tabs = Some(TabEdit {
            nums,
            ..Default::default()
        });
    }

    /// Set Tab Order's arrows: the number each shows, by object.
    #[cfg(test)]
    pub fn tab_edit(&self) -> Option<&BTreeMap<u64, u32>> {
        self.extra.tabs.as_ref().map(|t| &t.nums)
    }

    /// The arrow selected in Set Tab Order.
    #[cfg(test)]
    pub fn tab_selected(&self) -> Option<u64> {
        self.extra.tabs.as_ref()?.sel.as_ref().map(|s| s.0)
    }

    /// Whether Set Tab Order is open (the layout's own clicks and keys
    /// are the arrows').
    pub fn tab_order_open(&self) -> bool {
        self.extra.tabs.is_some()
    }

    /// The arrows of Set Tab Order on the canvas (VIS-78b), `o0` the
    /// layout's origin on screen: a click on one numbers or selects it,
    /// typing renumbers the one selected. Whether the panel is open.
    pub(super) fn tab_arrows(
        &mut self,
        ui: &mut egui::Ui,
        painter: &egui::Painter,
        o0: egui::Pos2,
    ) -> bool {
        let Some(mut t) = self.extra.tabs.take() else {
            return false;
        };
        let l = &self.layout;
        let mut clicked = None;
        let mut focus = None;
        let mut arrows = Vec::new();
        for o in l
            .objects
            .iter()
            .filter(|o| tab_kind(o.kind) && super::visible(l, o))
        {
            let b = super::rect_of(&l.absolute(o)).translate(o0.to_vec2());
            let (outline, body) = arrow_shape(b, o.kind == kind::POPOVER_BUTTON);
            let hit = Rect::from_points(&outline);
            let id = ui.scope_id().with(("tab_arrow", o.id));
            let r = ui.interact(hit, id, egui::Sense::click());
            arrows.push(id);
            let shown = t.shown(o.id);
            r.widget_info(|| {
                let mut w = egui::WidgetInfo::labeled(
                    egui::accesskit::Role::Button,
                    true,
                    format!("{} {}", tr("Tab order arrow"), o.id),
                );
                w.current_text_value = Some(shown.clone());
                w
            });
            if r.clicked() {
                clicked = Some(o.id);
            }
            let selected = t.sel.as_ref().is_some_and(|s| s.0 == o.id);
            if selected {
                focus = Some(r);
            }
            paint_arrow(painter, &outline, body, &shown, selected);
        }
        if let Some(id) = clicked {
            t.click(id);
        }
        if let Some(r) = focus.filter(|_| clicked.is_none()) {
            // The arrow keeps the keyboard: Tab is its own, not egui's.
            let filter = egui::EventFilter {
                tab: true,
                horizontal_arrows: true,
                vertical_arrows: true,
                escape: false,
            };
            // The keyboard is the arrows' unless another widget has it.
            let ours = ui
                .memory(|m| m.focused())
                .is_none_or(|f| arrows.contains(&f));
            if ours {
                if r.has_focus() {
                    ui.memory_mut(|m| m.set_focus_lock_filter(r.id, filter));
                } else {
                    r.request_focus();
                }
                let events = ui.input(|i| i.events.clone());
                for e in events {
                    match e {
                        egui::Event::Text(s) => t.type_text(&s),
                        egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } if !modifiers.any() => match key {
                            egui::Key::Backspace | egui::Key::Delete => t.erase(),
                            egui::Key::Tab => t.tab(),
                            egui::Key::Enter => t.enter(),
                            _ => {}
                        },
                        _ => {}
                    }
                }
            }
        } else if let Some(c) = clicked {
            let id = ui.scope_id().with(("tab_arrow", c));
            ui.memory_mut(|m| m.request_focus(id));
        }
        self.extra.tabs = Some(t);
        true
    }

    /// A calculation of the object, edited as text and compiled as it is
    /// typed (`slot` names it; `get`/`set` read and write the tokens).
    pub(super) fn calc_field(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Doc,
        id: u64,
        slot: &'static str,
        get: fn(&LayoutObject) -> Option<&Vec<u8>>,
        set: fn(&mut LayoutObject, Option<Vec<u8>>),
    ) {
        let Some(o) = self.object(id) else { return };
        let popover = o.kind == kind::POPOVER;
        let cur = get(o).map(|t| calc_text(doc, t)).unwrap_or_default();
        let buf = self.extra.calcs.entry((id, slot)).or_insert(cur);
        let r = ui.add(egui::TextEdit::singleline(buf).desired_width(f32::INFINITY));
        let name = match slot {
            "tooltip" => tr("Tooltip"),
            "placeholder" => tr("Placeholder text"),
            "hide" => tr("Hide object when"),
            "url" => tr("Web address"),
            _ if popover => tr("Title"),
            _ => tr("Label"),
        };
        let r = crate::chrome::named(r, name);
        let text = buf.clone();
        let result = if text.trim().is_empty() {
            Ok(None)
        } else {
            compile(doc, &text).map(Some)
        };
        if let Err(e) = &result {
            ui.colored_label(Color32::from_rgb(190, 40, 40), e);
        }
        if r.changed()
            && let Ok(tokens) = result
        {
            self.touch(slot);
            if let Some(o) = self.object_mut(id) {
                set(o, tokens);
            }
        }
    }

    /// Inspector › Position additions: tooltip and the sliding options.
    pub(super) fn position_extra(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Doc,
        ids: &[u64],
        tooltip: bool,
    ) {
        if let ([id], true) = (ids, tooltip) {
            ui.label(tr("Tooltip"));
            self.calc_field(
                ui,
                doc,
                *id,
                "tooltip",
                |o| o.tooltip.as_ref(),
                |o, t| o.tooltip = t,
            );
        }
        let Some(o) = self.object(ids[0]).cloned() else {
            return;
        };
        for (bit, name) in [
            (ly::SLIDE_DIRECTLY_ABOVE, "Only objects directly above"),
            (ly::RESIZE_PART, "Also resize enclosing part"),
        ] {
            let mut on = o.options & bit != 0;
            if ui
                .add_enabled(
                    o.options & ly::SLIDE_UP != 0,
                    egui::Checkbox::new(&mut on, tr(name)),
                )
                .changed()
            {
                self.touch(name);
                for x in self
                    .layout
                    .objects
                    .iter_mut()
                    .filter(|x| ids.contains(&x.id))
                {
                    x.options = if on {
                        x.options | bit
                    } else {
                        x.options & !bit
                    };
                }
            }
        }
        if let [id] = ids {
            self.control_options(ui, doc, *id);
        }
    }

    /// The navigation dots' size of slide control `id`, in points: `.dot`
    /// width and height, as the theme sets them.
    pub(super) fn set_dot_size(&mut self, id: u64, size: f32) {
        let v = super::pt(size.round() as f64);
        self.set_styles(&[id], "dot_size", |s| {
            let s = theme::with_local_prop(s, theme::DOT, NORMAL, theme::prop::WIDTH, Some(&v));
            theme::with_local_prop(&s, theme::DOT, NORMAL, theme::prop::HEIGHT, Some(&v))
        });
    }

    /// Inspector › Position of a slide control (navigation dots, their
    /// size, swipe gestures, animations, panel names) or of a popover or
    /// its button (the popover's title bar and title calculation).
    pub(super) fn control_options(&mut self, ui: &mut egui::Ui, doc: &Doc, id: u64) {
        let Some(o) = self.object(id).cloned() else {
            return;
        };
        match o.kind {
            kind::SLIDE_CONTROL => {
                ui.separator();
                ui.strong(tr("Slide Control"));
                let mut flags = o.flags;
                for (bit, name) in SLIDE_OPTIONS {
                    let mut on = flags & bit == 0;
                    if ui.checkbox(&mut on, tr(name)).changed() {
                        flags ^= bit;
                    }
                }
                // APP-09 🔸: the number of panels (FileMaker's Inspector).
                let count = self.slide_panels(id).len();
                let mut n = count;
                ui.horizontal(|ui| {
                    ui.label(super::controls_ui::t("Panels"));
                    crate::chrome::named(
                        ui.add(egui::DragValue::new(&mut n).range(1..=20)),
                        super::controls_ui::t("Panels"),
                    );
                });
                if n != count {
                    self.set_slide_panels(id, n);
                }
                if flags != o.flags {
                    self.touch("slide_options");
                    if let Some(x) = self.object_mut(id) {
                        x.flags = flags;
                    }
                }
                let theme = doc.db.themes.iter().find(|t| t.number == self.layout.theme);
                let mut size = crate::look::resolve(theme, &ObjectStyle::parse(&o.style_raw)).dot;
                let before = size;
                ui.add_enabled_ui(flags & ly::slide::NO_DOTS == 0, |ui| {
                    ui.horizontal(|ui| {
                        ui.label(tr("Navigation dot size"));
                        crate::chrome::named(
                            ui.add(
                                egui::DragValue::new(&mut size)
                                    .range(2.0..=40.0)
                                    .suffix(" pt"),
                            ),
                            tr("Navigation dot size"),
                        );
                    });
                });
                if size != before {
                    self.set_dot_size(id, size);
                }
                ui.label(tr("Panel names"));
                let panels: Vec<(u64, String)> = self
                    .layout
                    .objects
                    .iter()
                    .filter(|x| x.parent == Some(id) && x.kind == kind::SLIDE_PANEL)
                    .map(|x| (x.id, x.name.clone()))
                    .collect();
                for (i, (pid, name)) in panels.into_iter().enumerate() {
                    let mut n = name.clone();
                    ui.horizontal(|ui| {
                        ui.label(format!("{} {}", tr("Panel"), i + 1));
                        crate::chrome::named(
                            ui.add(egui::TextEdit::singleline(&mut n).desired_width(140.0)),
                            &format!("{} {}", tr("Panel"), i + 1),
                        );
                    });
                    if n != name {
                        self.touch("panel_name");
                        if let Some(x) = self.object_mut(pid) {
                            x.name = n;
                        }
                    }
                }
            }
            kind::POPOVER | kind::POPOVER_BUTTON => {
                let Some(pop) = (if o.kind == kind::POPOVER {
                    Some(o.id)
                } else {
                    o.popover
                }) else {
                    return;
                };
                let Some(p) = self.object(pop).cloned() else {
                    return;
                };
                ui.separator();
                ui.strong(tr("Popover"));
                let mut shown = super::title_bar_shown(&p);
                if ui.checkbox(&mut shown, tr("Show title bar")).changed() {
                    self.touch("popover_title");
                    if let Some(x) = self.object_mut(pop) {
                        super::show_title_bar(x, shown, tr("Popover"));
                    }
                }
                if shown {
                    ui.label(tr("Title"));
                    self.calc_field(
                        ui,
                        doc,
                        pop,
                        "label",
                        |o| o.label.as_ref(),
                        |o, t| {
                            // An empty title keeps the bar (an empty text).
                            o.label =
                                Some(t.unwrap_or_else(|| fmp12::save::text_literal_tokens("")));
                        },
                    );
                }
            }
            _ => {}
        }
    }

    /// Inspector › Data additions: placeholder, "hide object when", and the
    /// data formats of a field.
    pub(super) fn data_extra(&mut self, ui: &mut egui::Ui, doc: &Doc, ids: &[u64], hide: bool) {
        let Some(o) = self.object(ids[0]).cloned() else {
            return;
        };
        if o.kind == kind::FIELD && ids.len() == 1 {
            ui.label(tr("Placeholder text"));
            self.calc_field(
                ui,
                doc,
                o.id,
                "placeholder",
                |o| o.placeholder.as_ref(),
                |o, t| o.set_placeholder(t),
            );
            // LAY-02 v1.13 §2.11: ticked without a placeholder it stores
            // nothing (X29), so it waits for one. v1.15 §2.11.1: unticked
            // sets « not in Find mode ».
            let bit = ly::field_flags::FO_PLACEHOLDER_NO_FIND;
            let mut find = o.placeholder_in_find();
            let label = super::panes::t("Show placeholder in Find mode");
            if ui
                .add_enabled(
                    o.placeholder.is_some(),
                    egui::Checkbox::new(&mut find, label),
                )
                .changed()
            {
                self.each_field(ids, "placeholder_find", |x| {
                    x.field_flags = if find {
                        x.field_flags & !bit
                    } else {
                        x.field_flags | bit
                    };
                });
            }
        }
        if ids.len() == 1 && hide {
            ui.label(tr("Hide object when"));
            self.calc_field(
                ui,
                doc,
                o.id,
                "hide",
                |o| o.hide.as_ref(),
                |o, t| o.hide = t,
            );
            let mut find = o.options & ly::HIDE_IN_FIND != 0;
            if ui.checkbox(&mut find, tr("Apply in Find mode")).changed() {
                self.touch("hide_find");
                if let Some(x) = self.object_mut(o.id) {
                    x.options ^= ly::HIDE_IN_FIND;
                }
            }
        }
        if ids.len() == 1 {
            self.icon_section(ui, doc, o.id);
            self.triggers_section(ui, doc, o.id);
        }
        if o.kind != kind::FIELD {
            return;
        }
        ui.separator();
        ui.label(tr("Data formatting"));
        let Some(mut f) = o.format.clone() else {
            if ui.button(tr("Set data formats")).clicked() {
                self.touch("format");
                for x in self
                    .layout
                    .objects
                    .iter_mut()
                    .filter(|x| ids.contains(&x.id))
                {
                    x.format = Some(Format::new_default());
                }
            }
            return;
        };
        let before = f.clone();
        format_editor(ui, doc, &mut f);
        if f != before {
            self.touch("format");
            for x in self
                .layout
                .objects
                .iter_mut()
                .filter(|x| ids.contains(&x.id) && x.kind == kind::FIELD)
            {
                x.format = Some(f.clone());
            }
        }
    }

    /// The store id of an icon with this SVG: one the file (or this
    /// session) already holds, else a new one.
    pub(super) fn icon_picture(&mut self, doc: &Doc, name: &str, svg: &[u8]) -> u32 {
        let found = doc
            .db
            .pictures
            .iter()
            .chain(&self.extra.pictures)
            .find(|(_, p)| p.streams.get(b"SVG ").map(Vec::as_slice) == Some(svg))
            .map(|(id, _)| *id);
        if let Some(id) = found {
            return id;
        }
        let id = doc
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
            .insert(id, fmp12::containers::Stored::new_icon(name, svg));
        id
    }

    pub(super) fn set_icon(&mut self, id: u64, icon: Option<ly::Icon>) {
        if self.object(id).map(|o| o.icon) == Some(icon) {
            return;
        }
        self.touch("icon");
        if let Some(o) = self.object_mut(id) {
            o.icon = icon;
        }
    }

    /// Inspector › Data of a button or button bar segment: its icon (none,
    /// the file's icons, BaseCraft's own, or an SVG file), size and label
    /// position (Button Setup's icon choices in FileMaker).
    pub(super) fn icon_section(&mut self, ui: &mut egui::Ui, doc: &Doc, id: u64) {
        let Some(o) = self.object(id).cloned() else {
            return;
        };
        if !matches!(o.kind, kind::BUTTON | kind::POPOVER_BUTTON) {
            return;
        }
        ui.separator();
        ui.label(tr("Icon"));
        let mut choices: Vec<IconChoice> = doc
            .db
            .pictures
            .iter()
            .chain(&self.extra.pictures)
            .filter_map(|(id, p)| {
                Some((Some(*id), p.name.clone(), p.streams.get(b"SVG ")?.clone()))
            })
            .collect();
        // BaseCraft's one built-in icon (LAY-10: no FileMaker drawings).
        let svg = fmstore::icons::import_svg(fmstore::icons::PLACEHOLDER_SVG).into_bytes();
        if !choices.iter().any(|c| c.2 == svg) {
            let name = fmstore::icons::DEFAULT_ICON_NAME.to_string();
            choices.push((None, name, svg));
        }
        let current = o.icon.map(|i| i.picture);
        let size = o.icon.map_or(16, |i| i.size);
        let label = o.label.is_some() || o.text.as_ref().is_some_and(|t| !t.is_empty());
        let position = o.icon.map_or(
            if label {
                ly::icon_position::LEFT
            } else {
                ly::icon_position::ICON_ONLY
            },
            |i| i.position,
        );
        let mut picked: Option<Option<IconChoice>> = None;
        let mut bad_file = false;
        ui.horizontal_wrapped(|ui| {
            if ui
                .selectable_label(current.is_none(), tr("No icon"))
                .clicked()
            {
                picked = Some(None);
            }
            for c in &choices {
                let (r, resp) = ui.allocate_exact_size(Vec2::splat(26.0), egui::Sense::click());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &c.1));
                let on = c.0.is_some() && c.0 == current;
                if on || resp.hovered() {
                    ui.painter()
                        .rect_filled(r, 3.0, ui.visuals().selection.bg_fill);
                }
                crate::svg::paint(
                    ui.ctx(),
                    ui.painter(),
                    r.shrink(4.0),
                    &c.2,
                    ui.visuals().text_color(),
                );
                if resp.on_hover_text(&c.1).clicked() {
                    picked = Some(Some(c.clone()));
                }
            }
            if ui.button(tr("SVG file…")).clicked()
                && let Some((name, data)) = crate::container::pick_file(false)
            {
                if crate::svg::raster(&data, 16, 16, [0; 3]).is_some() {
                    picked = Some(Some((None, name, data)));
                } else {
                    bad_file = true;
                }
            }
        });
        if bad_file {
            self.extra.calcs.insert(
                (id, "icon_error"),
                tr("This SVG file cannot be drawn.").into(),
            );
        }
        if let Some(err) = self.extra.calcs.get(&(id, "icon_error")) {
            ui.colored_label(Color32::from_rgb(190, 40, 40), err);
        }
        match picked {
            Some(None) => self.set_icon(id, None),
            Some(Some((stored, name, svg))) => {
                self.extra.calcs.remove(&(id, "icon_error"));
                let picture = match stored {
                    Some(p) => p,
                    None => self.icon_picture(doc, &name, &svg),
                };
                self.set_icon(
                    id,
                    Some(ly::Icon {
                        picture,
                        size,
                        position,
                    }),
                );
            }
            None => {}
        }
        let Some(icon) = self.object(id).and_then(|o| o.icon) else {
            return;
        };
        let mut i = icon;
        ui.horizontal(|ui| {
            ui.label(tr("Icon size"));
            crate::chrome::named(
                ui.add(egui::DragValue::new(&mut i.size).range(4..=256)),
                tr("Icon size"),
            );
        });
        let r = egui::ComboBox::from_id_salt("icon_position")
            .selected_text(
                ICON_POSITIONS
                    .iter()
                    .find(|p| p.0 == i.position)
                    .map_or("?", |p| tr(p.1)),
            )
            .show_ui(ui, |ui| {
                for (v, n) in ICON_POSITIONS {
                    ui.selectable_value(&mut i.position, v, tr(n));
                }
            });
        crate::chrome::named(r.response, super::panes::t("Icon position"));
        if i != icon {
            self.set_icon(id, Some(i));
        }
    }

    /// Inspector › Data: the object's script triggers (FileMaker's Format ›
    /// Set Script Triggers…): per event a script, its parameter and the
    /// modes it runs in.
    fn triggers_section(&mut self, ui: &mut egui::Ui, doc: &Doc, id: u64) {
        use crate::layout_setup;
        use fmp12::triggers::{Trigger, mode};
        let Some(o) = self.object(id).cloned() else {
            return;
        };
        ui.separator();
        let scripts = self.extra.scripts.clone();
        let script_name = |sid: u32| {
            scripts
                .iter()
                .find(|s| s.0 == sid)
                .map_or(format!("#{sid}"), |s| s.1.clone())
        };
        let mut ts = o.triggers.clone();
        let params = &mut self.extra.params;
        egui::CollapsingHeader::new(layout_setup::t("Script Triggers"))
            .id_salt(("object_triggers", id))
            .default_open(!ts.is_empty())
            .show(ui, |ui| {
                for &e in object_events(o.kind) {
                    let name = fmp12::triggers::event_name(e).unwrap_or("?");
                    let at = ts.iter().position(|x| x.event == e);
                    let mut on = at.is_some();
                    if ui.checkbox(&mut on, layout_setup::t(name)).changed() {
                        match at {
                            None => ts.push(Trigger {
                                event: e,
                                script: scripts.first().map_or(0, |s| s.0),
                                modes: mode::BROWSE,
                                parameter: None,
                            }),
                            Some(i) => {
                                ts.remove(i);
                                params.remove(&(id, e));
                            }
                        }
                    }
                    let Some(tg) = ts.iter_mut().find(|x| x.event == e) else {
                        continue;
                    };
                    ui.indent(("trigger", e), |ui| {
                        ui.horizontal(|ui| {
                            ui.label(layout_setup::t("Script:"));
                            let r = egui::ComboBox::from_id_salt(("trigger_script", id, e))
                                .selected_text(script_name(tg.script))
                                .show_ui(ui, |ui| {
                                    for (sid, n) in &scripts {
                                        ui.selectable_value(&mut tg.script, *sid, n);
                                    }
                                });
                            crate::chrome::named(r.response, layout_setup::t("Script:"));
                        });
                        ui.horizontal(|ui| {
                            ui.label(layout_setup::t("Enable in:"));
                            for (bit, n) in [(mode::BROWSE, "Browse"), (mode::FIND, "Find")] {
                                let mut m = tg.modes & bit != 0;
                                if ui.checkbox(&mut m, layout_setup::t(n)).changed() {
                                    tg.modes ^= bit;
                                }
                            }
                        });
                        ui.label(layout_setup::t("Parameter:"));
                        let cur = tg
                            .parameter
                            .as_ref()
                            .map(|p| calc_text(doc, &p.0))
                            .unwrap_or_default();
                        let buf = params.entry((id, e)).or_insert(cur);
                        let resp =
                            ui.add(egui::TextEdit::singleline(buf).desired_width(f32::INFINITY));
                        let resp = crate::chrome::named(resp, layout_setup::t("Parameter:"));
                        let result = if buf.trim().is_empty() {
                            Ok(None)
                        } else {
                            compile(doc, buf).map(Some)
                        };
                        match result {
                            Err(err) => {
                                ui.colored_label(Color32::from_rgb(190, 40, 40), err);
                            }
                            Ok(p) if resp.changed() => {
                                tg.parameter = p.map(fmp12::scripts::Calc);
                            }
                            Ok(_) => {}
                        }
                    });
                }
            });
        if ts != o.triggers {
            self.touch("triggers");
            if let Some(x) = self.object_mut(id) {
                x.triggers = ts;
            }
        }
    }

    /// Conditional Formatting, Set Tab Order and Web Viewer Setup dialogs.
    pub(super) fn object_dialogs(&mut self, ctx: &egui::Context, doc: &Doc) {
        self.conditions_dialog(ctx, doc);
        self.triggers_dialog(ctx, doc);
        self.tab_order_dialog(ctx);
        self.web_dialog(ctx, doc);
        self.chart_dialog(ctx, doc);
        self.entry_calc_dialog(ctx, doc);
        self.layout_calc_dialog(ctx, doc);
        self.symbol_dialog(ctx, doc);
    }

    /// LAY-09 v1.11 §2.1.4: *Insertion › Calcul du modèle…* (and the text
    /// tool's menu, LAY-14 §2.7) opens « Calcul » on the layout's
    /// occurrence. 🔸 The result-type menu is left out (its storage is
    /// not known).
    pub fn open_layout_calc(&mut self) {
        self.end_text_edit();
        let to = (self.layout.table_occurrence & 0xFFF) as u32;
        self.extra.layout_calc = Some((String::new(), to, String::new()));
    }

    /// « Calcul »: *OK* puts `<<ƒ:formula>>` (the formula as the user's
    /// language shows it) where the Insert menu puts text, 7.1 = `A8` for
    /// a new object, the formula kept as the object's layout calculation.
    /// A formula that does not compile keeps the dialog open.
    fn layout_calc_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some(c) = self.extra.layout_calc.take() else {
            return;
        };
        let to = c.1;
        let mut open = Some(c);
        let (title, note) = if crate::i18n::french() {
            (
                "Calcul",
                "Ce calcul sera évalué en fonction du contexte déterminé lors de l'exécution.",
            )
        } else {
            (
                "Calculation",
                "This calculation will be evaluated in the context determined at runtime.",
            )
        };
        let mut result = self.extra.layout_calc_result;
        let r = super::controls_ui::calc_dialog_titled(
            ctx,
            doc,
            &mut open,
            title,
            Some(note),
            Some(&mut result),
        );
        self.extra.layout_calc_result = result;
        if let Some(text) = r
            && !self.insert_layout_calc(doc, &text)
        {
            open = Some((text, to, String::new()));
        }
        if let Some(c) = open {
            self.extra.layout_calc = Some(c);
        }
    }

    /// « Calcul »'s *OK* with formula `text`: false when it is empty or
    /// does not compile.
    pub fn insert_layout_calc(&mut self, doc: &Doc, text: &str) -> bool {
        if text.trim().is_empty() {
            return false;
        }
        let Ok(tokens) = compile(doc, &crate::fr_names::english(text)) else {
            return false;
        };
        // The formula as typed, in the UI's language.
        let shown = format!(
            "<<ƒ:{}>>",
            crate::fr_names::display(&crate::fr_names::english(text))
        );
        let flags = fmstore::layouts::TEXT_PLACEHOLDERS | fmstore::layouts::TEXT_CALC;
        self.insert_layout_text(doc, &shown, shown.clone(), flags, Some(tokens));
        true
    }

    /// LAY-09 v1.11 §2.1.3: *Insertion › Autre symbole…*, the first row
    /// selected.
    pub fn open_other_symbol(&mut self) {
        self.end_text_edit();
        self.extra.symbol = Some(0);
    }

    /// « Sélectionner un symbole à insérer »: the `Get` names, *OK*
    /// inserts the selected one as `{{1000 + code}}`.
    fn symbol_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some(mut pick) = self.extra.symbol else {
            return;
        };
        let fr = crate::i18n::french();
        let list = other_symbols();
        let mut close = None;
        let title = if fr {
            "Sélectionner un symbole à insérer"
        } else {
            "Select a symbol to insert"
        };
        // VIS-95: a 334 × 303 px WPF dialog.
        let shut = crate::wpf::dialog(ctx, "other_symbol", title, [334.0, 303.0], |ui| {
            use crate::wpf::{self, ROW_INK, at};
            let o = wpf::origin(ui);
            let intro = if fr {
                "Les symboles disponibles suivants sont identiques au paramètre des fonctions Obtenir()."
            } else {
                "The following available symbols are the same as the parameter of the Get() functions."
            };
            wpf::para(ui, at(o, [11.0, 42.0, 279.0, 30.0]), intro);
            let rows = at(o, [11.0, 127.0, 311.0, 151.0]);
            wpf::list_box(ui, rows, crate::chrome::rgb(0x828790));
            crate::chrome::region(ui, rows, if fr { "Symboles" } else { "Symbols" });
            let inner = rows.shrink(1.0);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            egui::ScrollArea::vertical()
                .id_salt("symbol_rows")
                .auto_shrink(false)
                .show(&mut child, |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.add_space(1.0);
                    for (i, (name, _)) in list.iter().enumerate() {
                        let (rr, _) = ui.allocate_exact_size(
                            egui::vec2(inner.width(), 20.0),
                            egui::Sense::hover(),
                        );
                        let r = egui::Rect::from_min_size(
                            rr.min + egui::vec2(1.0, 0.0),
                            egui::vec2(290.0, 19.0),
                        );
                        if pick == i {
                            ui.painter()
                                .rect_filled(r, 0.0, crate::chrome::rgb(0xCCE8FF));
                        }
                        let resp = wpf::row(ui, r, ("symbol", i));
                        resp.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::accesskit::Role::ListItem,
                                true,
                                pick == i,
                                name,
                            )
                        });
                        // Its text, a widget of its own as WPF exposes it.
                        let w = wpf::width(ui, name);
                        let tr = egui::Rect::from_min_size(
                            r.min + egui::vec2(8.0, 2.0),
                            egui::vec2(w, 15.0),
                        );
                        let text = wpf::text_in(ui, tr, name, name, ROW_INK);
                        if resp.clicked() || text.clicked() {
                            pick = i;
                        }
                        if resp.double_clicked() || text.double_clicked() {
                            close = Some(true);
                        }
                    }
                });
            let cancel = if fr { "Annuler" } else { "Cancel" };
            if wpf::button(ui, at(o, [150.0, 300.0, 84.0, 22.0]), "OK", true, true).clicked() {
                close = Some(true);
            }
            if wpf::button(ui, at(o, [240.0, 300.0, 84.0, 22.0]), cancel, true, false).clicked() {
                close = Some(false);
            }
        });
        if shut {
            close = Some(false);
        }
        self.extra.symbol = match close {
            None => Some(pick),
            Some(ok) => {
                if ok && let Some((_, n)) = list.get(pick) {
                    self.insert_symbol(doc, *n);
                }
                None
            }
        };
    }

    /// LAY-02 v1.19 §2.11: Specify Calculation for *Défini par calcul*;
    /// OK sets the calculation (empty: none) of the field objects, one
    /// that does not compile reopens the dialog.
    fn entry_calc_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some((ids, c)) = self.extra.entry_calc.take() else {
            return;
        };
        let to = c.1;
        let mut open = Some(c);
        if let Some(text) = super::controls_ui::calc_dialog(ctx, doc, &mut open) {
            let tokens = if text.trim().is_empty() {
                Ok(None)
            } else {
                compile(doc, &text).map(Some)
            };
            match tokens {
                Ok(t) => self.each_field(&ids, "entry_calc", |x| x.entry_calc = t.clone()),
                Err(_) => open = Some((text, to, String::new())),
            }
        }
        if let Some(c) = open {
            self.extra.entry_calc = Some((ids, c));
        }
    }

    /// VIS-26: FileMaker's WPF dialog « Mise en forme conditionnelle
    /// pour “Nom” », 573 × 443 px; the condition and format controls
    /// apply to the selected condition, greyed without one.
    fn conditions_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some((id, mut rows, mut at)) = self.extra.cond.take() else {
            return;
        };
        let mut done = None;
        let mut error = None;
        let fr = crate::i18n::french();
        let name = self
            .object(id)
            .and_then(|o| o.field)
            .and_then(|(to, f, _)| {
                let t = doc.db.table_of(to as u32)?;
                t.fields
                    .iter()
                    .find(|x| x.id == f as u32)
                    .map(|x| x.name.clone())
            });
        let title = match (name, fr) {
            (Some(n), true) => format!("Mise en forme conditionnelle pour “{n}”"),
            (Some(n), false) => format!("Conditional Formatting for “{n}”"),
            (None, _) => tr("Conditional Formatting").to_string(),
        };
        let shut = wpf::dialog(
            ctx,
            "conditional_formatting",
            &title,
            [573.0, 443.0],
            |ui| {
                use wpf::{INK, at as r_at};
                let o = wpf::origin(ui);
                let (intro, shown) = if fr {
                    (
                        "La mise en forme conditionnelle permet de modifier dynamiquement la mise en forme d'un objet de modèle si une ou plusieurs conditions sont remplies. (La fonction Contenu permet de faire référence au contenu de cet objet de modèle dans un calcul.)",
                        "La mise en forme conditionnelle permet de modifier dynamiquement la mise en forme d'un objet de\nmodèle si une ou plusieurs conditions sont remplies. (La fonction Contenu permet de faire référence\nau contenu de cet objet de modèle dans un calcul.)",
                    )
                } else {
                    let s = "Conditional formatting changes the formatting of a layout object dynamically when one or more conditions are met. (Use the Self function to refer to this layout object's content in a calculation.)";
                    (s, s)
                };
                wpf::para_lines(ui, r_at(o, [16.0, 45.0, 530.0, 45.0]), intro, shown);
                // The list: two columns, a 20 px row per condition.
                let list = r_at(o, [16.0, 105.0, 540.0, 110.0]);
                wpf::list_box(ui, list, crate::chrome::rgb(0xC7E2F1));
                let cols = [(20.0, 300.0, tr("Condition")), (320.0, 400.0, tr("Format"))];
                {
                    let mut clip = ui.new_child(egui::UiBuilder::new().max_rect(list.shrink(1.0)));
                    clip.set_clip_rect(list.shrink(1.0));
                    for (x, w, t) in cols {
                        wpf::header_cell(
                            &clip,
                            r_at(o, [x, 107.0, w, 20.0]),
                            &format!("{} {t}", if fr { "colonne" } else { "column" }),
                        );
                        wpf::text(&clip, o, x + 2.0, 109.0, t, INK);
                    }
                    for (i, r) in rows.iter_mut().enumerate() {
                        let y = 127.0 + 20.0 * i as f32;
                        let rr = r_at(o, [18.0, y, 536.0, 20.0]);
                        let resp = wpf::row(&clip, rr, ("cond_row", i));
                        if i == at {
                            clip.painter()
                                .rect_filled(rr, 0.0, crate::chrome::rgb(0xDFF5FF));
                            clip.painter().rect_stroke(
                                rr,
                                0.0,
                                Stroke::new(1.0, crate::chrome::rgb(0x98DDFB)),
                                StrokeKind::Inside,
                            );
                        }
                        let text = match r.op {
                            op::FORMULA => format!("{} {}", tr("Formula is"), r.formula),
                            _ => {
                                let name = OPS.iter().find(|x| x.0 == r.op).map_or("", |x| tr(x.1));
                                format!("{name} {} {}", r.value1, r.value2)
                                    .trim_end()
                                    .to_string()
                            }
                        };
                        // LAY-05 v1.2: the row's checkbox turns it off
                        // without deleting it.
                        wpf::check_bare(
                            &clip,
                            r_at(o, [22.0, y + 3.0, 13.0, 13.0]),
                            tr("Condition on"),
                            &mut r.enabled,
                            true,
                        );
                        wpf::text_in(
                            &clip,
                            r_at(o, [40.0, y + 2.0, 278.0, 15.0]),
                            &text,
                            &text,
                            wpf::ROW_INK,
                        );
                        let mut fmt = Vec::new();
                        for (on, n) in [
                            (r.bold, "Bold"),
                            (r.italic, "Italic"),
                            (r.underline, "Underline"),
                            (r.strike, "Strikethrough"),
                        ] {
                            if on {
                                fmt.push(tr(n));
                            }
                        }
                        let fmt = fmt.join(", ");
                        if !fmt.is_empty() {
                            wpf::text_in(
                                &clip,
                                r_at(o, [322.0, y + 2.0, 230.0, 15.0]),
                                &fmt,
                                &fmt,
                                wpf::ROW_INK,
                            );
                        }
                        if resp.clicked() {
                            at = i;
                        }
                    }
                }
                let b = |x: f32, y: f32| r_at(o, [x, y, 75.0, 22.0]);
                if wpf::button(ui, b(397.0, 226.0), tr("Add"), true, false).clicked() {
                    rows.push(CondRow::new());
                    at = rows.len() - 1;
                }
                if wpf::button(ui, b(479.0, 226.0), tr("Delete"), !rows.is_empty(), false).clicked()
                    && !rows.is_empty()
                {
                    rows.remove(at.min(rows.len() - 1));
                    at = at.saturating_sub(1);
                }
                // The selected condition, else the defaults greyed.
                let on = at < rows.len();
                let mut none = CondRow {
                    op: op::BETWEEN,
                    color: None,
                    ..CondRow::new()
                };
                let r = rows.get_mut(at).unwrap_or(&mut none);
                let grey = crate::chrome::rgb(0x6D6D6D);
                let ink = if on { INK } else { grey };
                let line = Stroke::new(1.0, crate::chrome::rgb(0xA0A0A0));
                let p = ui.painter();
                let rule = |p: &egui::Painter, x: f32, y: f32| {
                    p.hline(
                        (r_at(o, [x, y, 554.0 - x, 1.0])).x_range(),
                        o.y + y + 0.5,
                        line,
                    );
                };
                wpf::text(ui, o, 16.0, 253.0, tr("Condition"), ink);
                rule(p, 76.0, 263.0);
                let value = if fr { "La valeur" } else { "Value is" };
                let formula = if fr { "La formule" } else { "Formula is" };
                let kinds = [
                    (false, value, r.op != op::FORMULA),
                    (true, formula, r.op == op::FORMULA),
                ];
                let kind = if r.op == op::FORMULA { formula } else { value };
                match wpf::combo(
                    ui,
                    r_at(o, [29.0, 277.0, 108.0, 21.0]),
                    "cond_kind",
                    kind,
                    on,
                    &kinds,
                ) {
                    Some(true) => r.op = op::FORMULA,
                    Some(false) if r.op == op::FORMULA => r.op = op::BETWEEN,
                    _ => {}
                }
                if r.op == op::FORMULA {
                    // ponytail: no « Définir... » button (Specify Calculation);
                    // the formula is typed in the box.
                    wpf::text_box(
                        ui,
                        r_at(o, [142.0, 277.0, 412.0, 22.0]),
                        &mut r.formula,
                        if fr { "Formule" } else { "Formula" },
                        on,
                    );
                } else {
                    // « La valeur est comprise entre »: the operator is the rest.
                    let op_name = |n: &'static str| {
                        let s = tr(n);
                        s.strip_prefix("La valeur ")
                            .or(s.strip_prefix("Value is "))
                            .unwrap_or(s)
                    };
                    let ops: Vec<(u64, &str, bool)> = OPS[1..]
                        .iter()
                        .map(|&(v, n)| (v, op_name(n), v == r.op))
                        .collect();
                    let cur = OPS
                        .iter()
                        .find(|x| x.0 == r.op)
                        .map_or("", |x| op_name(x.1));
                    if let Some(v) = wpf::combo(
                        ui,
                        r_at(o, [142.0, 277.0, 171.0, 21.0]),
                        "cond_op",
                        cur,
                        on,
                        &ops,
                    ) {
                        r.op = v;
                    }
                    let none = matches!(
                        r.op,
                        op::EMPTY | op::BEFORE_TODAY | op::TODAY | op::AFTER_TODAY
                    );
                    let two = matches!(r.op, op::BETWEEN | op::NOT_BETWEEN);
                    if !none {
                        let (first, second) = if fr {
                            ("Première valeur", "Deuxième valeur")
                        } else {
                            ("First value", "Second value")
                        };
                        let w = if two { 99.0 } else { 232.0 };
                        wpf::text_box(
                            ui,
                            r_at(o, [322.0, 276.0, w, 22.0]),
                            &mut r.value1,
                            first,
                            on,
                        );
                        if two {
                            wpf::text(ui, o, 430.0, 280.0, tr("and"), ink);
                            wpf::text_box(
                                ui,
                                r_at(o, [455.0, 276.0, 99.0, 22.0]),
                                &mut r.value2,
                                second,
                                on,
                            );
                        }
                    }
                }
                wpf::text(ui, o, 16.0, 309.0, tr("Format"), ink);
                rule(ui.painter(), 60.0, 320.0);
                for (x, y, v, n) in [
                    (29.0, 345.0, &mut r.bold, "Bold"),
                    (119.0, 345.0, &mut r.underline, "Underline"),
                    (29.0, 368.0, &mut r.italic, "Italic"),
                    (119.0, 368.0, &mut r.strike, "Strikethrough"),
                ] {
                    wpf::check(ui, o, x, y, tr(n), v, on);
                }
                let colours = [
                    (
                        219.0,
                        345.0,
                        [343.0, 343.0],
                        "Couleur de texte :",
                        "Text color:",
                        &mut r.color,
                        Color32::RED,
                    ),
                    (
                        219.0,
                        368.0,
                        [343.0, 365.0],
                        "Couleur de fond :",
                        "Fill color:",
                        &mut r.fill,
                        Color32::YELLOW,
                    ),
                    (
                        401.0,
                        344.0,
                        [517.0, 343.0],
                        "Couleur d'icône :",
                        "Icon color:",
                        &mut r.icon,
                        Color32::RED,
                    ),
                ];
                for (x, y, [px, py], fr_n, en_n, c, default) in colours {
                    let label = if fr { fr_n } else { en_n };
                    let mut set = c.is_some();
                    let w = if px > 400.0 { 110.0 } else { 112.0 };
                    let h = if px > 400.0 { 16.0 } else { 15.0 };
                    if wpf::check_in(ui, r_at(o, [x, y, w, h]), label, true, &mut set, on).clicked()
                    {
                        *c = set.then_some(c.unwrap_or(default));
                    }
                    let name = format!(
                        "{} {}",
                        if fr { "sélecteur" } else { "picker" },
                        label.trim_end_matches([' ', ':'])
                    );
                    swatch(ui, r_at(o, [px, py, 37.0, 19.0]), &name, c, on && set);
                }
                wpf::button(
                    ui,
                    r_at(o, [29.0, 388.0, 196.0, 22.0]),
                    if fr {
                        "Plus d'options de mise en forme..."
                    } else {
                        "More Formatting..."
                    },
                    false,
                    false,
                );
                rule(ui.painter(), 16.0, 424.0);
                if wpf::button(ui, b(397.0, 437.0), "OK", true, false).clicked() {
                    done = Some(true);
                }
                if wpf::button(ui, b(479.0, 437.0), tr("Cancel"), true, false).clicked() {
                    done = Some(false);
                }
            },
        );
        if shut {
            done = Some(false);
        }
        match done {
            Some(true) => {
                let ty = field_type(doc, self.object(id));
                let built: Result<Vec<Condition>, String> =
                    rows.iter().map(|r| r.build(doc, ty)).collect();
                match built {
                    Ok(conds) => {
                        self.checkpoint();
                        if let Some(o) = self.object_mut(id) {
                            o.conditions = conds;
                        }
                    }
                    Err(e) => {
                        error = Some(e);
                        self.extra.cond = Some((id, rows, at));
                    }
                }
            }
            Some(false) => {}
            None => self.extra.cond = Some((id, rows, at)),
        }
        if let Some(e) = error {
            ctx.data_mut(|d| d.insert_temp(egui::Id::NULL.with("cond_error"), e));
        }
    }

    /// LAY-06 v1.10 §2.2.1, VIS-78: the floating « Ordre de tabulation »
    /// panel: the count, *Ajouter restant*, *Supprimer*, *Tout effacer*;
    /// OK keeps the order shown, 1…n, Annuler drops it.
    fn tab_order_dialog(&mut self, ctx: &egui::Context) {
        use crate::wpf::{self, at};
        let Some(mut t) = self.extra.tabs.take() else {
            return;
        };
        let mut done = None;
        let mut add = None;
        let mut remove = None;
        let n = t.nums.len();
        let all = self
            .layout
            .objects
            .iter()
            .filter(|o| tab_kind(o.kind))
            .count()
            .max(n);
        let count = if crate::i18n::french() {
            format!("Ordre de tabulation : {n} sur {all} éléments")
        } else {
            format!("Tab order: {n} of {all} items")
        };
        let shut = wpf::modeless_dialog(ctx, "tab_order", tr("Tab Order"), [340.0, 126.0], |ui| {
            let o = wpf::origin(ui);
            wpf::text_in(
                ui,
                at(o, [11.0, 42.0, 306.0, 15.0]),
                &count,
                &count,
                wpf::INK,
            );
            for (y, label, key, names, pick, go) in [
                (
                    65.0,
                    "Add remaining:",
                    "tab_add",
                    &ADD_CHOICES[..],
                    &mut t.add,
                    &mut add,
                ),
                (
                    91.0,
                    "Remove:",
                    "tab_remove",
                    &REMOVE_CHOICES[..],
                    &mut t.remove,
                    &mut remove,
                ),
            ] {
                let caption = tr(label);
                wpf::ink(ui, o, 11.0, y + 4.0, caption, wpf::INK);
                let r = at(o, [101.0, y + 1.0, 157.0, 21.0]);
                crate::chrome::region(ui, r, caption);
                let items: Vec<_> = names
                    .iter()
                    .enumerate()
                    .map(|(i, (_, n))| (i, tr(n), i == *pick))
                    .collect();
                if let Some(i) = wpf::combo(ui, r, key, tr(names[*pick].1), true, &items) {
                    *pick = i;
                }
                let b = if y < 80.0 { "Add" } else { "Remove" };
                if wpf::button(ui, at(o, [261.0, y, 75.0, 22.0]), tr(b), true, false).clicked() {
                    *go = Some(names[*pick].0);
                }
            }
            if wpf::button(
                ui,
                at(o, [11.0, 123.0, 96.0, 22.0]),
                tr("Clear All"),
                true,
                false,
            )
            .clicked()
            {
                t.nums.clear();
                t.sel = None;
            }
            if wpf::button(ui, at(o, [181.0, 123.0, 75.0, 22.0]), tr("OK"), true, true).clicked() {
                done = Some(true);
            }
            if wpf::button(
                ui,
                at(o, [261.0, 123.0, 75.0, 22.0]),
                tr("Cancel"),
                true,
                false,
            )
            .clicked()
            {
                done = Some(false);
            }
        });
        // Escape is Annuler (VIS-78 §2).
        if shut || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            done = Some(false);
        }
        if let Some(kinds) = add {
            t.commit();
            let mut free: Vec<(f64, f64, u64)> = self
                .layout
                .objects
                .iter()
                .filter(|o| kinds.contains(&o.kind) && !t.nums.contains_key(&o.id))
                .map(|o| {
                    let b = self.layout.absolute(o);
                    (b.top, b.left, o.id)
                })
                .collect();
            // Reading order: top to bottom, left to right on a row.
            free.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
            for (_, _, id) in free {
                let n = t.next();
                t.nums.insert(id, n);
            }
        }
        if let Some(kinds) = remove {
            t.commit();
            let layout = &self.layout;
            t.nums.retain(|id, _| {
                layout
                    .objects
                    .iter()
                    .find(|o| o.id == *id)
                    .is_none_or(|o| !kinds.contains(&o.kind))
            });
            t.sel = t.sel.filter(|s| t.nums.contains_key(&s.0));
        }
        match done {
            Some(true) => {
                t.commit();
                let order = t.order();
                if order != self.layout.tab_order {
                    self.checkpoint();
                    self.layout.tab_order = order;
                }
            }
            Some(false) => {}
            None => self.extra.tabs = Some(t),
        }
    }

    /// Format › Set Script Triggers… (SCR-04 §2.1, §2.4): the object's
    /// events, each with a script, its modes and a parameter, edited as in
    /// Layout Setup's Script Triggers tab.
    fn triggers_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        use crate::layout_setup::{self, triggers_editor};
        use fmp12::triggers::event as ev;
        let Some((id, mut ts, mut event, mut params)) = self.extra.trig.take() else {
            return;
        };
        let Some(kind) = self.object(id).map(|o| o.kind) else {
            return;
        };
        let scripts = self.extra.scripts.clone();
        let mut done = None;
        egui::Window::new(layout_setup::t("Set Script Triggers"))
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.set_width(420.0);
                let events = object_events(kind);
                triggers_editor(
                    ui,
                    doc,
                    &scripts,
                    &mut ts,
                    events,
                    &mut event,
                    &mut params,
                    "object",
                );
                // §2.4: a False result cancels these events.
                if matches!(
                    event,
                    ev::OBJECT_KEYSTROKE | ev::OBJECT_VALIDATE | ev::OBJECT_SAVE | ev::OBJECT_EXIT
                ) {
                    ui.label(layout_setup::t(CANCEL_NOTE));
                }
                ui.horizontal(|ui| {
                    if ui.button(tr("OK")).clicked() {
                        done = Some(true);
                    }
                    if ui.button(tr("Cancel")).clicked() {
                        done = Some(false);
                    }
                });
            });
        match done {
            Some(true) => self.set_triggers(id, ts),
            Some(false) => {}
            None => self.extra.trig = Some((id, ts, event, params)),
        }
    }

    fn web_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some((rect, edit, mut url)) = self.extra.web.take() else {
            return;
        };
        let mut done = None;
        let compiled = compile(doc, &url);
        // VIS-79: FileMaker's Win32 dialog, 518 × 544 px in Segoe UI 11 px.
        // BaseCraft offers no site templates (Claris's): the list holds
        // the custom address only. The options are set in Inspector ›
        // Data: shown here, greyed.
        let flags = edit
            .and_then(|id| self.object(id))
            .and_then(|o| o.external)
            .map_or(WEB_FLAGS, |e| e.1);
        let shut = crate::wpf::dialog(
            ctx,
            "web_setup",
            tr("Web Viewer Setup"),
            [518.0, 544.0],
            |ui| {
                use crate::wpf::{self, INK, ROW_INK, at};
                wpf::set_face(ui.ctx(), "Segoe UI", "Segoe UI", 11.0);
                let o = wpf::origin(ui);
                let intro = tr(
                    "Choose a website, then specify the values the website uses to display a web page. Use values from a constant, a field or a calculation. You can also choose a custom web address and build your own expression.",
                );
                wpf::para(ui, at(o, [12.0, 41.0, 503.0, 41.0]), intro);
                let choose = tr("Choose a Website");
                wpf::text_in(ui, at(o, [12.0, 99.0, 215.0, 13.0]), choose, choose, INK);
                let list = at(o, [12.0, 117.0, 203.0, 215.0]);
                crate::chrome::region(ui, list, tr("Website list"));
                wpf::list_box(ui, list, crate::chrome::rgb(0x828790));
                let row = at(o, [13.0, 118.0, 201.0, 18.0]);
                ui.painter()
                    .rect_filled(row, 0.0, crate::chrome::rgb(0xCCE8FF));
                let custom = tr("Custom Web Address");
                wpf::text_in(
                    ui,
                    at(o, [17.0, 120.0, 190.0, 14.0]),
                    custom,
                    custom,
                    ROW_INK,
                );
                let addr = tr("Web Address");
                wpf::text_in(ui, at(o, [12.0, 348.0, 368.0, 13.0]), addr, addr, INK);
                wpf::text_box(ui, at(o, [12.0, 364.0, 408.0, 52.0]), &mut url, addr, true);
                // 🔸 Specify Calculation from here: the box takes the text.
                wpf::button(
                    ui,
                    at(o, [432.0, 364.0, 77.0, 23.0]),
                    tr("Specify..."),
                    false,
                    false,
                );
                if let Err(e) = &compiled {
                    wpf::text_in(
                        ui,
                        at(o, [232.0, 348.0, 276.0, 13.0]),
                        e,
                        e,
                        crate::chrome::rgb(0xBE2828),
                    );
                }
                let order = [0, 2, 3, 4, 5, 1];
                for (row, i) in order.into_iter().enumerate() {
                    let (bit, name) = WEB_OPTIONS[i];
                    let mut on = (flags & bit != 0) != (bit == ly::web::NO_ENCODE_URL);
                    let w = [300.0, 225.0, 218.0, 197.0, 197.0, 300.0][row];
                    let r = at(o, [16.0, 424.0 + 18.0 * row as f32, w, 16.0]);
                    wpf::check_in(ui, r, tr(name), true, &mut on, false);
                }
                if wpf::button(
                    ui,
                    at(o, [351.0, 541.0, 75.0, 23.0]),
                    tr("OK"),
                    compiled.is_ok(),
                    true,
                )
                .clicked()
                {
                    done = Some(true);
                }
                if wpf::button(
                    ui,
                    at(o, [432.0, 541.0, 75.0, 23.0]),
                    tr("Cancel"),
                    true,
                    false,
                )
                .clicked()
                {
                    done = Some(false);
                }
                // FileMaker's link to Claris's help: no target here.
                let more = tr("Learn more...");
                wpf::text_in(
                    ui,
                    at(o, [16.0, 548.0, 225.0, 20.0]),
                    more,
                    more,
                    wpf::INK_OFF,
                );
                wpf::plain_face(ui.ctx());
            },
        );
        if shut {
            done = Some(false);
        }
        match (done, compiled) {
            (Some(true), Ok(tokens)) => match edit {
                Some(id) => {
                    self.checkpoint();
                    if let Some(o) = self.object_mut(id) {
                        o.url = Some(tokens);
                    }
                }
                None => self.insert_web_viewer(rect, tokens),
            },
            (Some(_), _) => {}
            (None, _) => self.extra.web = Some((rect, edit, url)),
        }
    }
}

/// Number, date, time and graphic formats of a field object (LAY-03 §2.8).
fn format_editor(ui: &mut egui::Ui, doc: &Doc, f: &mut Format) {
    let loc = &doc.db.locale;
    let leads = |i: usize| tr(PADS[i]).to_string();
    egui::CollapsingHeader::new(tr("Number"))
        .default_open(true)
        .show(ui, |ui| {
            let n = &mut f.fmt.number;
            pick(
                ui,
                ("num_kind", tr("Number")),
                &NUMBER_STYLES,
                &mut n.style,
                |i| tr(NUMBER_FORMATS[i]).to_string(),
            );
            match n.style {
                NumberStyle::Decimal | NumberStyle::Currency | NumberStyle::Percent => {
                    ui.horizontal(|ui| {
                        let mut on = n.decimals.is_some();
                        let mut d = n.decimals.unwrap_or(2);
                        ui.checkbox(&mut on, tr("Fixed number of decimal digits"));
                        crate::chrome::named(
                            ui.add(egui::DragValue::new(&mut d).range(0..=15)),
                            tr("Decimal places"),
                        );
                        n.decimals = on.then_some(d);
                    });
                    ui.checkbox(&mut n.thousands, tr("Use thousands separator"));
                    ui.checkbox(&mut n.system_separators, tr("Use system separators"));
                    ui.horizontal(|ui| {
                        ui.label(tr("Decimal"));
                        char_edit(ui, tr("Decimal"), &mut n.decimal_sep);
                        ui.label(tr("Thousands"));
                        char_edit(ui, tr("Thousands"), &mut n.thousands_sep);
                    });
                    if n.style == NumberStyle::Currency {
                        ui.horizontal(|ui| {
                            ui.label(tr("Currency symbol"));
                            crate::chrome::named(
                                ui.add(
                                    egui::TextEdit::singleline(&mut n.symbol).desired_width(40.0),
                                ),
                                tr("Currency symbol"),
                            );
                            let mut lead = n.notation == Notation::SignSymbol;
                            if ui.checkbox(&mut lead, tr("Leading")).changed() {
                                n.notation = if lead {
                                    Notation::SignSymbol
                                } else {
                                    Notation::After
                                };
                            }
                        });
                    }
                    ui.horizontal(|ui| {
                        ui.label(tr("Negative"));
                        pick(
                            ui,
                            ("num_neg", tr("Negative")),
                            &NEGATIVES,
                            &mut n.negative,
                            |i| NEGATIVE_NAMES[i].into(),
                        );
                    });
                    ui.checkbox(&mut n.negative_color, tr("Negative in red"));
                    ui.checkbox(&mut n.hide_zero, tr("Hide zero"));
                }
                NumberStyle::Boolean => {
                    ui.horizontal(|ui| {
                        ui.label(tr("Non-zero"));
                        crate::chrome::named(
                            ui.add(
                                egui::TextEdit::singleline(&mut n.true_label).desired_width(60.0),
                            ),
                            tr("Non-zero"),
                        );
                        ui.label(tr("Zero"));
                        crate::chrome::named(
                            ui.add(
                                egui::TextEdit::singleline(&mut n.false_label).desired_width(60.0),
                            ),
                            tr("Zero"),
                        );
                    });
                }
                _ => {}
            }
        });
    ui.collapsing(tr("Date"), |ui| {
        let sample = calc::Value::Date(calc::value::day_number(2026, 3, 7));
        let show = |f: &Format| {
            print::format::apply(f, &sample, loc)
                .map_or_else(|| tr("As entered").to_string(), |x| x.0)
        };
        let names: Vec<String> = DATE_FORMATS
            .iter()
            .map(|v| {
                let mut g = f.clone();
                g.fmt.date = *v;
                if *v == DateFormat::Custom {
                    tr("Custom").to_string()
                } else {
                    show(&g)
                }
            })
            .collect();
        pick(
            ui,
            ("date_fmt", tr("Date")),
            &DATE_FORMATS,
            &mut f.fmt.date,
            |i| names[i].clone(),
        );
        let fmt = f.fmt.date;
        let d = &mut f.fmt.date_opts;
        use DateFormat::{Custom, Short2, Short4};
        if matches!(fmt, Custom | Short2 | Short4) {
            for (label, v, salt) in [
                ("Day", &mut d.day_lead, "ds"),
                ("Month", &mut d.month_lead, "ms"),
            ] {
                ui.horizontal(|ui| {
                    ui.label(tr(label));
                    pick(ui, (salt, tr(label)), &LEADS, v, leads);
                });
            }
        }
        if matches!(fmt, Short2 | Short4) {
            ui.horizontal(|ui| {
                ui.label(tr("Separator"));
                char_edit(ui, tr("Separator"), &mut d.separator);
            });
        }
        if fmt == Custom {
            ui.horizontal(|ui| {
                let r =
                    ui.add(egui::TextEdit::singleline(&mut d.separators[0]).desired_width(24.0));
                crate::chrome::named(r, super::panes::t("Date separator"));
                for k in 0..4 {
                    let mut e = d.elements[k].min(10) as usize;
                    let r = egui::ComboBox::from_id_salt(("date_el", k))
                        .width(90.0)
                        .selected_text(tr(DATE_ELEMENTS[e]))
                        .show_ui(ui, |ui| {
                            for (i, n) in DATE_ELEMENTS.iter().enumerate() {
                                ui.selectable_value(&mut e, i, tr(n));
                            }
                        });
                    crate::chrome::named(r.response, super::panes::t("Date element"));
                    if e != d.elements[k].min(10) as usize {
                        d.elements[k] = e as u8;
                    }
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut d.separators[k + 1]).desired_width(24.0),
                    );
                    crate::chrome::named(r, super::panes::t("Date separator"));
                }
            });
            ui.weak(show(f));
        }
    });
    ui.collapsing(tr("Time"), |ui| {
        let t = &mut f.fmt.time;
        let mut custom = t.style != TimeStyle::AsEntered;
        ui.horizontal(|ui| {
            ui.radio_value(&mut custom, false, tr("As entered"));
            ui.radio_value(&mut custom, true, tr("Custom"));
        });
        if !custom {
            t.style = TimeStyle::AsEntered;
            return;
        }
        if t.style == TimeStyle::AsEntered {
            t.style = TimeStyle::Hms;
        }
        let bits = TIME_PARTS
            .iter()
            .find(|p| p.0 == t.style)
            .map_or(0, |p| p.1);
        let mut b = bits;
        ui.horizontal(|ui| {
            for (bit, n) in [(1, "Hours"), (2, "Minutes"), (4, "Seconds")] {
                let mut on = b & bit != 0;
                if ui.checkbox(&mut on, tr(n)).changed() {
                    b ^= bit;
                }
            }
            let mut h24 = !t.twelve_hour;
            ui.checkbox(&mut h24, tr("24-hour"));
            t.twelve_hour = !h24;
        });
        if b != bits {
            let b = if b == 5 {
                7
            } else if b == 0 {
                3
            } else {
                b
            };
            t.style = TIME_PARTS
                .iter()
                .find(|p| p.1 == b)
                .map_or(t.style, |p| p.0);
        }
        ui.horizontal(|ui| {
            ui.label(tr("Separator"));
            char_edit(ui, tr("Separator"), &mut t.separator);
            ui.label("AM");
            crate::chrome::named(
                ui.add(egui::TextEdit::singleline(&mut t.am).desired_width(40.0)),
                "AM",
            );
            ui.label("PM");
            crate::chrome::named(
                ui.add(egui::TextEdit::singleline(&mut t.pm).desired_width(40.0)),
                "PM",
            );
        });
        for (label, v, salt) in [
            ("Hours", &mut t.hour_lead, "hs"),
            ("Minutes and seconds", &mut t.minsec_lead, "mss"),
        ] {
            ui.horizontal(|ui| {
                ui.label(tr(label));
                pick(ui, (salt, tr(label)), &LEADS, v, leads);
            });
        }
    });
    if let Some(g) = f.graphic.as_mut() {
        ui.horizontal(|ui| {
            // ponytail: the graphic format values are kept and edited as
            // FileMaker's numbers; their scaling meaning is not decoded.
            ui.label(tr("Graphic format"));
            crate::chrome::named(
                ui.add(egui::DragValue::new(g).range(0..=7)),
                tr("Graphic format"),
            );
        });
    }
}

/// Layout-mode drawing of the objects of this module; `false` for others.
#[allow(clippy::too_many_arguments)]
pub(super) fn paint(
    painter: &egui::Painter,
    doc: &Doc,
    pictures: &crate::svg::Pictures<'_>,
    l: &Layout,
    o: &LayoutObject,
    lk: &Look,
    r: Rect,
    table: u32,
    to: u32,
) -> bool {
    let thin = Stroke::new(0.5, Color32::from_gray(150));
    let label = |o: &LayoutObject| match &o.label {
        Some(t) => doc.db.eval_tokens(t, table, to, None).to_text(),
        None => o.text.clone().unwrap_or_default(),
    };
    match o.kind {
        kind::POPOVER_BUTTON => {
            lk.paint_box(painter, r);
            painter.rect_stroke(r, 4.0, thin, StrokeKind::Inside);
            let ctx = painter.ctx().clone();
            crate::svg::paint_button(&ctx, painter, lk, o, pictures, r, 1.0, &label(o));
        }
        kind::POPOVER => {
            lk.paint_box(painter, r);
            let dash = egui::Shape::dashed_line(
                &[
                    r.left_top(),
                    r.right_top(),
                    r.right_bottom(),
                    r.left_bottom(),
                    r.left_top(),
                ],
                Stroke::new(1.0, Color32::from_gray(120)),
                5.0,
                3.0,
            );
            painter.extend(dash);
            let title = label(o);
            if !title.is_empty() {
                let bar = Rect::from_min_size(r.min, Vec2::new(r.width(), 22.0));
                painter.rect_filled(bar, 0.0, Color32::from_gray(236));
                painter.text(
                    bar.center(),
                    egui::Align2::CENTER_CENTER,
                    title,
                    lk.font(),
                    lk.color,
                );
            }
        }
        kind::SLIDE_CONTROL => {
            lk.paint_box(painter, r);
            painter.rect_stroke(r, 0.0, thin, StrokeKind::Inside);
            let n = l.objects.iter().filter(|x| x.parent == Some(o.id)).count();
            if o.flags & ly::slide::NO_DOTS == 0 {
                crate::objects::dots(painter, lk, r, n, 0);
            }
        }
        kind::BUTTON_BAR => {
            lk.paint_box(painter, r);
            painter.rect_stroke(r, 0.0, thin, StrokeKind::Inside);
        }
        kind::EXTERNAL if o.external.is_some_and(|e| e.0 == ly::WEB_VIEWER) => {
            painter.rect_filled(r, 0.0, Color32::from_gray(246));
            painter.rect_stroke(r, 0.0, thin, StrokeKind::Inside);
            let url = o
                .url
                .as_ref()
                .map(|t| calc_shown(doc, t))
                .unwrap_or_default();
            // The address stays inside the box, as in Browse mode.
            painter.with_clip_rect(r.shrink(4.0)).text(
                r.center(),
                egui::Align2::CENTER_CENTER,
                format!("{}\n{url}", tr("Web Viewer")),
                egui::FontId::proportional(11.0),
                Color32::from_gray(90),
            );
        }
        kind::EXTERNAL => {
            let Some(c) = o.chart.as_deref() else {
                return false;
            };
            lk.paint_box(painter, r);
            crate::chart::draw_sample(painter, doc, c, to, r);
        }
        _ => return false,
    }
    true
}

/// A colour picker's swatch with its ▾ (VIS-26: 37 × 19, grey when
/// off); a click opens egui's picker under it.
fn swatch(ui: &egui::Ui, r: Rect, name: &str, c: &mut Option<Color32>, enabled: bool) {
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let resp = ui.interact(r, ui.scope_id().with(("cf_swatch", name)), sense);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    let p = ui.painter();
    p.rect_filled(r, 0.0, crate::chrome::rgb(0xF4F4F4));
    let sq = Rect::from_min_size(r.min + Vec2::new(3.0, 3.0), Vec2::splat(13.0));
    let fill = match (*c, enabled) {
        (Some(c), true) => c,
        _ => crate::chrome::rgb(0xB5B5B5),
    };
    p.rect_filled(sq, 0.0, fill);
    let m = egui::pos2(r.right() - 10.0, r.center().y);
    let ink = crate::chrome::rgb(if enabled { 0x000000 } else { 0x7A7A7A });
    p.add(egui::Shape::convex_polygon(
        vec![
            m + Vec2::new(-3.0, -1.5),
            m + Vec2::new(3.0, -1.5),
            m + Vec2::new(0.0, 1.5),
        ],
        ink,
        Stroke::NONE,
    ));
    if let Some(col) = c.as_mut() {
        egui::Popup::menu(&resp).show(|ui| {
            egui::color_picker::color_picker_color32(ui, col, egui::color_picker::Alpha::Opaque);
        });
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::design::{LayoutOp, run_layout_op};

    fn b(t: f64, l: f64, bt: f64, r: f64) -> Bounds {
        Bounds {
            top: t,
            left: l,
            bottom: bt,
            right: r,
        }
    }

    fn field_id(d: &Doc, table: &str, name: &str) -> u32 {
        d.db.tables
            .iter()
            .find(|t| t.name == table)
            .and_then(|t| t.field_by_name(name))
            .map(|f| f.id)
            .unwrap()
    }

    fn last(ds: &Designer) -> u64 {
        *ds.sel.iter().max().unwrap_or(&0)
    }

    /// "Objects Demo", a new layout of the Assets template made through the
    /// designer's commands: formatted fields, conditional formats, a
    /// placeholder, a hide condition, a popover, a slide control, a button
    /// bar running a script step, a web viewer and a tab order. Two records.
    pub(crate) fn objects_demo() -> Option<Doc> {
        let mut d = super::super::tests::template("Assets")?;
        let list = d.layouts.iter().position(|l| l.name == "Asset List")?;
        let to = (d.layouts[list].table_occurrence & 0xFFF) as u32;
        let new = LayoutOp::New {
            name: "Objects Demo".into(),
            to,
        };
        let i = run_layout_op(&mut d, list, &new).ok()?;
        let mut ds = Designer::new(&d, i);
        let bi = ds
            .layout
            .parts
            .iter()
            .position(|p| p.kind == ly::part::BODY)?;
        super::super::resize_part(&mut ds.layout, bi, 660.0);
        let y = ds.layout.parts[bi].top + 10.0;
        let ids: BTreeMap<&str, u32> = [
            "Name",
            "Price",
            "Purchase Date",
            "CreationTimestamp",
            "Description",
            "Serial Number",
            "Vendor",
        ]
        .into_iter()
        .map(|n| (n, field_id(&d, "Assets", n)))
        .collect();
        let f = |n: &str| ids[n];
        // Name: placeholder; red bold when "Laptop"; yellow when no price.
        ds.insert_field(&d, b(y, 140.0, y + 44.0, 340.0), to, f("Name"), true);
        let name = last(&ds);
        let mut laptop = CondRow::new();
        laptop.value1 = "Laptop".into();
        laptop.bold = true;
        let mut no_price = CondRow::new();
        no_price.op = op::FORMULA;
        no_price.formula = "IsEmpty ( Assets::Price )".into();
        no_price.color = None;
        no_price.fill = Some(Color32::from_rgb(255, 240, 150));
        let conds = vec![
            laptop.build(&d, DataType::Text).ok()?,
            no_price.build(&d, DataType::Text).ok()?,
        ];
        let placeholder = compile(&d, "\"Asset name\"").ok()?;
        let tip = compile(&d, "\"The asset's name\"").ok()?;
        if let Some(o) = ds.object_mut(name) {
            o.placeholder = Some(placeholder);
            o.tooltip = Some(tip);
            o.conditions = conds;
        }
        // Price: currency, thousands, parentheses, red when negative.
        ds.insert_field(
            &d,
            b(y + 50.0, 140.0, y + 94.0, 340.0),
            to,
            f("Price"),
            true,
        );
        let price = last(&ds);
        let mut fmt = Format::new_default();
        let n = &mut fmt.fmt.number;
        n.style = NumberStyle::Currency;
        n.notation = Notation::SignSymbol;
        n.decimals = Some(2);
        n.thousands = true;
        n.negative_color = true;
        n.symbol = "$".into();
        n.negative = Negative::Parens;
        ds.object_mut(price)?.format = Some(fmt);
        // Purchase Date: "Saturday, March 7, 2026".
        ds.insert_field(
            &d,
            b(y + 100.0, 140.0, y + 144.0, 400.0),
            to,
            f("Purchase Date"),
            true,
        );
        let date = last(&ds);
        let mut df = Format::new_default();
        df.fmt.date = DateFormat::LongWeekday;
        ds.object_mut(date)?.format = Some(df);
        // Creation timestamp: "Mar 7, 2026 2:05 PM".
        let r = b(y + 150.0, 140.0, y + 194.0, 400.0);
        ds.insert_field(&d, r, to, f("CreationTimestamp"), true);
        let stamp = last(&ds);
        let mut tf = Format::new_default();
        tf.fmt.date = DateFormat::AbbrevMonth;
        tf.fmt.time.style = TimeStyle::Hm;
        tf.fmt.time.twelve_hour = true;
        tf.fmt.time.minsec_lead = Lead::Zero;
        ds.object_mut(stamp)?.format = Some(tf);
        // Description: hidden when the price is over 1,000; slides up.
        ds.insert_field(
            &d,
            b(y + 200.0, 140.0, y + 244.0, 400.0),
            to,
            f("Description"),
            true,
        );
        let desc = last(&ds);
        let hide = compile(&d, "Assets::Price > 1000").ok()?;
        if let Some(o) = ds.object_mut(desc) {
            o.hide = Some(hide);
            o.options |= ly::SLIDE_UP | ly::SLIDE_DIRECTLY_ABOVE | ly::RESIZE_PART;
        }
        // Popover button "Details" and, in its popover, the serial number.
        ds.insert_popover_button(b(y, 450.0, y + 44.0, 570.0));
        let pb = ds
            .layout
            .objects
            .iter()
            .find(|o| o.kind == kind::POPOVER_BUTTON)?
            .id;
        let pop = ds.object(pb)?.popover?;
        ds.object_mut(pb)?.text = Some("Details".into());
        if let Some(o) = ds.object_mut(pop) {
            o.label = Some(fmp12::save::text_literal_tokens("Asset details"));
            o.bounds = b(y + 54.0, 450.0, y + 194.0, 740.0);
        }
        ds.insert_field(
            &d,
            b(y + 100.0, 470.0, y + 144.0, 720.0),
            to,
            f("Serial Number"),
            false,
        );
        // Slide control: the vendor on the first panel, a text on the second.
        ds.insert_slide_control(b(y + 260.0, 20.0, y + 380.0, 330.0));
        ds.insert_field(
            &d,
            b(y + 280.0, 40.0, y + 324.0, 300.0),
            to,
            f("Vendor"),
            false,
        );
        let sc = ds
            .layout
            .objects
            .iter()
            .find(|o| o.kind == kind::SLIDE_CONTROL)?
            .id;
        let second = ds
            .layout
            .objects
            .iter()
            .filter(|o| o.parent == Some(sc))
            .map(|o| o.id)
            .nth(1)?;
        ds.add_child(
            second,
            LayoutObject {
                kind: kind::TEXT,
                bounds: b(20.0, 20.0, 44.0, 280.0),
                style_raw: new_style(70),
                text: Some("Second slide".into()),
                ..Default::default()
            },
        );
        // Button bar: the first segment goes to the Asset List layout.
        ds.insert_button_bar(b(y + 400.0, 20.0, y + 430.0, 380.0));
        let bar = ds
            .layout
            .objects
            .iter()
            .find(|o| o.kind == kind::BUTTON_BAR)?
            .id;
        let seg = ds
            .layout
            .objects
            .iter()
            .filter(|o| o.parent == Some(bar))
            .map(|o| o.id)
            .min()?;
        let list_id = d.layouts[list].id;
        let step = fmp12::scripts::targeted_step(fmp12::scripts::id::GO_TO_LAYOUT, list_id);
        if let Some(o) = ds.object_mut(seg) {
            o.button = Some(step);
            o.label = Some(fmp12::save::text_literal_tokens("Asset List"));
            o.text = Some("Asset List".into());
        }
        ds.object_mut(bar)?.selected = Some(seg);
        // Web viewer: an address computed from the name.
        let url = compile(&d, "\"https://example.com/?q=\" & Assets::Name").ok()?;
        ds.insert_web_viewer(b(y + 450.0, 20.0, y + 590.0, 520.0), url);
        // Tab order: name, price, date, the description, the timestamp.
        ds.layout.tab_order = vec![name, price, date, desc, stamp];
        ds.layout.width = ds.layout.width.max(760.0);
        ds.apply(&mut d);
        // Two records.
        let ti = d.db.tables.iter().position(|t| t.name == "Assets")?;
        let tid = d.db.tables[ti].id;
        let rows = [
            ("Laptop", "-1234.5", "3/7/2026"),
            ("Desk", "300", "1/15/2025"),
        ];
        for (n, p, day) in rows {
            let r = d.db.new_record(tid)?;
            let v = &mut d.db.tables[ti].records[r].values;
            v.insert(f("Name"), n.into());
            v.insert(f("Price"), p.into());
            v.insert(f("Purchase Date"), day.into());
            v.insert(f("Description"), format!("About the {n}"));
        }
        Some(d)
    }

    pub(crate) fn written(d: &Doc) -> Vec<u8> {
        let b = d.db.save(&d.file).unwrap();
        let f = fmp12::File::from_bytes(b).unwrap();
        fmp12::save::save_layouts(&f, &d.db.layouts).unwrap()
    }

    /// Everything the demo set survives writing and reading back.
    #[test]
    fn objects_round_trip() {
        let Some(d) = objects_demo() else { return };
        let f = fmp12::File::from_bytes(written(&d)).unwrap();
        let back = ly::layouts(&f).unwrap();
        let l = back.iter().find(|l| l.name == "Objects Demo").unwrap();
        let mine =
            d.db.layouts
                .iter()
                .find(|x| x.name == "Objects Demo")
                .unwrap();
        let count = |k| l.objects.iter().filter(|o| o.kind == k).count();
        assert_eq!(count(kind::POPOVER_BUTTON), 1);
        assert_eq!(count(kind::POPOVER), 1);
        assert_eq!(count(kind::SLIDE_CONTROL), 1);
        assert_eq!(count(kind::SLIDE_PANEL), 3);
        assert_eq!(count(kind::BUTTON_BAR), 1);
        let one = |k| l.objects.iter().find(|o| o.kind == k).unwrap();
        let (pb, pop) = (one(kind::POPOVER_BUTTON), one(kind::POPOVER));
        assert_eq!((pb.popover, pop.popover), (Some(pop.id), Some(pb.id)));
        let web = l.objects.iter().find(|o| o.url.is_some()).unwrap();
        assert_eq!(web.external, Some((ly::WEB_VIEWER, WEB_FLAGS)));
        for o in &mine.objects {
            let x = l.objects.iter().find(|x| x.id == o.id).unwrap();
            // New fields without formats take their prototype's.
            if o.format.is_some() {
                assert_eq!(x.format, o.format, "formats of {}", o.id);
            }
            assert_eq!(x.conditions, o.conditions, "conditions of {}", o.id);
            assert_eq!(x.hide, o.hide);
            assert_eq!(x.placeholder, o.placeholder);
            assert_eq!(x.tooltip, o.tooltip);
            assert_eq!(x.parent, o.parent, "parent of {}", o.id);
            assert_eq!(ly::effective_options(o), x.options, "options of {}", o.id);
        }
        assert_eq!(l.tab_order[..5], mine.tab_order[..]);
        assert!(one(kind::BUTTON_BAR).selected.is_some());
    }

    /// Button bar segments added, deleted and made active, web viewer
    /// options: written and read back.
    #[test]
    fn button_bar_and_web_viewer_edits() {
        let Some(mut d) = objects_demo() else { return };
        let i = d
            .layouts
            .iter()
            .position(|l| l.name == "Objects Demo")
            .unwrap();
        let mut ds = Designer::new(&d, i);
        let bar = ds
            .layout
            .objects
            .iter()
            .find(|o| o.kind == kind::BUTTON_BAR)
            .unwrap()
            .id;
        let segs = ds.segments(bar);
        assert_eq!(segs.len(), 3);
        ds.add_segment(bar);
        let segs = ds.segments(bar);
        assert_eq!(segs.len(), 4);
        // LAY-10 §2.3 edges over the bar (360 pt): round(1 + k × 358 / 4).
        let w: Vec<(f64, f64)> = segs
            .iter()
            .map(|id| {
                ds.object(*id)
                    .map_or((0.0, 0.0), |o| (o.bounds.left, o.bounds.right))
            })
            .collect();
        assert_eq!(
            w,
            [(1.0, 91.0), (91.0, 180.0), (180.0, 270.0), (270.0, 359.0)]
        );
        ds.object_mut(bar).unwrap().selected = Some(segs[1]);
        ds.delete_segment(bar, segs[1]);
        assert_eq!(ds.object(bar).unwrap().selected, Some(segs[0]));
        let new_seg = segs[3];
        ds.object_mut(new_seg).unwrap().label = Some(compile(&d, "Get ( LayoutName )").unwrap());
        ds.object_mut(bar).unwrap().selected = Some(new_seg);
        let web = ds
            .layout
            .objects
            .iter()
            .find(|o| o.url.is_some())
            .unwrap()
            .id;
        let e = ds.object_mut(web).unwrap().external.as_mut().unwrap();
        e.1 = (e.1 | ly::web::FIND_MODE) & !ly::web::STATUS;
        ds.apply(&mut d);
        let bytes = written(&d);
        // `BASECRAFT_BAR_DEMO=<out.fmp12>` keeps it for `fms_check.sh`.
        if let Some(p) = std::env::var_os("BASECRAFT_BAR_DEMO") {
            std::fs::write(p, &bytes).unwrap();
        }
        let f = fmp12::File::from_bytes(bytes).unwrap();
        let l = ly::layouts(&f)
            .unwrap()
            .into_iter()
            .find(|l| l.name == "Objects Demo")
            .unwrap();
        let back: Vec<&LayoutObject> = l.objects.iter().filter(|o| o.parent == Some(bar)).collect();
        assert_eq!(back.len(), 3);
        assert_eq!(
            l.objects.iter().find(|o| o.id == bar).unwrap().selected,
            Some(new_seg)
        );
        let s = back.iter().find(|o| o.id == new_seg).unwrap();
        assert_eq!(
            calc_text(&d, s.label.as_ref().unwrap()),
            "Get ( LayoutName )"
        );
        assert_eq!(
            l.objects.iter().find(|o| o.id == web).unwrap().external,
            Some((ly::WEB_VIEWER, 0x8007))
        );
    }

    /// Chart Setup on the charts fixture: title, series name, type and
    /// source written back; an empty series is refused.
    #[test]
    fn chart_setup_is_saved() {
        let p = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../fmp12/tests/fixtures/charts.fmp12"
        );
        let file = fmp12::File::open(p).unwrap();
        let db = engine::Database::load(&file).unwrap();
        let layouts = db.layouts.clone();
        let mut d = Doc {
            name: "charts".into(),
            db,
            layouts,
            file,
            path: None,
            triggers: Default::default(),
            related_cache: Default::default(),
            page_setup: Default::default(),
        };
        let i = d.layouts.iter().position(|l| l.id == 1).unwrap();
        let mut ds = Designer::new(&d, i);
        ds.open_chart_setup(2, &d);
        let mut e = ds.extra.chart.take().unwrap();
        assert_eq!(e.title, "\"Two series\"");
        assert_eq!(e.series.len(), 2);
        e.series[0].data.clear();
        assert!(e.build(&d).is_err());
        e = ChartEdit::read(&d, 2, ds.object(2).unwrap().chart.as_deref().unwrap());
        e.title = "\"Sales \" & Get ( FoundCount )".into();
        e.series[1].name = "\"Costs\"".into();
        e.x_title.clear();
        let s = e.settings().unwrap();
        s.set_kind(Kind::Area).unwrap();
        s.set_source(Source::CurrentRecord).unwrap();
        s.set_major_grid(true).unwrap();
        let c = e.build(&d).unwrap();
        ds.set_chart(2, c.clone());
        assert!(ds.changed());
        assert_eq!(ds.undo_steps().0, Some(Action::Format));
        ds.apply(&mut d);
        let out = fmp12::save::save_layouts(&d.file, &d.db.layouts).unwrap();
        let c2 = ch::read_chart(&out, 1, 2).unwrap();
        let text = |sub: u16| calc_text(&d, &c2.calc(sub).unwrap().source);
        assert_eq!(text(ch::TITLE), "\"Sales \" & Get ( FoundCount )");
        assert_eq!(text(ch::series_name(2)), "\"Costs\"");
        let s = c2.settings.as_ref().unwrap();
        assert_eq!(
            (s.kind(), s.source(), s.major_grid()),
            (Some(Kind::Area), Some(Source::CurrentRecord), Some(true))
        );
        assert!(c2.calc(ch::X_TITLE).is_none());
        let bytes = |c: &Chart| c.settings.as_ref().map(|s| s.bytes.clone());
        assert_eq!((&c2.calcs, bytes(&c2)), (&c.calcs, bytes(&c)));
    }

    /// Chart Setup adds series (five: the third's name, fourth's and
    /// fifth's values use slots 138, 139 and 141, which a hide condition and
    /// the settings record share as one-byte sub-nodes) and removes them;
    /// the record grows 75 bytes per series. `BASECRAFT_CHART_DEMO=<dir>`
    /// writes both files for FileMaker Server's consistency check.
    #[test]
    fn chart_series_added_and_removed() {
        let p = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../fmp12/tests/fixtures/charts.fmp12"
        );
        let file = fmp12::File::open(p).unwrap();
        let db = engine::Database::load(&file).unwrap();
        let layouts = db.layouts.clone();
        let mut d = Doc {
            name: "charts".into(),
            db,
            layouts,
            file,
            path: None,
            triggers: Default::default(),
            related_cache: Default::default(),
            page_setup: Default::default(),
        };
        let i = d.layouts.iter().position(|l| l.id == 1).unwrap();
        let save = |d: &mut Doc, ds: &mut Designer| {
            ds.apply(d);
            let out = fmp12::save::save_layouts(&d.file, &d.db.layouts).unwrap();
            fmp12::File::from_bytes(out).unwrap()
        };
        let mut ds = Designer::new(&d, i);
        ds.open_chart_setup(2, &d);
        let mut e = ds.extra.chart.take().unwrap();
        for k in 3..=5 {
            e.series.push(SeriesEdit {
                data: format!("{k}"),
                name: format!("\"S{k}\""),
                ..SeriesEdit::default()
            });
        }
        ds.set_chart(2, e.build(&d).unwrap());
        let hide = compile(&d, "Get ( FoundCount ) = 0").unwrap();
        ds.object_mut(2).unwrap().hide = Some(hide.clone());
        let f = save(&mut d, &mut ds);
        let c = ch::read_chart(f.bytes(), 1, 2).unwrap();
        let text = |sub: u16| calc_text(&d, &c.calc(sub).unwrap().source);
        let names: Vec<String> = (3..=5).map(|k| text(ch::series_name(k))).collect();
        assert_eq!(names, ["\"S3\"", "\"S4\"", "\"S5\""]);
        assert_eq!(text(ch::y_data(5)), "5");
        assert!(c.calc(ch::y_data(6)).is_none());
        let len = c.settings.as_ref().unwrap().bytes.len();
        assert_eq!(len, 1185 + 3 * 75);
        // The block stays in `.[8B].[00 0A]`; the fourth series' value is
        // nested in `.[00 0B].[05]`, nothing directly under `.[00 0B]`
        // (CHT-01 v1.1 §2.3).
        let es = fmp12::write::entries(&f).unwrap();
        let under = |a: &[u8], b: &[u8]| {
            es.iter()
                .any(|x| x.path.len() == 7 && x.path[5] == a && x.path[6] == b && x.item[0] != 0x80)
        };
        assert!(under(&[0x8B], &[0, 0x0A]));
        let direct = es
            .iter()
            .any(|x| x.path.len() == 6 && x.path[5] == [0, 0x0B] && x.item[0] != 0x80);
        assert!(!direct && under(&[0, 0x0B], &[0x05]));
        assert!(!under(&[0, 0x0B], &[0, 0x0A]));
        let back = fmp12::layouts::layouts(&f).unwrap();
        let o = back[i].objects.iter().find(|o| o.id == 2).unwrap();
        assert_eq!(o.hide.as_ref(), Some(&hide));
        assert!(o.conditions.is_empty());
        if let Some(dir) = std::env::var_os("BASECRAFT_CHART_DEMO") {
            std::fs::write(std::path::Path::new(&dir).join("chart5.fmp12"), f.bytes()).unwrap();
        }
        // Down to one series.
        d.file = f;
        let mut ds = Designer::new(&d, i);
        ds.open_chart_setup(2, &d);
        let mut e = ds.extra.chart.take().unwrap();
        e.series.truncate(1);
        ds.set_chart(2, e.build(&d).unwrap());
        let f = save(&mut d, &mut ds);
        let c = ch::read_chart(f.bytes(), 1, 2).unwrap();
        let len = c.settings.as_ref().unwrap().bytes.len();
        assert_eq!((c.calc(ch::y_data(2)).is_none(), len), (true, 1110));
        let back = fmp12::layouts::layouts(&f).unwrap();
        let o = back[i].objects.iter().find(|o| o.id == 2).unwrap();
        assert_eq!(o.hide.as_ref(), Some(&hide));
        if let Some(dir) = std::env::var_os("BASECRAFT_CHART_DEMO") {
            std::fs::write(std::path::Path::new(&dir).join("chart1.fmp12"), f.bytes()).unwrap();
        }
    }

    /// `BASECRAFT_OBJECTS_DEMO=<out.fmp12>`: writes the demo for
    /// `tools/oracle/layout_check.ps1`.
    #[test]
    fn objects_demo_file() {
        let Some(out) = std::env::var_os("BASECRAFT_OBJECTS_DEMO") else {
            return;
        };
        let Some(d) = objects_demo() else { return };
        std::fs::write(out, written(&d)).unwrap();
    }

    /// `BASECRAFT_WEB_DEMO=<out.fmp12>`: a blank file whose layout has a
    /// Note field and a web viewer "web" showing a `data:` page with a
    /// button calling `FileMaker.PerformScript ( "Mark" )`, which sets
    /// Note (the web viewers' smoke test).
    #[test]
    fn web_demo_file() {
        use fmp12::scripts::{Calc, FieldRef, Script, Step, StepParams, id};
        let Some(out) = std::env::var_os("BASECRAFT_WEB_DEMO") else {
            return;
        };
        let file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("Web").unwrap()).unwrap();
        let mut ed = fmp12::schema_edit::Editor::open(&file).unwrap();
        let t = ed.table_id("Web").unwrap();
        let spec = fmp12::schema_edit::FieldSpec::new("Note", fmp12::schema::DataType::Text);
        let note = ed.add_field(t, &spec).unwrap();
        let mut app = crate::App::default();
        app.open("Web".into(), ed.finish().unwrap());
        let mut d = app.doc.take().unwrap();
        let to = (d.layouts[0].table_occurrence & 0xFFF) as u32;
        let mut ds = Designer::new(&d, 0);
        ds.insert_field(&d, b(20.0, 120.0, 44.0, 420.0), to, note, true);
        let page = "data:text/html,<body style=background:lightblue><h3>Web page</h3>\
                    <button id=b onclick=FileMaker.PerformScript('Mark','from-the-page')>Run Mark</button></body>";
        let url = compile(&d, &format!("\"{page}\"")).unwrap();
        ds.insert_web_viewer(b(60.0, 20.0, 260.0, 420.0), url);
        let web = last(&ds);
        let o = ds.object_mut(web).unwrap();
        o.name = "web".into();
        o.external = Some((ly::WEB_VIEWER, WEB_FLAGS | ly::web::JAVASCRIPT));
        ds.apply(&mut d);
        d.db.new_record(t).unwrap();
        let mut set = Step::new(id::SET_FIELD);
        set.params = StepParams::SetField {
            field: Some(FieldRef {
                to,
                field: note,
                repetition: 1,
            }),
            value: Some(Calc(compile(&d, "Get ( ScriptParameter )").unwrap())),
            repetition: None,
        };
        let script = Script {
            id: 1,
            name: "Mark".into(),
            options: 0,
            steps: vec![set],
        };
        let f = fmp12::File::from_bytes(written(&d)).unwrap();
        let bytes = fmp12::scripts_save::save_scripts(&f, &[script]).unwrap();
        std::fs::write(out, bytes).unwrap();
    }

    /// The app on the Objects Demo layout of the demo file, as written.
    fn demo_app() -> Option<crate::App> {
        let d = objects_demo()?;
        let mut app = crate::App::default();
        app.open("Assets".into(), written(&d));
        let doc = app.doc.as_mut()?;
        doc.path = None;
        app.layout = doc.layouts.iter().position(|l| l.name == "Objects Demo")?;
        Some(app)
    }

    fn demo_layout(app: &crate::App) -> Layout {
        app.doc.as_ref().unwrap().layouts[app.layout].clone()
    }

    /// Browse mode: formats, conditional formats, the popover opened, the
    /// second slide, the web viewer's confirmation, Tab following the tab
    /// order. `BASECRAFT_SHOTS=<dir>` saves the screens.
    #[test]
    fn objects_in_browse_mode() {
        use egui_kittest::kittest::Queryable;
        let Some(app) = demo_app() else { return };
        let l = demo_layout(&app);
        let mut h = crate::ui_tests::harness_for(app);
        h.run_steps(4);
        crate::ui_tests::shot(&mut h, "l7_01_browse");
        // The popover opens with its button.
        let pop = l
            .objects
            .iter()
            .find(|o| o.kind == kind::POPOVER)
            .unwrap()
            .id;
        h.state_mut().objs.popover = Some(pop);
        h.run_steps(2);
        crate::ui_tests::shot(&mut h, "l7_02_popover");
        h.state_mut().objs.popover = None;
        // The second slide.
        let sc = l
            .objects
            .iter()
            .find(|o| o.kind == kind::SLIDE_CONTROL)
            .unwrap();
        let second = l
            .objects
            .iter()
            .filter(|o| o.parent == Some(sc.id))
            .map(|o| o.id)
            .nth(1)
            .unwrap();
        h.state_mut().tabs.insert(sc.id, second);
        h.run_steps(2);
        crate::ui_tests::shot(&mut h, "l7_03_slide");
        // Tab goes from the name to the price (the tab order).
        let (name, price) = (l.tab_order[0], l.tab_order[1]);
        h.state_mut().objs.focus = Some(name);
        h.key_press(egui::Key::Tab);
        h.run_steps(3);
        assert_eq!(h.state().objs.focus, Some(price));
        h.key_press_modifiers(egui::Modifiers::SHIFT, egui::Key::Tab);
        h.run_steps(3);
        assert_eq!(h.state().objs.focus, Some(name));
        crate::ui_tests::shot(&mut h, "l7_04_tab");
        // "Open in Browser…" asks first; Cancel leaves the page closed.
        h.get_by_label(tr("Open in Browser…")).click();
        h.run_steps(4);
        assert!(
            h.state()
                .objs
                .open_url
                .as_deref()
                .is_some_and(|u| u.starts_with("https://example.com/?q="))
        );
        crate::ui_tests::shot(&mut h, "l7_05_url");
        h.get_by_label(tr("Cancel")).click();
        h.run_steps(2);
        assert!(h.state().objs.open_url.is_none());
    }

    /// Layout mode: the objects drawn, the Data tab's formats, the
    /// Conditional Formatting dialog and Set Tab Order.
    #[test]
    fn objects_in_layout_mode() {
        use egui_kittest::kittest::Queryable;
        let Some(mut app) = demo_app() else { return };
        let l = demo_layout(&app);
        app.enter_layout();
        let price = l.tab_order[1];
        let name = l.tab_order[0];
        let mut h = crate::ui_tests::harness_for(app);
        h.run_steps(3);
        crate::ui_tests::shot(&mut h, "l7_10_layout");
        if let Some(ds) = h.state_mut().designer.as_mut() {
            ds.select([price]);
            ds.tab = super::super::Tab::Data;
        }
        h.run_steps(3);
        crate::ui_tests::shot(&mut h, "l7_11_data_formats");
        if let Some(ds) = h.state_mut().designer.as_mut() {
            ds.select([name]);
        }
        h.get_by_label(tr("Format")).click();
        h.run_steps(2);
        h.get_by_label(tr("Conditional Formatting…")).click();
        h.run_steps(3);
        assert!(
            h.state().designer.as_ref().is_some_and(|d| d
                .extra
                .cond
                .as_ref()
                .is_some_and(|c| c.1.len() == 2))
        );
        crate::ui_tests::shot(&mut h, "l7_12_conditions");
        h.get_by_label(tr("Cancel")).click();
        h.run_steps(2);
        // Layouts › Set Tab Order… (APP-01 annex C).
        h.get_by_label(tr("Layouts")).click();
        h.run_steps(2);
        h.get_by_label(tr("Set Tab Order…")).click();
        h.run_steps(3);
        crate::ui_tests::shot(&mut h, "l7_13_tab_order");
        // The price's arrow renumbered 1 and OK changes the layout's
        // tab order (LAY-06 v1.10 §2.2.1).
        if let Some(t) = h
            .state_mut()
            .designer
            .as_mut()
            .and_then(|d| d.extra.tabs.as_mut())
        {
            assert_eq!(t.nums.get(&price), Some(&2));
            t.click(price);
            t.type_text("1");
        }
        h.get_by_label(tr("OK")).click();
        h.run_steps(2);
        let ds = h.state().designer.as_ref().unwrap();
        assert_eq!(ds.layout.tab_order[..2], [price, name]);
    }

    /// Layout mode clips a web viewer's address to its box.
    #[test]
    fn web_viewer_address_clipped() {
        let Some(d) = objects_demo() else { return };
        let Some(l) = d.layouts.iter().find(|l| l.name == "Objects Demo") else {
            panic!("no demo layout")
        };
        let mut o = l
            .objects
            .iter()
            .find(|o| o.external.is_some_and(|e| e.0 == ly::WEB_VIEWER))
            .unwrap()
            .clone();
        o.url = Some(compile(&d, &format!("\"https://{}\"", "x".repeat(300))).unwrap());
        let r = Rect::from_min_size(egui::pos2(10.0, 10.0), Vec2::new(80.0, 40.0));
        let ctx = egui::Context::default();
        let mut out = ctx.run_ui(Default::default(), |ui| {
            let p = ui.ctx().layer_painter(egui::LayerId::background());
            assert!(paint(&p, &d, &[], l, &o, &Look::default(), r, 0, 0));
        });
        out.textures_delta.clear();
        let text = out
            .shapes
            .iter()
            .find(|s| matches!(s.shape, egui::Shape::Text(_)))
            .unwrap();
        assert!(r.contains_rect(text.clip_rect));
    }

    /// Format › Set Script Triggers… (SCR-04): one object selected opens
    /// the dialog on its events; OK writes the triggers where Inspector ›
    /// Data does (one undo step), Cancel keeps them.
    #[test]
    fn set_script_triggers_dialog() {
        use egui_kittest::kittest::Queryable;
        use fmp12::triggers::{Trigger, event as ev, mode};
        let mut app = crate::ui_tests::shop_app();
        app.enter_layout();
        let ds = app.designer.as_mut().unwrap();
        assert!(!ds.can_set_triggers());
        ds.select([100, 101]);
        assert!(!ds.can_set_triggers());
        ds.select([100]);
        assert!(ds.can_set_triggers());
        let mut h = crate::ui_tests::harness_for(app);
        h.run_steps(2);
        let exit = Trigger {
            event: ev::OBJECT_EXIT,
            script: 0,
            modes: mode::BROWSE,
            parameter: None,
        };
        for ok in [false, true] {
            let ds = h.state_mut().designer.as_mut().unwrap();
            ds.open_triggers();
            let (id, ts, e, _) = ds.extra.trig.as_mut().unwrap();
            assert_eq!((*id, *e), (100, ev::OBJECT_ENTER));
            ts.push(exit.clone());
            h.run_steps(2);
            let label = if ok { tr("OK") } else { tr("Cancel") };
            h.get_by_label(label).click();
            h.run_steps(2);
            let ds = h.state_mut().designer.as_mut().unwrap();
            assert!(ds.extra.trig.is_none());
            let got = ds.object(100).unwrap().triggers.clone();
            assert_eq!(got, if ok { vec![exit.clone()] } else { vec![] });
        }
        let ds = h.state_mut().designer.as_mut().unwrap();
        ds.undo();
        assert!(ds.object(100).unwrap().triggers.is_empty());
    }

    /// The Chart tool, a button bar segment and a button with icons, and a
    /// field with script triggers, on a new file: written by File › Save's
    /// writer (`saved_bytes`, the icons into the picture store) and read
    /// back. `BASECRAFT_TOOLS_APP_DEMO=<out.fmp12>` keeps the file
    /// (checked with `tools/oracle/fms_check.sh`).
    #[test]
    fn chart_tool_icons_and_object_triggers_are_saved() {
        use fmp12::triggers::{Trigger, mode};
        let bytes = fmp12::schema_edit::new_file("Contacts").unwrap();
        let file = fmp12::File::from_bytes(bytes).unwrap();
        let mut ed = fmp12::schema_edit::Editor::open(&file).unwrap();
        let t = ed.table_id("Contacts").unwrap();
        let spec = fmp12::schema_edit::FieldSpec::new("Name", fmp12::schema::DataType::Text);
        let f = ed.add_field(t, &spec).unwrap();
        let file = fmp12::File::from_bytes(ed.finish().unwrap()).unwrap();
        let list = vec![fmp12::scripts::Script {
            id: 1,
            name: "Greet".into(),
            options: 0,
            steps: vec![fmp12::scripts::Step::new(fmp12::scripts::id::BEEP)],
        }];
        let file =
            fmp12::File::from_bytes(fmp12::scripts_save::save_scripts(&file, &list).unwrap())
                .unwrap();
        let db = engine::Database::load(&file).unwrap();
        let layouts = db.layouts.clone();
        let mut d = Doc {
            name: "Tools".into(),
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
        let y = ds.layout.parts.iter().find(|p| p.kind == 4).unwrap().top;
        // The Chart tool opens Chart Setup; OK inserts the chart.
        ds.tool = super::super::Tool::Chart;
        ds.create(
            egui::pos2(20.0, (y + 10.0) as f32),
            egui::pos2(380.0, (y + 250.0) as f32),
        );
        let mut e = ds.extra.chart.take().unwrap();
        assert!(e.rect.is_some() && ds.layout.objects.is_empty());
        e.title = "\"Names\"".into();
        e.x = "\"a¶b¶c\"".into();
        e.series[0].data = "\"1¶2¶3\"".into();
        e.series[0].name = "\"Count\"".into();
        e.settings()
            .unwrap()
            .set_source(Source::CurrentRecord)
            .unwrap();
        let c = e.build(&d).unwrap();
        let chart = ds.insert_chart(e.rect.unwrap(), c.clone());
        // A field with OnObjectEnter (parameter) and OnObjectModify.
        ds.insert_field(&d, b(y + 270.0, 130.0, y + 294.0, 330.0), to, f, true);
        let field = ds
            .layout
            .objects
            .iter()
            .find(|o| o.kind == kind::FIELD)
            .unwrap()
            .id;
        let triggers = vec![
            Trigger {
                event: fmp12::triggers::event::OBJECT_ENTER,
                script: 1,
                modes: mode::BROWSE,
                parameter: Some(fmp12::scripts::Calc(compile(&d, "\"hi\"").unwrap())),
            },
            Trigger {
                event: fmp12::triggers::event::OBJECT_MODIFY,
                script: 1,
                modes: mode::BROWSE | mode::FIND,
                parameter: None,
            },
        ];
        ds.object_mut(field).unwrap().triggers = triggers.clone();
        // A button bar whose first segment shows an icon beside its label,
        // and an icon-only button of the same icon (stored once).
        ds.insert_button_bar(b(y + 310.0, 20.0, y + 340.0, 320.0));
        let bar = last(&ds);
        let seg = ds.segments(bar)[0];
        let svg = fmstore::icons::import_svg(fmstore::icons::PLACEHOLDER_SVG).into_bytes();
        let pic = ds.icon_picture(&d, "basecraft-plus.svg", &svg);
        assert_eq!(ds.icon_picture(&d, "again.svg", &svg), pic);
        let left = ly::Icon {
            picture: pic,
            size: 16,
            position: ly::icon_position::LEFT,
        };
        ds.set_icon(seg, Some(left));
        let lid = ds.layout.id;
        ds.set_button(b(y + 350.0, 20.0, y + 390.0, 60.0), None, "", false, lid);
        let button = ds
            .layout
            .objects
            .iter()
            .find(|o| o.kind == kind::BUTTON && o.parent.is_none())
            .unwrap()
            .id;
        let only = ly::Icon {
            position: ly::icon_position::ICON_ONLY,
            size: 24,
            ..left
        };
        ds.set_icon(button, Some(only));
        // A popover button with the icon on top of its label, its popover
        // without a title bar.
        ds.insert_popover_button(b(y + 400.0, 20.0, y + 440.0, 120.0));
        let pb = last(&ds);
        let pop = ds.object(pb).unwrap().popover.unwrap();
        let top = ly::Icon {
            position: ly::icon_position::TOP,
            ..left
        };
        ds.set_icon(pb, Some(top));
        ds.object_mut(pop).unwrap().label = None;
        // A slide control: no dots, no swipe, 14 pt dots, a named panel.
        ds.insert_slide_control(b(y + 400.0, 400.0, y + 520.0, 600.0));
        let sc = last(&ds);
        let panel = ds
            .layout
            .objects
            .iter()
            .find(|o| o.parent == Some(sc))
            .unwrap()
            .id;
        ds.object_mut(sc).unwrap().flags = ly::slide::NO_DOTS | ly::slide::NO_SWIPE;
        ds.object_mut(panel).unwrap().name = "First".into();
        let v = super::super::pt(14.0);
        ds.set_styles(&[sc], "dot_size", |s| {
            let s = theme::with_local_prop(s, theme::DOT, NORMAL, theme::prop::WIDTH, Some(&v));
            theme::with_local_prop(&s, theme::DOT, NORMAL, theme::prop::HEIGHT, Some(&v))
        });
        ds.apply(&mut d);
        assert!(d.db.pictures.contains_key(&pic));
        assert_eq!(d.triggers.objects[&(lid, field)], triggers);
        let out = crate::saved_bytes(&d, None).unwrap();
        if let Some(p) = std::env::var_os("BASECRAFT_TOOLS_APP_DEMO") {
            std::fs::write(p, &out).unwrap();
        }
        let g = fmp12::File::from_bytes(out).unwrap();
        let back = fmp12::layouts::layouts(&g).unwrap();
        let l = back.iter().find(|l| l.id == lid).unwrap();
        let get = |id: u64| l.objects.iter().find(|o| o.id == id).unwrap();
        let back_chart = get(chart).chart.clone().unwrap();
        let bytes = |c: &Chart| c.settings.as_ref().map(|s| s.bytes.clone());
        assert_eq!(
            (&back_chart.calcs, bytes(&back_chart)),
            (&c.calcs, bytes(&c))
        );
        assert_eq!(get(field).triggers, triggers);
        assert_eq!((get(seg).icon, get(button).icon), (Some(left), Some(only)));
        // LAY-10 through fmstore: one library entry, key 12 always 1.
        let lib = fmstore::icons::read_icons(g.bytes()).unwrap();
        assert_eq!(lib[&pic].svg.as_bytes(), svg);
        assert_eq!(lib[&pic].name, "basecraft-plus.svg");
        let pics = fmp12::containers::layout_pictures(&g).unwrap();
        assert_eq!(pics[&pic].uses, 1);
        assert_eq!(get(pb).icon, Some(top));
        assert!(get(pop).label.is_none());
        assert_eq!(get(sc).flags, ly::slide::NO_DOTS | ly::slide::NO_SWIPE);
        assert_eq!(get(panel).name, "First");
        let th = d.db.themes.iter().find(|t| t.number == l.theme);
        let dot = crate::look::resolve(th, &ObjectStyle::parse(&get(sc).style_raw)).dot;
        assert_eq!(dot, 14.0);
    }

    /// The Inspector's choice tables have French names (the source scan
    /// of `i18n` sees only literal `tr("…")` calls).
    #[test]
    fn choice_tables_have_french() {
        crate::i18n::set_french(Some(true));
        let names = CHART_KINDS
            .iter()
            .map(|x| x.1)
            .chain(WEB_OPTIONS.iter().map(|x| x.1))
            .chain(OPS.iter().map(|x| x.1))
            .chain(ICON_POSITIONS.iter().map(|x| x.1))
            .chain(SLIDE_OPTIONS.iter().map(|x| x.1))
            .chain(NUMBER_FORMATS)
            .chain(DATE_ELEMENTS)
            .chain(PADS);
        let mut missing: Vec<&str> = names.filter(|n| tr(n) == *n).collect();
        for k in [kind::FIELD, kind::TAB_CONTROL] {
            for e in object_events(k) {
                let n = fmp12::triggers::event_name(*e).unwrap();
                if crate::layout_setup::t(n) == n {
                    missing.push(n);
                }
            }
        }
        // The chart type and the line tool share "Line".
        let (chart, tool) = (chart_kind_tr("Line"), tr("Line"));
        crate::i18n::set_french(None);
        assert!(missing.is_empty(), "{missing:?}");
        assert_eq!((chart, tool), ("Courbe", "Trait"));
    }
}
