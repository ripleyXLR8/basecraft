//! APP-09: *Configuration du bouton* (a popover beside the button, no
//! OK: display style, label, icon, *Action :* none / single step /
//! Perform Script), *Définir le script*, *Bouton Action* (one step), and
//! *Configuration du panneau à onglets* (tabs as calculations, create /
//! rename / delete, default front tab, justification and width). Every
//! layout change is one step of the layout history: a new object
//! `Nouveau`, a change `Formatage` (APP-04).
//!
//! *Bouton Action* edits the step's options with the Script Workspace's
//! editor ([`crate::workspace::StepEditor`]); « Convertir en script… »
//! makes a new script holding the step and sets the button to perform it.
//! *Définir le script*'s + makes a new script, − deletes the selected one
//! (as the Script Workspace's *Supprimer le script*, without a question);
//! both go through [`ScriptOp`], which the app applies to its scripts.
//!
//! Limits (reported): the options button of *Définir le script* is greyed
//! (APP-09 does not describe it); the name of a converted script is the
//! Workspace's « Nouveau script » (🔸 FileMaker's not seen); the tab
//! control's justification, width and shared style are applied to the
//! tabs' places and widths (which the file holds), not remembered as
//! settings (🔸 their storage).

use std::collections::BTreeSet;

use eframe::egui;
use fmp12::layouts::{self as ly, Bounds, LayoutObject, kind};
use fmp12::scripts::{Step, StepParams, id as step_id};
use fmstore::undo::Action;

use super::{Designer, new_style, subtree};
use crate::Doc;
use crate::i18n;
use crate::{chrome, wpf};
use fmp12::theme::ObjectStyle;

/// UI strings: English keys, French as APP-09 quotes FileMaker 26.
pub fn t(key: &'static str) -> &'static str {
    if !i18n::french() {
        return key;
    }
    match key {
        "Button Setup" => "Configuration du bouton",
        "Action:" => "Action :",
        "Do Nothing" => "Aucune action",
        "Single Step" => "Action unique",
        "Perform Script" => "Exécuter script",
        "Label" => "Libellé",
        "From:" => "De :",
        "Current File" => "Fichier actif",
        "Optional script parameter:" => "Paramètre de script facultatif :",
        "Specify Script" => "Définir le script",
        "Select a script to perform in this file or in another specified file." => {
            "Sélectionnez un script à exécuter dans ce fichier ou dans un autre fichier spécifié."
        }
        "Show All" => "Afficher tout",
        "Search" => "Rechercher",
        "Edit…" => "Modifier...",
        "Parameter" => "Paramètre",
        "Scripts list" => "Liste des scripts",
        "Cancel" => "Annuler",
        "Button Action" => "Bouton Action",
        "Type a step or choose one from the list." => {
            "Ecrivez une étape ou choisissez depuis la liste."
        }
        "Steps" => "Actions",
        "Sort by name" => "Trier par nom",
        "Convert to Script…" => "Convertir en script…",
        "New Script" => "Nouveau script",
        "Delete Script" => "Supprimer le script",
        "Tab Control Setup" => "Configuration du panneau à onglets",
        "Tabs" => "Onglets",
        "Tab Name" => "Nom d'onglet",
        "Specify…" => "Définir...",
        "Create" => "Créer",
        "Rename" => "Renommer",
        "Delete" => "Supprimer",
        "Default Front Tab" => "Onglet avant par défaut",
        "Tab Justification" => "Justification des onglets",
        "Left" => "A gauche",
        "Center" => "Centrer",
        "Right" => "A droite",
        "Full" => "Justifié",
        "Tab Width" => "Largeur d'onglet",
        "Label Width" => "Largeur de titre",
        "Label Width + Margin of:" => "Largeur de titre + marge de :",
        "Width of Widest Label" => "Largeur du titre le plus large",
        "Minimum of:" => "Minimum de :",
        "Fixed Width of:" => "Largeur fixe de :",
        "Inches" => "Pouces",
        "Centimeters" => "Centimètres",
        "Tabs share single style" => "Les onglets partagent un seul style",
        "Default front tab list" => "liste Onglet avant par défaut",
        "Specify Calculation" => "Indiquer le calcul",
        "Panels" => "Volets",
        // The palette's style buttons, as VIS-16 names them.
        "Label only" => "Libellé seul",
        "Icon only" => "Icône seule",
        "Icon on top" => "Icône au-dessus du libellé",
        "Icon at bottom" => "Icône au-dessous du libellé",
        "Icon at left" => "Icône à gauche du libellé",
        "Icon at right" => "Icône à droite du libellé",
        "Close" => "Fermer",
        // LAY-02 v1.14 §2.5.
        "Options" => "Options",
        "Halt Current Script" => "Interrompre le script actif",
        "Exit Current Script" => "Quitter le script actif",
        "Resume Current Script" => "Reprendre le script actif",
        "Pause Current Script" => "Suspendre le script actif",
        "Change to hand cursor over button" => "Transformer en curseur main sur le bouton",
        "This is a grouped button. Only its action can be changed." => {
            "Il s'agit d'un bouton regroupé. Seule son action peut être modifiée."
        }
        // APP-09 v1.1 §2.5.
        "Popover Button Setup" => "Configuration du bouton popover",
        "Button Bar Setup" => "Configuration de la barre de boutons",
        "Popover side" => "Côté du popover",
        "Bottom" => "En bas",
        "Top" => "En haut",
        "Popover title" => "Titre du popover",
        "Show Title Bar" => "Afficher barre de titre",
        "Set Script Triggers…" => "Définir les déclencheurs de script…",
        "Set Script Triggers..." => "Définir les déclencheurs de script...",
        "Horizontal" => "Horizontale",
        "Vertical" => "Verticale",
        "Active Segment:" => "Segment actif :",
        "None" => "Aucun",
        "of" => "sur",
        "Add segment" => "Ajouter un segment",
        "Remove segment" => "Supprimer le segment",
        "Previous segment" => "Segment précédent",
        "Next segment" => "Segment suivant",
        // VIS-77.
        "Slide Control Setup" => "Configuration du panneau à volets",
        "Add panel" => "Ajouter un panneau",
        "Remove panel" => "Supprimer le panneau",
        "Previous panel" => "Panneau précédent",
        "Next panel" => "Panneau suivant",
        "panel of" => "de",
        "Enable swipe" => "Activer balayage",
        "Show navigation dots" => "Afficher pts de navigation",
        "Segment label" => "Libellé du segment",
        "Segment type" => "Type de segment",
        "Button" => "Bouton",
        _ => key,
    }
}

/// LAY-02 v1.14 §2.5: the « current script » option of a Perform Script
/// button (16.3.2) and its menu entries.
pub(crate) const CURRENT_SCRIPT: [(u16, &str); 4] = [
    (1, "Halt Current Script"),
    (2, "Exit Current Script"),
    (3, "Resume Current Script"),
    (4, "Pause Current Script"),
];

/// *Action :* of a button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ActionKind {
    None,
    Single,
    Script,
}

fn action_of(o: &LayoutObject) -> ActionKind {
    match o.button.as_ref() {
        None => ActionKind::None,
        Some(s) if s.id == 0 => ActionKind::None,
        Some(s) if s.id == step_id::PERFORM_SCRIPT => ActionKind::Script,
        Some(_) => ActionKind::Single,
    }
}

/// A calculation dialog over a text box: (text, occurrence, search).
pub(super) type CalcEdit = (String, u32, String);

/// *Définir le script* for button `id`.
#[derive(Clone, Debug, Default)]
pub(crate) struct ScriptDlg {
    id: u64,
    pub(crate) script: Option<u32>,
    param: String,
    search: String,
    calc: Option<CalcEdit>,
    error: Option<String>,
}

/// *Bouton Action* for button `id`: one step.
#[derive(Clone, Debug, Default)]
pub(crate) struct StepDlg {
    id: u64,
    typed: String,
    pub(crate) step: Option<u16>,
    by_name: bool,
    /// The chosen step with its options, as the editor changed them.
    pub(crate) st: Option<Step>,
    ed: crate::workspace::StepEditor,
}

/// A change to the file's scripts asked from Layout mode, applied by the
/// app ([`Designer::script_created`] gets a new script's id).
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum ScriptOp {
    /// A new script holding `steps`; `button`: set it to perform it.
    New {
        steps: Vec<Step>,
        button: Option<u64>,
    },
    Delete(u32),
}

/// *Configuration du panneau à onglets*.
#[derive(Clone, Debug, Default)]
pub(crate) struct TabDlg {
    rect: Bounds,
    /// The tab control changed (`None`: a new one).
    edit: Option<u64>,
    /// (panel, label as stored): a typed `Un` is the calculation `"Un"`.
    pub(crate) tabs: Vec<(Option<u64>, String)>,
    pub(crate) sel: Option<usize>,
    /// *Nom d'onglet* (calculation text) and what it showed when filled.
    pub(crate) name: String,
    shown: String,
    front: usize,
    justify: usize,
    width: usize,
    value: String,
    unit: usize,
    share: bool,
    calc: Option<CalcEdit>,
}

/// The dialogs' state.
#[derive(Clone, Debug, Default)]
pub(crate) struct Controls {
    /// The button whose popover is open.
    pub(crate) button: Option<u64>,
    pub(crate) script: Option<ScriptDlg>,
    pub(crate) step: Option<StepDlg>,
    pub(crate) tabs: Option<TabDlg>,
    /// Script changes for the app to apply.
    pub(crate) script_ops: Vec<ScriptOp>,
    /// APP-09 v1.1 §2.5: the popover button whose « Configuration du
    /// bouton popover » is open.
    pub(crate) popover: Option<u64>,
    /// The button bar whose « Configuration de la barre de boutons » is
    /// open, and the segment edited (from 0).
    pub(crate) bar: Option<(u64, usize)>,
    /// VIS-77: the slide control whose « Configuration du panneau à
    /// volets » is open, and the panel shown (from 0).
    pub(crate) slide: Option<(u64, usize)>,
    /// *Définir…* of a panel's calculation: (object, its dialog).
    panel_calc: Option<(u64, CalcEdit)>,
}

/// A tab label as its calculation: `"Un"`.
fn as_calc(label: &str) -> String {
    format!("\"{}\"", label.replace('"', "\\\""))
}

/// The label of a typed name: a text constant's text, else what was typed.
fn from_calc(text: &str) -> String {
    let s = text.trim();
    match s.strip_prefix('"').and_then(|x| x.strip_suffix('"')) {
        Some(inner) if s.len() >= 2 => inner.replace("\\\"", "\""),
        _ => s.to_string(),
    }
}

/// A tab's title width (points), as BaseCraft draws tab labels.
fn title_width(label: &str) -> f64 {
    f64::from((label.chars().count() as u32 * 8 + 32).max(60))
}

/// Points per unit of the width box: points, inches, centimeters.
const UNITS: [(&str, f64); 3] = [
    ("Points", 1.0),
    ("Inches", 72.0),
    ("Centimeters", 72.0 / 2.54),
];

impl TabDlg {
    /// Tab (offset, width) pairs for a control `w` wide.
    fn places(&self, w: f64) -> Vec<(u32, u32)> {
        let v = self.value.replace(',', ".").parse::<f64>().unwrap_or(0.0) * UNITS[self.unit].1;
        let titles: Vec<f64> = self.tabs.iter().map(|t| title_width(&t.1)).collect();
        let widest = titles.iter().copied().fold(0.0, f64::max);
        let mut ws: Vec<f64> = titles
            .iter()
            .map(|tw| match self.width {
                1 => tw + v,
                2 => widest,
                3 => tw.max(v),
                4 => v.max(1.0),
                _ => *tw,
            })
            .collect();
        let total: f64 = ws.iter().sum();
        let mut x = match self.justify {
            1 => ((w - total) / 2.0).max(0.0),
            2 => (w - total).max(0.0),
            _ => 0.0,
        };
        if self.justify == 3 && total > 0.0 {
            for x in ws.iter_mut() {
                *x *= w / total;
            }
        }
        ws.iter()
            .map(|tw| {
                let p = (x.round() as u32, tw.round() as u32);
                x += tw;
                p
            })
            .collect()
    }
}

impl Designer {
    /// Insert › Button: the button at once (no action), then its popover.
    pub(super) fn insert_button(&mut self, rect: Bounds) {
        self.checkpoint();
        let id = self.add(LayoutObject {
            kind: kind::BUTTON,
            bounds: rect,
            style_raw: new_style(80),
            ..Default::default()
        });
        self.place_inside(id);
        self.sel = BTreeSet::from([id]);
        self.controls.button = Some(id);
    }

    /// VIS-16: a new button below the Clients layout's portal, its palette.
    #[cfg(test)]
    pub(crate) fn vis_new_button(&mut self) {
        let rect = Bounds {
            top: 370.0,
            left: 138.0,
            bottom: 410.0,
            right: 258.0,
        };
        self.insert_button(rect);
    }

    /// VIS-47: Tab Control Setup for a new control in the body.
    #[cfg(test)]
    pub(crate) fn vis_new_tabs(&mut self) {
        let rect = Bounds {
            top: 370.0,
            left: 138.0,
            bottom: 470.0,
            right: 458.0,
        };
        self.open_tab_setup(None, rect);
    }

    /// VIS-30: VIS-16's button, its action set to Perform Script.
    #[cfg(test)]
    pub(crate) fn vis_specify_script(&mut self) {
        self.vis_new_button();
        if let Some(id) = self.controls.button {
            self.controls.script = Some(ScriptDlg {
                id,
                ..Default::default()
            });
        }
    }

    /// A double-click on a button, Format › Button Setup, a segment's
    /// Action…: the popover.
    pub(super) fn open_button_setup(&mut self, id: u64, _doc: &Doc) {
        self.controls.button = Some(id);
    }

    /// Script `id` was made for a [`ScriptOp::New`]: the button performs
    /// it, or *Définir le script* selects it.
    pub(crate) fn script_created(&mut self, id: u32, button: Option<u64>) {
        match button {
            Some(b) => {
                let step = fmp12::scripts::targeted_step(step_id::PERFORM_SCRIPT, id);
                self.set_action(b, Some(step));
            }
            None => {
                if let Some(d) = self.controls.script.as_mut() {
                    d.script = Some(id);
                }
            }
        }
    }

    /// The one selected object, if it is of one of `kinds`.
    fn one_selected(&self, kinds: &[u64]) -> Option<u64> {
        let [id] = self.sel.iter().copied().collect::<Vec<_>>()[..] else {
            return None;
        };
        self.object(id)
            .filter(|o| kinds.contains(&o.kind))
            .map(|o| o.id)
    }

    /// A button, or (LAY-02 v1.14 §2.5) a text object to make a grouped
    /// button of.
    pub fn can_button_setup(&self) -> bool {
        self.one_selected(&[kind::BUTTON, kind::TEXT]).is_some()
    }

    pub fn open_button_setup_selected(&mut self) {
        self.controls.button = self.one_selected(&[kind::BUTTON, kind::TEXT]);
    }

    /// The tab control selected (or the one of a selected tab panel).
    fn tab_control_selected(&self) -> Option<u64> {
        let id = self.one_selected(&[kind::TAB_CONTROL, kind::TAB_PANEL])?;
        let o = self.object(id)?;
        if o.kind == kind::TAB_PANEL {
            o.parent
        } else {
            Some(id)
        }
    }

    pub fn can_tab_setup(&self) -> bool {
        self.tab_control_selected().is_some()
    }

    pub fn open_tab_setup_selected(&mut self) {
        if let Some(id) = self.tab_control_selected() {
            self.open_tab_setup(Some(id), Bounds::default());
        }
    }

    pub fn can_slide_setup(&self) -> bool {
        self.one_selected(&[kind::SLIDE_CONTROL]).is_some()
    }

    /// Format › Slide Control Setup: the floating panel of VIS-77.
    pub fn open_slide_setup(&mut self) {
        if let Some(id) = self.one_selected(&[kind::SLIDE_CONTROL]) {
            self.open_panel(None, None);
            self.controls.slide = Some((id, 0));
        }
    }

    /// The popover button selected, or its popover.
    pub fn can_popover_setup(&self) -> bool {
        self.one_selected(&[kind::POPOVER_BUTTON, kind::POPOVER])
            .is_some()
    }

    /// APP-09 v1.1 §2.5 (B13): Format › Popover Button Setup opens the
    /// floating « Configuration du bouton popover » of the popover button
    /// selected (or of a selected popover's button).
    pub fn open_popover_setup(&mut self) {
        let Some(o) = self
            .one_selected(&[kind::POPOVER_BUTTON, kind::POPOVER])
            .and_then(|id| self.object(id))
        else {
            return;
        };
        let b = if o.kind == kind::POPOVER {
            o.popover
        } else {
            Some(o.id)
        };
        self.open_panel(b, None);
    }

    /// Opens one setup panel (popover button `popover` or button bar
    /// `bar`), closing the other panels.
    pub(super) fn open_panel(&mut self, popover: Option<u64>, bar: Option<(u64, usize)>) {
        self.controls.button = None;
        self.controls.popover = popover;
        self.controls.bar = bar;
        self.controls.slide = None;
    }

    /// The button bar selected (or the one of a selected segment).
    fn button_bar_selected(&self) -> Option<u64> {
        let id = self.one_selected(&[kind::BUTTON_BAR, kind::BUTTON])?;
        let o = self.object(id)?;
        if o.kind == kind::BUTTON_BAR {
            return Some(id);
        }
        o.parent
            .filter(|p| self.object(*p).is_some_and(|b| b.kind == kind::BUTTON_BAR))
    }

    pub fn can_button_bar_setup(&self) -> bool {
        self.button_bar_selected().is_some()
    }

    /// APP-09 v1.1 §2.5: Format › Button Bar Setup: the bar selected and
    /// its floating « Configuration de la barre de boutons », on the
    /// segment that was selected (else the first).
    pub fn open_button_bar_setup(&mut self) {
        let seg = self.sel.iter().next().copied();
        if let Some(id) = self.button_bar_selected() {
            let at = self.segments(id).iter().position(|s| Some(*s) == seg);
            self.sel = [id].into();
            self.open_panel(None, Some((id, at.unwrap_or(0))));
        }
    }

    /// The panels of slide control `c`, in order.
    pub(super) fn slide_panels(&self, c: u64) -> Vec<u64> {
        self.layout
            .objects
            .iter()
            .filter(|o| o.parent == Some(c) && o.kind == kind::SLIDE_PANEL)
            .map(|o| o.id)
            .collect()
    }

    /// The Inspector's panel count: panels added after the last (like
    /// it), or the last ones removed while they are empty (🔸 a panel
    /// holding objects stays). One `Formatage` step.
    pub(crate) fn set_slide_panels(&mut self, c: u64, n: usize) {
        let panels = self.slide_panels(c);
        let Some(last) = panels.last().and_then(|p| self.object(*p)).cloned() else {
            return;
        };
        self.touch("slide_panels");
        for _ in panels.len()..n {
            self.add_child(
                c,
                LayoutObject {
                    kind: kind::SLIDE_PANEL,
                    bounds: last.bounds.clone(),
                    options: last.options,
                    style_raw: last.style_raw.clone(),
                    ..Default::default()
                },
            );
        }
        for p in panels.iter().skip(n.max(1)).rev() {
            if self.layout.objects.iter().any(|o| o.parent == Some(*p)) {
                break;
            }
            self.layout.objects.retain(|o| o.id != *p);
            if let Some(o) = self.object_mut(c)
                && o.active_child == Some(*p)
            {
                o.active_child = panels.first().copied();
            }
        }
    }

    /// The tab control dialog: for a new control over `rect`, or for
    /// control `edit` (its tabs in order, the front one).
    pub(super) fn open_tab_setup(&mut self, edit: Option<u64>, rect: Bounds) {
        let mut d = TabDlg {
            rect,
            edit,
            share: true,
            value: "0".into(),
            ..Default::default()
        };
        if let Some(c) = edit.and_then(|c| self.object(c)).cloned() {
            d.rect = c.bounds.clone();
            let panels: Vec<&LayoutObject> = self
                .layout
                .objects
                .iter()
                .filter(|o| o.parent == Some(c.id) && o.kind == kind::TAB_PANEL)
                .collect();
            d.tabs = panels
                .iter()
                .map(|p| (Some(p.id), p.text.clone().unwrap_or_default()))
                .collect();
            d.front = panels
                .iter()
                .position(|p| Some(p.id) == c.active_child)
                .unwrap_or(0);
        }
        self.controls.tabs = Some(d);
    }

    /// The tab panels of control `c`, in their order.
    fn panels_of(&self, c: u64) -> Vec<u64> {
        self.layout
            .objects
            .iter()
            .filter(|o| o.parent == Some(c) && o.kind == kind::TAB_PANEL)
            .map(|o| o.id)
            .collect()
    }

    /// OK of the tab control dialog: one `Nouveau` step for a new control,
    /// one `Formatage` step for a change.
    pub(crate) fn apply_tabs(&mut self, d: &TabDlg) {
        let labels: Vec<String> = d.tabs.iter().map(|t| t.1.clone()).collect();
        let c = match d.edit {
            None => {
                self.insert_tab_control(d.rect.clone(), &labels);
                let Some(c) = self.sel.iter().next().copied() else {
                    return;
                };
                // Labels as typed (an empty one too).
                for (p, l) in self.panels_of(c).into_iter().zip(&labels) {
                    if let Some(o) = self.object_mut(p) {
                        o.text = Some(l.clone());
                    }
                }
                c
            }
            Some(c) => {
                self.checkpoint_as(Action::Format);
                let old = self.panels_of(c);
                let kept: Vec<u64> = d.tabs.iter().filter_map(|t| t.0).collect();
                // 🔸 a tab holding objects goes with them.
                let gone: BTreeSet<u64> = old
                    .iter()
                    .filter(|p| !kept.contains(p))
                    .flat_map(|p| subtree(&self.layout, *p))
                    .collect();
                self.layout.objects.retain(|o| !gone.contains(&o.id));
                let (w, h) = (d.rect.right - d.rect.left, d.rect.bottom - d.rect.top);
                let mut ids = Vec::new();
                for (p, l) in &d.tabs {
                    let id = match p {
                        Some(p) => *p,
                        None => self.add_child(
                            c,
                            LayoutObject {
                                kind: kind::TAB_PANEL,
                                options: ly::anchor::ALL,
                                bounds: Bounds {
                                    top: 0.0,
                                    left: 0.0,
                                    bottom: h,
                                    right: w,
                                },
                                style_raw: new_style(82),
                                ..Default::default()
                            },
                        ),
                    };
                    if let Some(o) = self.object_mut(id) {
                        o.text = Some(l.clone());
                    }
                    ids.push(id);
                }
                // The panels take their slots in the object list in order.
                let slots: Vec<usize> = self
                    .layout
                    .objects
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| ids.contains(&o.id))
                    .map(|(i, _)| i)
                    .collect();
                let objs: Vec<LayoutObject> = ids
                    .iter()
                    .filter_map(|id| self.object(*id).cloned())
                    .collect();
                for (slot, o) in slots.into_iter().zip(objs) {
                    self.layout.objects[slot] = o;
                }
                self.sel = BTreeSet::from([c]);
                c
            }
        };
        let panels = self.panels_of(c);
        let w = d.rect.right - d.rect.left;
        for (p, place) in panels.iter().zip(d.places(w)) {
            if let Some(o) = self.object_mut(*p) {
                o.tab = Some(place);
            }
        }
        let front = panels.get(d.front).or(panels.first()).copied();
        if let Some(o) = self.object_mut(c) {
            o.active_child = front;
        }
    }

    /// The popover, *Définir le script*, *Bouton Action* and the tab
    /// control dialog, while open.
    pub(super) fn controls_dialogs(&mut self, ctx: &egui::Context, doc: &Doc) {
        self.button_popover(ctx, doc);
        self.popover_panel(ctx, doc);
        self.bar_panel(ctx, doc);
        self.slide_panel(ctx, doc);
        let mut c = self.controls.panel_calc.as_ref().map(|x| x.1.clone());
        let text = calc_dialog(ctx, doc, &mut c);
        match (text, c) {
            (Some(text), _) => {
                if let Some((id, _)) = self.controls.panel_calc.take() {
                    self.set_label_calc(doc, id, &text);
                }
            }
            (None, None) => self.controls.panel_calc = None,
            (None, Some(c)) => {
                if let Some(x) = self.controls.panel_calc.as_mut() {
                    x.1 = c;
                }
            }
        }
        self.script_dialog(ctx, doc);
        self.step_dialog(ctx, doc);
        self.tab_dialog(ctx, doc);
    }

    fn set_action(&mut self, id: u64, step: Option<Step>) {
        if self.object(id).map(|o| &o.button) == Some(&step) {
            return;
        }
        self.checkpoint_as(Action::Format);
        if let Some(o) = self.object_mut(id) {
            o.button = step;
        }
    }

    fn button_popover(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some(id) = self.controls.button else {
            return;
        };
        let Some(o) = self.object(id).cloned() else {
            self.controls.button = None;
            return;
        };
        let b = self.layout.absolute(&o);
        let at = self.canvas_origin + egui::vec2(b.right as f32 + 12.0, b.top as f32);
        let mut open = true;
        let mut label = o.text.clone().unwrap_or_default();
        let action = if self.controls.script.is_some() {
            ActionKind::Script
        } else if self.controls.step.is_some() {
            ActionKind::Single
        } else {
            action_of(&o)
        };
        let mut picked = action;
        let mut style = None;
        let has_icon = o
            .icon
            .is_some_and(|i| i.position != ly::icon_position::LABEL_ONLY);
        let position = o.icon.map_or(ly::icon_position::LABEL_ONLY, |i| i.position);
        // LAY-02 v1.14 §2.5: another object (a text) given an action is a
        // grouped button: only *Action :*, 60 px higher.
        let grouped = o.kind != kind::BUTTON;
        let dy = if grouped { -60.0 } else { 0.0 };
        let mut current = None;
        let mut arrow = o.arrow_cursor;
        let file = format!("{} (“{}.fmp12”)", t("Current File"), doc.name);
        // VIS-16: a 282 px palette with no OS frame, its title and × drawn
        // inside, the controls at the sheet's rectangles; what an icon
        // style or an action adds goes below, the palette growing.
        let pid = egui::Id::NULL.with("button_popover");
        let first = ctx.data_mut(|d| {
            let k = pid.with("for");
            let was = d.get_temp::<u64>(k);
            d.insert_temp(k, id);
            was != Some(id)
        });
        egui::Area::new(pid)
            .order(egui::Order::Foreground)
            .default_pos(at)
            .show(ctx, |ui| {
                use crate::chrome::rgb;
                use crate::wpf;
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                let bg = ui.painter().add(egui::Shape::Noop);
                let (top, _) =
                    ui.allocate_exact_size(egui::vec2(282.0, 184.0 + dy), egui::Sense::hover());
                let org = top.min;
                let r = |x: f32, y: f32, w: f32, h: f32| wpf::at(org, [x, y, w, h]);
                let title = t("Button Setup");
                let tw = wpf::width(ui, title);
                wpf::text_in(
                    ui,
                    r(((282.0 - tw) / 2.0).round(), 4.0, tw, 15.0),
                    title,
                    title,
                    wpf::INK,
                );
                let close = ui.interact(
                    r(264.0, 3.0, 13.0, 13.0),
                    pid.with("close"),
                    egui::Sense::click(),
                );
                close.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::accesskit::Role::Button,
                        true,
                        format!("{} ×", t("Close")),
                    )
                });
                let p = ui.painter().clone();
                let c = close.rect.center();
                let s = egui::Stroke::new(1.0, rgb(0xB4B4B4));
                p.line_segment([c - egui::vec2(4.0, 4.0), c + egui::vec2(4.0, 4.0)], s);
                p.line_segment([c + egui::vec2(-4.0, 4.0), c + egui::vec2(4.0, -4.0)], s);
                if close.clicked() {
                    open = false;
                }
                if grouped {
                    let m = t("This is a grouped button. Only its action can be changed.");
                    ui.put(
                        r(17.0, 30.0, 258.0, 36.0),
                        egui::Label::new(egui::RichText::new(m).color(wpf::INK)).wrap(),
                    );
                }
                // Six joined style buttons, each a miniature: « Lorem » and
                // a grey square for the icon, blue when selected.
                let lefts = [17.0, 60.0, 101.0, 142.0, 183.0, 224.0, 266.0];
                let styles = if grouped {
                    &[][..]
                } else {
                    &super::objects::ICON_POSITIONS[..]
                };
                for (i, (pos, name)) in styles.iter().enumerate() {
                    let b = r(lefts[i], 41.0, lefts[i + 1] - lefts[i], 26.0);
                    let on =
                        *pos == position && (has_icon || *pos == ly::icon_position::LABEL_ONLY);
                    let resp = ui.interact(b, pid.with(("style", i)), egui::Sense::click());
                    resp.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::accesskit::Role::RadioButton,
                            true,
                            on,
                            t(name),
                        )
                    });
                    style_face(&p, b, i, on);
                    if resp.clicked() {
                        style = Some(*pos);
                    }
                }
                if !grouped {
                    let lb =
                        wpf::text_box(ui, r(17.0, 87.0, 249.0, 26.0), &mut label, t("Label"), true);
                    if first {
                        lb.request_focus();
                    }
                }
                wpf::text_in(
                    ui,
                    r(17.0, 133.0 + dy, 258.0, 15.0),
                    t("Action:"),
                    t("Action:"),
                    wpf::INK,
                );
                let name = |a: ActionKind| match a {
                    ActionKind::None => t("Do Nothing"),
                    ActionKind::Single => t("Single Step"),
                    ActionKind::Script => t("Perform Script"),
                };
                let items: Vec<_> = [ActionKind::None, ActionKind::Single, ActionKind::Script]
                    .into_iter()
                    .map(|a| (a, name(a), a == action))
                    .collect();
                if let Some(a) = wpf::combo(
                    ui,
                    r(17.0, 158.0 + dy, 258.0, 26.0),
                    "button_action",
                    name(action),
                    true,
                    &items,
                ) {
                    picked = a;
                }
                let perf = o
                    .button
                    .as_ref()
                    .filter(|_| action == ActionKind::Script && !grouped);
                let single = o
                    .button
                    .as_ref()
                    .filter(|_| action == ActionKind::Single && !grouped);
                if has_icon || perf.is_some() || single.is_some() {
                    ui.horizontal(|ui| {
                        ui.add_space(17.0);
                        ui.vertical(|ui| {
                            ui.set_max_width(258.0);
                            ui.spacing_mut().item_spacing = egui::vec2(8.0, 4.0);
                            ui.add_space(8.0);
                            if has_icon {
                                self.icon_section(ui, doc, id);
                            }
                            if let Some(StepParams::PerformScript { script, parameter }) =
                                perf.map(|s| &s.params)
                            {
                                ui.label(format!("{} {file}", t("From:")));
                                let n = script
                                    .and_then(|x| self.extra.scripts.iter().find(|s| s.0 == x))
                                    .map_or("?", |s| s.1.as_str());
                                ui.label(n);
                                ui.label(t("Optional script parameter:"));
                                ui.label(
                                    parameter
                                        .as_ref()
                                        .map(|c| super::objects::calc_shown(doc, &c.0))
                                        .unwrap_or_default(),
                                );
                                // LAY-02 v1.14 §2.5: *Options*, collapsed.
                                egui::CollapsingHeader::new(t("Options"))
                                    .id_salt(pid.with("options"))
                                    .default_open(false)
                                    .show(ui, |ui| {
                                        let arg = perf.map_or(0, |s| s.arg);
                                        let name = CURRENT_SCRIPT
                                            .iter()
                                            .find(|c| c.0 == arg)
                                            .map_or("", |c| t(c.1));
                                        let items: Vec<_> = CURRENT_SCRIPT
                                            .iter()
                                            .map(|c| (c.0, t(c.1), c.0 == arg))
                                            .collect();
                                        let (cr, _) = ui.allocate_exact_size(
                                            egui::vec2(258.0, 26.0),
                                            egui::Sense::hover(),
                                        );
                                        current = wpf::combo(
                                            ui,
                                            cr,
                                            "button_current_script",
                                            name,
                                            true,
                                            &items,
                                        );
                                        let mut hand = !arrow;
                                        ui.checkbox(
                                            &mut hand,
                                            t("Change to hand cursor over button"),
                                        );
                                        arrow = !hand;
                                    });
                            } else if let Some(s) = single {
                                let names = script::text::Names {
                                    db: &doc.db,
                                    scripts: &[],
                                };
                                ui.label(script::text::step_text_in(s, &names, i18n::french()));
                            }
                        });
                    });
                }
                // 31 px under the last control to the bottom edge.
                ui.allocate_exact_size(egui::vec2(282.0, 31.0), egui::Sense::hover());
                let all = ui.min_rect();
                p.set(bg, egui::Shape::rect_filled(all, 0.0, wpf::BG));
                p.rect_stroke(
                    all,
                    0.0,
                    egui::Stroke::new(1.0, rgb(0x999999)),
                    egui::StrokeKind::Inside,
                );
            });
        self.set_button_label(id, &label);
        if let Some(p) = style {
            self.set_label_style(doc, id, p);
        }
        if let Some(v) = current
            && let Some(mut s) = o.button.clone()
        {
            s.arg = v;
            self.set_action(id, Some(s));
        }
        if arrow != o.arrow_cursor {
            self.touch("button_cursor");
            if let Some(x) = self.object_mut(id) {
                x.arrow_cursor = arrow;
            }
        }
        if picked != action {
            self.pick_action(&o, picked);
        }
        if !open {
            self.controls.button = None;
        }
    }

    /// The label calculation of `id` (a popover's title, a segment's
    /// label) from *Définir…*; an empty one keeps an empty text. Not
    /// changed when it does not compile.
    fn set_label_calc(&mut self, doc: &Doc, id: u64, text: &str) {
        let tokens = if text.trim().is_empty() {
            fmp12::save::text_literal_tokens("")
        } else {
            match super::objects::compile(doc, text) {
                Ok(t) => t,
                Err(_) => return,
            }
        };
        self.touch("label");
        self.extra.calcs.remove(&(id, "label"));
        if let Some(o) = self.object_mut(id) {
            o.label = Some(tokens);
        }
    }

    /// The frame of APP-09 v1.1 §2.5's setup panels: floating beside
    /// object `id`, `size` px with no OS frame, its title and close cross
    /// drawn inside as VIS-16's palette's, no *OK*; `body` places its
    /// controls from the panel's top left (VIS-97, VIS-98). `false` once
    /// closed.
    fn panel(
        &mut self,
        ctx: &egui::Context,
        id: u64,
        title: &str,
        size: [f32; 2],
        body: impl FnOnce(&mut Self, &mut egui::Ui, egui::Pos2),
    ) -> bool {
        use crate::chrome::rgb;
        use crate::wpf;
        let Some(o) = self.object(id).cloned() else {
            return false;
        };
        let b = self.layout.absolute(&o);
        let at = self.canvas_origin + egui::vec2(b.right as f32 + 12.0, b.top as f32);
        let mut open = true;
        let pid = egui::Id::NULL.with(("setup_panel", title));
        egui::Area::new(pid)
            .order(egui::Order::Foreground)
            .default_pos(at)
            .show(ctx, |ui| {
                let (all, _) = ui.allocate_exact_size(size.into(), egui::Sense::hover());
                let p = ui.painter().clone();
                p.rect_filled(all, 0.0, wpf::BG);
                p.rect_stroke(
                    all,
                    0.0,
                    egui::Stroke::new(1.0, rgb(0x999999)),
                    egui::StrokeKind::Inside,
                );
                let org = all.min;
                let tw = wpf::width(ui, title);
                let r = wpf::at(org, [((size[0] - tw) / 2.0).round(), 4.0, tw, 15.0]);
                wpf::text_in(ui, r, title, title, wpf::INK);
                let close = ui.interact(
                    wpf::at(org, [size[0] - 18.0, 3.0, 13.0, 13.0]),
                    pid.with("close"),
                    egui::Sense::click(),
                );
                close.widget_info(|| {
                    egui::WidgetInfo::labeled(
                        egui::accesskit::Role::Button,
                        true,
                        format!("{} ×", t("Close")),
                    )
                });
                let c = close.rect.center();
                let s = egui::Stroke::new(1.0, rgb(0xB4B4B4));
                p.line_segment([c - egui::vec2(4.0, 4.0), c + egui::vec2(4.0, 4.0)], s);
                p.line_segment([c + egui::vec2(-4.0, 4.0), c + egui::vec2(4.0, -4.0)], s);
                if close.clicked() {
                    open = false;
                }
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(all));
                body(self, &mut child, org);
            });
        open
    }

    /// The six label styles of button `id` (the choices of §2.2), joined
    /// buttons from `lefts` (their left edges, then the last's right) at
    /// `y`, drawn as VIS-16's.
    fn style_row(
        &mut self,
        ui: &mut egui::Ui,
        doc: &Doc,
        id: u64,
        org: egui::Pos2,
        lefts: &[f32; 7],
        y: f32,
    ) {
        let Some(o) = self.object(id) else { return };
        let position = o.icon.map_or(ly::icon_position::LABEL_ONLY, |i| i.position);
        let has_icon = o
            .icon
            .is_some_and(|i| i.position != ly::icon_position::LABEL_ONLY);
        let mut style = None;
        for (i, (pos, name)) in super::objects::ICON_POSITIONS.iter().enumerate() {
            let b = crate::wpf::at(org, [lefts[i], y, lefts[i + 1] - lefts[i], 26.0]);
            let on = *pos == position && (has_icon || *pos == ly::icon_position::LABEL_ONLY);
            let resp = ui.interact(
                b,
                ui.scope_id().with(("style", id, i)),
                egui::Sense::click(),
            );
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::accesskit::Role::RadioButton, true, on, t(name))
            });
            style_face(ui.painter(), b, i, on);
            if resp.clicked() {
                style = Some(*pos);
            }
        }
        if let Some(p) = style.filter(|p| *p != position) {
            self.set_label_style(doc, id, p);
        }
    }

    /// Joined choices from `lefts` at `y`, `on` selected, all greyed: what
    /// APP-09 v1.1 §2.5 shows, with no stored form in LAY-02 (🔸).
    fn fixed_choices(
        ui: &egui::Ui,
        org: egui::Pos2,
        names: &[&'static str],
        lefts: &[f32],
        y: f32,
        on: usize,
    ) {
        use crate::chrome::rgb;
        for (i, n) in names.iter().enumerate() {
            let b = crate::wpf::at(org, [lefts[i], y, lefts[i + 1] - lefts[i], 26.0]);
            let resp = ui.interact(b, ui.scope_id().with(("fixed", *n)), egui::Sense::hover());
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::accesskit::Role::RadioButton, false, i == on, t(n))
            });
            let p = ui.painter();
            p.rect_stroke(
                b,
                0.0,
                egui::Stroke::new(1.0, rgb(0xC8C8C8)),
                egui::StrokeKind::Inside,
            );
            let ink = if i == on {
                rgb(0x70ADFC)
            } else {
                rgb(0x9A9A9A)
            };
            let g = p.layout_no_wrap(t(n).to_string(), crate::chrome::font(8.0), ink);
            if g.size().x + 4.0 <= b.width() {
                p.galley((b.center() - g.size() / 2.0).round(), g, ink);
            } else {
                // Too narrow for its name (VIS-98's orientations): three
                // segments across, or stacked for the second.
                for k in -1..=1 {
                    let k = k as f32;
                    let (c, size) = if i == 0 {
                        (b.center() + egui::vec2(6.0 * k, 0.0), egui::vec2(5.0, 8.0))
                    } else {
                        (b.center() + egui::vec2(0.0, 5.0 * k), egui::vec2(12.0, 4.0))
                    };
                    p.rect_filled(egui::Rect::from_center_size(c, size), 0.0, ink);
                }
            }
        }
    }

    /// A calculation box of `id`'s label over `r` with its pencil
    /// (*Définir…*, 26 px square) on its right.
    fn label_calc_box(&mut self, ui: &mut egui::Ui, doc: &Doc, id: u64, r: egui::Rect) {
        use crate::wpf;
        let cur = self
            .object(id)
            .and_then(|o| o.label.as_ref())
            .map(|l| super::objects::calc_text(doc, l))
            .unwrap_or_default();
        let buf = self.extra.calcs.entry((id, "label")).or_insert(cur);
        let changed = wpf::text_box(ui, r, buf, t("Specify Calculation"), true).changed();
        let text = buf.clone();
        let pen = egui::Rect::from_min_size(r.right_top(), egui::vec2(26.0, 26.0));
        let pencil = wpf::tool_button(
            ui,
            pen,
            t("Specify…"),
            true,
            [wpf::BG, crate::chrome::rgb(0xA3A3A3)],
            |p, r, ink| {
                let s = egui::Stroke::new(1.5, ink);
                p.line_segment(
                    [
                        r.left_bottom() + egui::vec2(4.0, -4.0),
                        r.right_top() + egui::vec2(-4.0, 4.0),
                    ],
                    s,
                );
            },
        );
        if pencil.clicked() {
            let to = (self.layout.table_occurrence & 0xFFF) as u32;
            self.controls.panel_calc = Some((id, (text.clone(), to, String::new())));
        }
        if changed {
            let tokens = if text.trim().is_empty() {
                Some(fmp12::save::text_literal_tokens(""))
            } else {
                super::objects::compile(doc, &text).ok()
            };
            if let Some(tokens) = tokens {
                self.touch("label");
                if let Some(o) = self.object_mut(id) {
                    o.label = Some(tokens);
                }
            }
        }
    }

    /// APP-09 v1.1 §2.5: « Configuration du bouton popover »: label
    /// styles, label, the side the popover opens on, the popover's title
    /// (a calculation), *Afficher barre de titre*, *Définir les
    /// déclencheurs de script…*.
    fn popover_panel(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some(id) = self.controls.popover else {
            return;
        };
        let pop = self
            .object(id)
            .filter(|o| o.kind == kind::POPOVER_BUTTON)
            .and_then(|o| o.popover);
        // VIS-97: 282 × 276 px.
        let open = self.panel(
            ctx,
            id,
            t("Popover Button Setup"),
            [282.0, 276.0],
            |d, ui, org| {
                use crate::wpf::{self, at};
                let lefts = [17.0, 60.0, 101.0, 142.0, 183.0, 224.0, 266.0];
                d.style_row(ui, doc, id, org, &lefts, 41.0);
                let mut label = d
                    .object(id)
                    .and_then(|o| o.text.clone())
                    .unwrap_or_default();
                wpf::text_box(
                    ui,
                    at(org, [17.0, 87.0, 249.0, 26.0]),
                    &mut label,
                    t("Label"),
                    true,
                );
                d.set_button_label(id, &label);
                // §2.5: left (selected in the test), right, top, bottom.
                let sides = ["Left", "Right", "Top", "Bottom"];
                Self::fixed_choices(
                    ui,
                    org,
                    &sides,
                    &[17.0, 79.0, 141.0, 203.0, 266.0],
                    133.0,
                    0,
                );
                if let Some(pop) = pop {
                    let mut shown = d.object(pop).is_some_and(super::title_bar_shown);
                    if shown {
                        d.label_calc_box(ui, doc, pop, at(org, [17.0, 171.0, 223.0, 26.0]));
                    }
                    let r = at(org, [17.0, 202.0, 132.0, 15.0]);
                    // The caption's own box, as WPF exposes it.
                    crate::chrome::region(
                        ui,
                        at(org, [37.0, 201.0, 112.0, 15.0]),
                        t("Show Title Bar"),
                    );
                    let before = shown;
                    wpf::check_in(ui, r, t("Show Title Bar"), true, &mut shown, true);
                    if shown != before {
                        d.touch("popover_title");
                        if let Some(x) = d.object_mut(pop) {
                            super::show_title_bar(x, shown, crate::i18n::tr("Popover"));
                        }
                    }
                }
                let r = at(org, [17.0, 229.0, 249.0, 26.0]);
                let caption = t("Set Script Triggers...");
                crate::chrome::region(ui, at(org, [51.0, 235.0, 182.0, 15.0]), caption);
                if wpf::button(ui, r, caption, true, false).clicked() {
                    d.sel = [id].into();
                    d.open_triggers();
                }
            },
        );
        if !open {
            self.controls.popover = None;
        }
    }

    /// VIS-77: « Configuration du panneau à volets », floating beside the
    /// slide control, no title bar: on a white box, the panel strip (+,
    /// −, « 1 de 3 », < >), *Activer balayage*, *Afficher pts de
    /// navigation* and the dots' size in points.
    fn slide_panel(&mut self, ctx: &egui::Context, doc: &Doc) {
        use crate::chrome::rgb;
        use crate::wpf::{self, at};
        let Some((sc, at_)) = self.controls.slide else {
            return;
        };
        let n = self.slide_panels(sc).len();
        if n == 0 {
            self.controls.slide = None;
            return;
        }
        let shown = at_.min(n - 1);
        let mut to = shown;
        let theme = doc.db.themes.iter().find(|t| t.number == self.layout.theme);
        let open = self.panel(
            ctx,
            sc,
            t("Slide Control Setup"),
            [261.0, 180.0],
            |d, ui, org| {
                let host = at(org, [10.0, 29.0, 241.0, 141.0]);
                ui.painter().rect_filled(host, 0.0, egui::Color32::WHITE);
                ui.painter().rect_stroke(
                    host,
                    0.0,
                    egui::Stroke::new(1.0, rgb(0xA3A3A3)),
                    egui::StrokeKind::Inside,
                );
                // The strip; each glyph as its own text box, as UI Automation
                // lists them.
                let strip = |ui: &egui::Ui,
                             r: [f32; 4],
                             glyph: &str,
                             name: &'static str,
                             on: bool,
                             label: [f32; 4]| {
                    let ink = if on { rgb(0x606060) } else { rgb(0xB4B4B4) };
                    let c = wpf::tool_button(
                        ui,
                        at(org, r),
                        t(name),
                        on,
                        [rgb(0xF0F1F1), rgb(0xA3A3A3)],
                        |p, r, _| {
                            let g = p.layout_no_wrap(glyph.into(), crate::chrome::font(12.0), ink);
                            p.galley((r.center() - g.size() / 2.0).round(), g, ink);
                        },
                    )
                    .clicked();
                    crate::chrome::region(ui, at(org, label), glyph);
                    c
                };
                if strip(
                    ui,
                    [21.0, 40.0, 27.0, 25.0],
                    "+",
                    "Add panel",
                    true,
                    [52.0, 46.0, 8.0, 15.0],
                ) {
                    d.set_slide_panels(sc, n + 1);
                    to = n;
                }
                // ponytail: − takes the last panel off while it is empty (as
                // the Inspector's count), not the one shown.
                if strip(
                    ui,
                    [46.0, 40.0, 26.0, 25.0],
                    "-",
                    "Remove panel",
                    n > 1,
                    [76.0, 46.0, 5.0, 15.0],
                ) {
                    d.set_slide_panels(sc, n - 1);
                }
                if strip(
                    ui,
                    [189.0, 40.0, 27.0, 25.0],
                    "<",
                    "Previous panel",
                    shown > 0,
                    [220.0, 46.0, 8.0, 15.0],
                ) {
                    to = shown - 1;
                }
                if strip(
                    ui,
                    [214.0, 40.0, 26.0, 25.0],
                    ">",
                    "Next panel",
                    shown + 1 < n,
                    [244.0, 46.0, 8.0, 15.0],
                ) {
                    to = shown + 1;
                }
                let of = format!("{} {} {n}", shown + 1, t("panel of"));
                crate::chrome::region(ui, at(org, [77.0, 40.0, 108.0, 25.0]), &of);
                let w = wpf::width(ui, &of);
                wpf::text(ui, org, (131.0 - w / 2.0).round(), 45.0, &of, wpf::INK);
                let Some(o) = d.object(sc).cloned() else {
                    return;
                };
                let mut flags = o.flags;
                for (bit, name, y, w) in [
                    (ly::slide::NO_SWIPE, "Enable swipe", 75.0, 107.0),
                    (ly::slide::NO_DOTS, "Show navigation dots", 96.0, 156.0),
                ] {
                    let mut on = flags & bit == 0;
                    if wpf::check_in(
                        ui,
                        at(org, [21.0, y, w, 16.0]),
                        t(name),
                        true,
                        &mut on,
                        true,
                    )
                    .changed()
                    {
                        flags ^= bit;
                    }
                }
                if flags != o.flags {
                    d.touch("slide_options");
                    if let Some(x) = d.object_mut(sc) {
                        x.flags = flags;
                    }
                }
                // The dots' size: a box with its spin arrows, then « pt ».
                let dots = flags & ly::slide::NO_DOTS == 0;
                let size = crate::look::resolve(theme, &ObjectStyle::parse(&o.style_raw)).dot;
                let buf = d
                    .extra
                    .calcs
                    .entry((sc, "dot_size"))
                    .or_insert_with(|| format!("{}", size.round()));
                let mut typed = buf.clone();
                let changed = wpf::text_box(
                    ui,
                    at(org, [21.0, 122.0, 49.0, 25.0]),
                    &mut typed,
                    crate::tr("Navigation dot size"),
                    dots,
                )
                .changed();
                *buf = typed.clone();
                let mut new = changed.then(|| typed.trim().parse::<f32>().ok()).flatten();
                for (name, y, h, step, up) in [
                    ("Increase", 122.0, 13.0, 1.0, true),
                    ("Decrease", 135.0, 12.0, -1.0, false),
                ] {
                    let r = at(org, [58.0, y, 12.0, h]);
                    let b = wpf::tool_button(
                        ui,
                        r,
                        name,
                        dots,
                        [egui::Color32::WHITE, egui::Color32::WHITE],
                        |p, r, ink| {
                            let (c, k) = (r.center(), if up { 1.0 } else { -1.0 });
                            let pts = vec![
                                c + egui::vec2(-3.0, 1.5 * k),
                                c + egui::vec2(3.0, 1.5 * k),
                                c + egui::vec2(0.0, -1.5 * k),
                            ];
                            p.add(egui::Shape::convex_polygon(pts, ink, egui::Stroke::NONE));
                        },
                    );
                    if b.clicked() {
                        new = Some(size.round() + step);
                    }
                }
                let r = at(org, [70.0, 121.0, 21.0, 25.0]);
                crate::chrome::region(ui, r, "pt");
                wpf::ink(ui, org, 75.0, 126.0, "pt", wpf::INK);
                if let Some(v) = new.filter(|v| (1.0..=100.0).contains(v)) {
                    d.extra
                        .calcs
                        .insert((sc, "dot_size"), format!("{}", v.round()));
                    d.set_dot_size(sc, v);
                }
            },
        );
        if open {
            self.controls.slide = Some((sc, to));
        } else {
            self.controls.slide = None;
            self.extra.calcs.remove(&(sc, "dot_size"));
        }
    }

    /// APP-09 v1.1 §2.5: « Configuration de la barre de boutons »:
    /// orientation, label styles, *Segment actif :*, the segment strip
    /// (+, −, « 1 sur 3 », ◀ ▶), the segment's label, type and *Action :*.
    fn bar_panel(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some((bar, at)) = self.controls.bar else {
            return;
        };
        let segs = self.segments(bar);
        if segs.is_empty() {
            self.controls.bar = None;
            return;
        }
        let at = at.min(segs.len() - 1);
        let seg = segs[at];
        let mut to = at;
        // VIS-98: 292 × 381 px.
        let open = self.panel(
            ctx,
            bar,
            t("Button Bar Setup"),
            [292.0, 381.0],
            |d, ui, org| {
                use crate::chrome::rgb;
                use crate::wpf;
                let at_ = |r: [f32; 4]| wpf::at(org, r);
                Self::fixed_choices(
                    ui,
                    org,
                    &["Horizontal", "Vertical"],
                    &[21.0, 51.0, 82.0],
                    41.0,
                    0,
                );
                let lefts = [90.0, 120.0, 150.0, 180.0, 210.0, 240.0, 271.0];
                d.style_row(ui, doc, seg, org, &lefts, 41.0);
                // *Segment actif :*, *Aucun* by default.
                let to_id = (d.layout.table_occurrence & 0xFFF) as u32;
                let table = doc.db.table_of(to_id).map_or(0, |t| t.id);
                let names: Vec<(u64, String)> = segs
                    .iter()
                    .filter_map(|s| d.object(*s))
                    .map(|s| {
                        let n = match &s.label {
                            Some(l) => doc.db.eval_tokens(l, table, to_id, None).to_text(),
                            None => s.text.clone().unwrap_or_default(),
                        };
                        (s.id, n)
                    })
                    .collect();
                let active = d.object(bar).and_then(|b| b.selected);
                wpf::text_in(
                    ui,
                    at_([21.0, 95.0, 79.0, 15.0]),
                    t("Active Segment:"),
                    t("Active Segment:"),
                    wpf::INK,
                );
                let shown = names
                    .iter()
                    .find(|n| Some(n.0) == active)
                    .map_or(t("None").to_string(), |n| n.1.clone());
                let mut items = vec![(None, t("None"), active.is_none())];
                items.extend(
                    names
                        .iter()
                        .map(|(id, n)| (Some(*id), n.as_str(), Some(*id) == active)),
                );
                let r = at_([135.0, 90.0, 136.0, 26.0]);
                if let Some(sel) = wpf::combo(ui, r, "bar_panel_active", &shown, true, &items)
                    && sel != active
                {
                    d.touch("bar_active");
                    if let Some(x) = d.object_mut(bar) {
                        x.selected = sel;
                    }
                }
                // The segment strip: +, −, « 1 sur 3 », ◀ ▶.
                let strip =
                    |ui: &egui::Ui, x: f32, w: f32, glyph: &str, name: &'static str, on: bool| {
                        let b = at_([x, 153.0, w, 26.0]);
                        let ink = if on { rgb(0x606060) } else { rgb(0xB4B4B4) };
                        wpf::tool_button(ui, b, t(name), on, [wpf::BG, rgb(0xC8C8C8)], |p, r, _| {
                            let g = p.layout_no_wrap(glyph.into(), crate::chrome::font(12.0), ink);
                            p.galley((r.center() - g.size() / 2.0).round(), g, ink);
                        })
                        .clicked()
                    };
                if strip(ui, 21.0, 30.0, "+", "Add segment", true) {
                    d.add_segment(bar);
                    to = d.segments(bar).len() - 1;
                }
                if strip(ui, 51.0, 31.0, "−", "Remove segment", segs.len() > 1) {
                    d.delete_segment(bar, seg);
                    to = at.saturating_sub(1);
                }
                let of = format!("{} {} {}", at + 1, t("of"), segs.len());
                let r = at_([123.0, 153.0, 47.0, 25.0]);
                ui.painter().rect_filled(r, 0.0, rgb(0xE5E5E5));
                crate::chrome::region(ui, r, &of);
                let w = wpf::width(ui, &of);
                wpf::text(ui, org, (146.5 - w / 2.0).round(), 158.0, &of, wpf::INK);
                if strip(ui, 211.0, 30.0, "◀", "Previous segment", at > 0) {
                    to = at - 1;
                }
                if strip(ui, 240.0, 31.0, "▶", "Next segment", at + 1 < segs.len()) {
                    to = at + 1;
                }
                d.label_calc_box(ui, doc, seg, at_([21.0, 214.0, 224.0, 26.0]));
                // 🔸 the other segment type (*Popover* expected).
                let button = t("Button");
                let r = at_([78.0, 261.0, 136.0, 26.0]);
                wpf::combo(
                    ui,
                    r,
                    "bar_panel_type",
                    button,
                    false,
                    &[((), button, true)],
                );
                let Some(o) = d.object(seg).cloned() else {
                    return;
                };
                let action = match &d.controls.script {
                    Some(s) if s.id == seg => ActionKind::Script,
                    _ => action_of(&o),
                };
                let name = |a: ActionKind| match a {
                    ActionKind::None => t("Do Nothing"),
                    ActionKind::Single => t("Single Step"),
                    ActionKind::Script => t("Perform Script"),
                };
                wpf::text_in(
                    ui,
                    at_([17.0, 299.0, 258.0, 15.0]),
                    t("Action:"),
                    t("Action:"),
                    wpf::INK,
                );
                let items: Vec<_> = [ActionKind::None, ActionKind::Single, ActionKind::Script]
                    .into_iter()
                    .map(|a| (a, name(a), a == action))
                    .collect();
                let r = at_([17.0, 324.0, 258.0, 26.0]);
                if let Some(picked) =
                    wpf::combo(ui, r, "bar_panel_action", name(action), true, &items)
                    && picked != action
                {
                    d.pick_action(&o, picked);
                }
            },
        );
        self.controls.bar = open.then_some((bar, to));
    }

    /// A button's label typed: its text and label calculation (none when
    /// empty); nothing when unchanged.
    fn set_button_label(&mut self, id: u64, label: &str) {
        if self
            .object(id)
            .and_then(|o| o.text.as_deref())
            .unwrap_or_default()
            == label
        {
            return;
        }
        self.touch("button_label");
        if let Some(x) = self.object_mut(id) {
            x.label = (!label.is_empty()).then(|| fmp12::save::text_literal_tokens(label));
            x.text = (!label.is_empty()).then(|| label.to_string());
        }
    }

    /// One of the six label styles: label only drops the icon; another
    /// keeps the icon (BaseCraft's placeholder when there is none) at that
    /// position.
    fn set_label_style(&mut self, doc: &Doc, id: u64, p: u32) {
        let Some(o) = self.object(id) else { return };
        let icon = match (p, o.icon) {
            (ly::icon_position::LABEL_ONLY, _) => None,
            (p, Some(i)) => Some(ly::Icon { position: p, ..i }),
            (p, None) => {
                let svg = fmstore::icons::import_svg(fmstore::icons::PLACEHOLDER_SVG).into_bytes();
                let picture = self.icon_picture(doc, fmstore::icons::DEFAULT_ICON_NAME, &svg);
                Some(ly::Icon {
                    picture,
                    size: 16,
                    position: p,
                })
            }
        };
        self.set_icon(id, icon);
    }

    /// *Action :* changed on button `o`: none at once; Perform Script and
    /// Single Step through their dialogs.
    fn pick_action(&mut self, o: &LayoutObject, picked: ActionKind) {
        let id = o.id;
        self.controls.script = None;
        self.controls.step = None;
        match picked {
            ActionKind::None => self.set_action(id, None),
            ActionKind::Script => {
                self.controls.script = Some(ScriptDlg {
                    id,
                    ..Default::default()
                })
            }
            ActionKind::Single => {
                let st = o.button.clone().filter(|s| s.id != 0);
                self.controls.step = Some(StepDlg {
                    id,
                    step: st.as_ref().map(|s| s.id),
                    st,
                    ..Default::default()
                })
            }
        }
    }

    fn script_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some(mut d) = self.controls.script.take() else {
            return;
        };
        let mut close = None;
        let scripts = self.extra.scripts.clone();
        let mut ops = Vec::new();
        let to = (self.layout.table_occurrence & 0xFFF) as u32;
        // VIS-30: « Définir le script », a 282 × 398 px client area.
        let shut = wpf::dialog(
            ctx,
            "specify_script",
            t("Specify Script"),
            [282.0, 398.0],
            |ui| {
                let o = wpf::origin(ui);
                let s = t("Select a script to perform in this file or in another specified file.");
                let shown = if i18n::french() {
                    "Sélectionnez un script à exécuter dans ce fichier
ou dans un autre fichier spécifié."
                } else {
                    s
                };
                wpf::para_lines(ui, wpf::at(o, [13.0, 37.0, 250.0, 30.0]), s, shown);
                let file = format!("{} (“{}.fmp12”)", t("Current File"), doc.name);
                let r = wpf::at(o, [11.0, 74.0, 258.0, 21.0]);
                wpf::combo(ui, r, "ss_file", &file, true, &[(0, file.as_str(), true)]);
                let r = wpf::at(o, [11.0, 102.0, 130.0, 21.0]);
                let all = t("Show All");
                wpf::combo(ui, r, "ss_filter", all, true, &[(0, all, true)]);
                chrome::glass(
                    ui.painter(),
                    wpf::at(o, [159.0, 105.0, 16.0, 16.0]),
                    chrome::rgb(0x666666),
                );
                let r = wpf::at(o, [176.0, 102.0, 93.0, 22.0]);
                wpf::text_box(ui, r, &mut d.search, t("Search"), true);
                let list = wpf::at(o, [11.0, 128.0, 258.0, 185.0]);
                wpf::list_box(ui, list, chrome::rgb(0x828790));
                chrome::region(ui, list, t("Scripts list"));
                let q = d.search.to_lowercase();
                let mut rows = ui.new_child(egui::UiBuilder::new().max_rect(list.shrink(1.0)));
                egui::ScrollArea::vertical()
                    .id_salt("ss_list")
                    .auto_shrink(false)
                    .show(&mut rows, |ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        ui.add_space(1.0);
                        for (sid, name) in
                            scripts.iter().filter(|s| s.1.to_lowercase().contains(&q))
                        {
                            let (r, _) = ui
                                .allocate_exact_size(egui::vec2(256.0, 20.0), egui::Sense::hover());
                            // Capture pixels with this row's text at y 132.
                            let o = r.min - egui::vec2(12.0, 130.0);
                            if d.script == Some(*sid) {
                                ui.painter().rect_filled(r, 0.0, chrome::rgb(0xCCE8FF));
                            }
                            let row = wpf::row(ui, r, sid);
                            script_icon(ui.painter(), wpf::at(o, [35.0, 132.0, 16.0, 16.0]));
                            let tx = wpf::text(ui, o, 53.0, 132.0, name, wpf::ROW_INK);
                            if row.clicked() || tx.clicked() {
                                d.script = Some(*sid);
                            }
                        }
                    });
                let plus = wpf::button(ui, wpf::at(o, [11.0, 313.0, 22.0, 22.0]), "+", true, false);
                if plus.on_hover_text(t("New Script")).clicked() {
                    ops.push(ScriptOp::New {
                        steps: Vec::new(),
                        button: None,
                    });
                }
                let r = wpf::at(o, [34.0, 313.0, 22.0, 22.0]);
                let minus = wpf::button(ui, r, "−", d.script.is_some(), false);
                if minus.on_hover_text(t("Delete Script")).clicked()
                    && let Some(s) = d.script.take()
                {
                    ops.push(ScriptOp::Delete(s));
                }
                // 🔸 APP-09 names an options button but not what it does: it
                // opens nothing.
                let r = wpf::at(o, [56.0, 313.0, 34.0, 22.0]);
                wpf::tool_button(
                    ui,
                    r,
                    "Action ⚙ ▾",
                    true,
                    [chrome::rgb(0xDDDDDD), chrome::rgb(0x707070)],
                    |p, r, c| {
                        let g = r.left_center() + egui::vec2(11.0, 0.0);
                        p.circle_stroke(g, 3.5, egui::Stroke::new(2.0, c));
                        chrome::arrow(p, r.right_center() - egui::vec2(9.0, -1.0), 7.0, c);
                    },
                );
                wpf::text(
                    ui,
                    o,
                    11.0,
                    344.0,
                    t("Optional script parameter:"),
                    wpf::INK,
                );
                let r = wpf::at(o, [11.0, 362.0, 177.0, 22.0]);
                wpf::text_box(ui, r, &mut d.param, t("Parameter"), true);
                let r = wpf::at(o, [194.0, 362.0, 75.0, 22.0]);
                if wpf::button(ui, r, t("Edit…"), true, false).clicked() {
                    d.calc = Some((d.param.clone(), to, String::new()));
                }
                if let Some(e) = &d.error {
                    let r = wpf::at(o, [11.0, 386.0, 258.0, 9.0]);
                    ui.painter().text(
                        r.left_center(),
                        egui::Align2::LEFT_CENTER,
                        e,
                        chrome::font(9.0),
                        egui::Color32::RED,
                    );
                }
                let r = wpf::at(o, [113.0, 395.0, 75.0, 22.0]);
                if wpf::button(ui, r, "OK", d.script.is_some(), false).clicked() {
                    close = Some(true);
                }
                let r = wpf::at(o, [194.0, 395.0, 75.0, 22.0]);
                if wpf::button(ui, r, t("Cancel"), true, true).clicked() {
                    close = Some(false);
                }
            },
        );
        self.controls.script_ops.extend(ops);
        if shut {
            close = Some(false);
        }
        if let Some(text) = calc_dialog(ctx, doc, &mut d.calc) {
            d.param = text;
        }
        match close {
            Some(true) => {
                let Some(s) = d.script else { return };
                let mut step = fmp12::scripts::targeted_step(step_id::PERFORM_SCRIPT, s);
                // A script chosen again keeps the « current script » option.
                if let Some(old) = self
                    .object(d.id)
                    .and_then(|o| o.button.as_ref())
                    .filter(|b| b.id == step_id::PERFORM_SCRIPT)
                {
                    step.arg = old.arg;
                }
                let parameter = if d.param.trim().is_empty() {
                    None
                } else {
                    match super::objects::compile(doc, &d.param) {
                        Ok(c) => Some(fmp12::scripts::Calc(c)),
                        Err(e) => {
                            d.error = Some(e);
                            self.controls.script = Some(d);
                            return;
                        }
                    }
                };
                step.params = StepParams::PerformScript {
                    script: Some(s),
                    parameter,
                };
                self.set_action(d.id, Some(step));
            }
            // Annuler: the action goes back to none.
            Some(false) => self.set_action(d.id, None),
            None => self.controls.script = Some(d),
        }
    }

    fn step_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some(mut d) = self.controls.step.take() else {
            return;
        };
        let mut close = None;
        let mut convert = false;
        let fr = i18n::french();
        let scripts = self.extra.scripts.clone();
        let mut steps: Vec<(u16, &'static str)> = (1..=255u16)
            .filter_map(|i| Some((i, crate::workspace::step_label(i)?)))
            .collect();
        if d.by_name {
            steps.sort_by_key(|s| s.1.to_lowercase());
        }
        egui::Modal::new(egui::Id::NULL.with("button_action")).show(ctx, |ui| {
            ui.set_min_width(560.0);
            ui.set_max_width(640.0);
            ui.heading(t("Button Action"));
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(300.0);
                    let r = ui.add(
                        egui::TextEdit::singleline(&mut d.typed)
                            .hint_text(t("Type a step or choose one from the list."))
                            .desired_width(280.0),
                    );
                    if r.changed()
                        && let Some(s) = steps
                            .iter()
                            .find(|s| s.1.eq_ignore_ascii_case(d.typed.trim()))
                    {
                        d.step = Some(s.0);
                    }
                    // A step chosen anew starts with its default options.
                    if d.st.as_ref().map(|s| s.id) != d.step {
                        d.st = d.step.map(Step::new);
                        d.ed.reset();
                    }
                    if let Some(st) = d.st.as_mut() {
                        let names = script::text::Names {
                            db: &doc.db,
                            scripts: &[],
                        };
                        ui.label(script::text::step_text_in(st, &names, fr));
                        ui.separator();
                        d.ed.ui(ui, st, doc, &scripts);
                    }
                });
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        ui.strong(t("Steps"));
                        ui.toggle_value(&mut d.by_name, "A→Z")
                            .on_hover_text(t("Sort by name"));
                    });
                    let q = d.typed.trim().to_lowercase();
                    egui::ScrollArea::vertical()
                        .id_salt("ba_steps")
                        .max_height(260.0)
                        .show(ui, |ui| {
                            for (id, name) in steps
                                .iter()
                                .filter(|s| q.is_empty() || s.1.to_lowercase().contains(&q))
                            {
                                if ui.selectable_label(d.step == Some(*id), *name).clicked() {
                                    d.step = Some(*id);
                                }
                            }
                        });
                });
            });
            ui.horizontal(|ui| {
                convert = ui
                    .add_enabled(d.st.is_some(), egui::Button::new(t("Convert to Script…")))
                    .clicked();
                if ui
                    .add_enabled(d.step.is_some(), egui::Button::new("OK"))
                    .clicked()
                {
                    close = Some(true);
                }
                if ui.button(t("Cancel")).clicked() {
                    close = Some(false);
                }
            });
        });
        if let Some(st) = d.st.as_mut() {
            d.ed.calc_dialog(ctx, doc, st);
        }
        if convert && let Some(st) = d.st.take() {
            self.controls.script_ops.push(ScriptOp::New {
                steps: vec![st],
                button: Some(d.id),
            });
            return;
        }
        match close {
            Some(true) => {
                if d.st.is_some() {
                    self.set_action(d.id, d.st);
                }
            }
            Some(false) => {}
            None => self.controls.step = Some(d),
        }
    }

    fn tab_dialog(&mut self, ctx: &egui::Context, doc: &Doc) {
        let Some(mut d) = self.controls.tabs.take() else {
            return;
        };
        let mut close = None;
        let mut drop = None;
        // VIS-47: a 489 × 386 px client area.
        let to = (self.layout.table_occurrence & 0xFFF) as u32;
        let title = t("Tab Control Setup");
        let shut = wpf::dialog(ctx, "tab_setup", title, [489.0, 386.0], |ui| {
            use wpf::{INK, at};
            let o = wpf::origin(ui);
            wpf::text(ui, o, 11.0, 42.0, t("Tabs"), INK);
            // The tabs: rows 20 px, each with its ⬍ handle.
            let list = at(o, [11.0, 61.0, 237.0, 231.0]);
            wpf::list_box(ui, list, chrome::rgb(0x828790));
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(list.shrink(1.0)));
            egui::ScrollArea::vertical()
                .id_salt("tab_list")
                .auto_shrink(false)
                .show(&mut child, |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.add_space(1.0);
                    let top = ui.cursor().top();
                    for i in 0..d.tabs.len() {
                        let shown = as_calc(&d.tabs[i].1);
                        let size = egui::vec2(list.width() - 2.0, 20.0);
                        let (rr, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        if d.sel == Some(i) {
                            ui.painter().rect_filled(rr, 0.0, chrome::rgb(0xCCE8FF));
                        }
                        let grip = egui::Rect::from_min_size(
                            rr.min + egui::vec2(2.0, 2.0),
                            egui::vec2(16.0, 16.0),
                        );
                        wpf::handle(ui, grip, chrome::rgb(0x606060));
                        let dragged = ui.interact(
                            grip,
                            ui.scope_id().with(("tab_drag", i)),
                            egui::Sense::drag(),
                        );
                        if dragged.drag_stopped()
                            && let Some(y) = ui.ctx().pointer_interact_pos().map(|p| p.y)
                        {
                            let to = ((y - top) / 20.0).floor().max(0.0) as usize;
                            drop = Some((i, to.min(d.tabs.len() - 1)));
                        }
                        let tr = egui::Rect::from_min_size(
                            rr.min + egui::vec2(22.0, 2.0),
                            egui::vec2(list.width() - 40.0, 15.0),
                        );
                        let hits = [
                            wpf::row(ui, rr, ("tab_row", i)),
                            wpf::cell(ui, tr, list.width() - 40.0, &shown, wpf::ROW_INK),
                        ];
                        if hits.iter().any(|h| h.clicked()) {
                            d.sel = Some(i);
                            d.name = shown.clone();
                            d.shown = shown;
                        }
                    }
                });
            wpf::text(ui, o, 278.0, 42.0, t("Default Front Tab"), INK);
            let names: Vec<String> = d.tabs.iter().map(|x| as_calc(&x.1)).collect();
            let items: Vec<_> = names
                .iter()
                .enumerate()
                .map(|(i, n)| (i, n.as_str(), i == d.front))
                .collect();
            let cur = names.get(d.front).cloned().unwrap_or_default();
            let r = at(o, [278.0, 61.0, 199.0, 21.0]);
            if let Some(i) = wpf::combo(ui, r, "tab_front", &cur, !d.tabs.is_empty(), &items) {
                d.front = i;
            }
            if d.tabs.is_empty() {
                wpf::region(ui, r, t("Default front tab list"));
            }
            wpf::text(ui, o, 278.0, 99.0, t("Tab Justification"), INK);
            let just = ["Left", "Center", "Right", "Full"];
            let items: Vec<_> = just
                .iter()
                .enumerate()
                .map(|(i, n)| (i, t(n), i == d.justify))
                .collect();
            let r = at(o, [278.0, 118.0, 199.0, 21.0]);
            if let Some(i) = wpf::combo(ui, r, "tab_justify", t(just[d.justify]), true, &items) {
                d.justify = i;
            }
            wpf::text(ui, o, 278.0, 159.0, t("Tab Width"), INK);
            let widths = [
                "Label Width",
                "Label Width + Margin of:",
                "Width of Widest Label",
                "Minimum of:",
                "Fixed Width of:",
            ];
            let items: Vec<_> = widths
                .iter()
                .enumerate()
                .map(|(i, n)| (i, t(n), i == d.width))
                .collect();
            let r = at(o, [278.0, 178.0, 199.0, 21.0]);
            if let Some(i) = wpf::combo(ui, r, "tab_width", t(widths[d.width]), true, &items) {
                d.width = i;
            }
            // 🔸 the value and its unit: hidden in VIS-47, placed below.
            if matches!(d.width, 1 | 3 | 4) {
                let r = at(o, [278.0, 208.0, 60.0, 22.0]);
                wpf::text_box(ui, r, &mut d.value, t("Tab Width"), true);
                let items: Vec<_> = UNITS
                    .iter()
                    .enumerate()
                    .map(|(i, u)| (i, t(u.0), i == d.unit))
                    .collect();
                let r = at(o, [344.0, 208.0, 133.0, 21.0]);
                if let Some(i) = wpf::combo(ui, r, "tab_unit", t(UNITS[d.unit].0), true, &items) {
                    d.unit = i;
                }
            }
            let r = at(o, [279.0, 246.0, 201.0, 15.0]);
            wpf::check_in(
                ui,
                r,
                t("Tabs share single style"),
                true,
                &mut d.share,
                true,
            );
            wpf::text(ui, o, 11.0, 296.0, t("Tab Name"), INK);
            // The name box has the focus (until something else takes it).
            let r = at(o, [11.0, 313.0, 151.0, 22.0]);
            let name = wpf::text_box(ui, r, &mut d.name, t("Tab Name"), true);
            if ui.ctx().memory(|m| m.focused().is_none()) {
                name.request_focus();
            }
            let b = |x: f32, y: f32| at(o, [x, y, 75.0, 22.0]);
            if wpf::button(ui, b(173.0, 313.0), t("Specify…"), true, false).clicked() {
                d.calc = Some((d.name.clone(), to, String::new()));
            }
            if wpf::button(ui, b(11.0, 342.0), t("Create"), true, false).clicked() {
                d.tabs.push((None, from_calc(&d.name)));
                d.sel = Some(d.tabs.len() - 1);
                d.shown = d.name.clone();
            }
            let renamable = d.sel.is_some() && d.name != d.shown;
            if wpf::button(ui, b(92.0, 342.0), t("Rename"), renamable, false).clicked()
                && let Some(i) = d.sel
            {
                d.tabs[i].1 = from_calc(&d.name);
                d.shown = d.name.clone();
            }
            // 🔸 a tab holding objects goes without a question too.
            if wpf::button(ui, b(173.0, 342.0), t("Delete"), d.sel.is_some(), false).clicked()
                && let Some(i) = d.sel
            {
                d.tabs.remove(i);
                d.sel = None;
                d.front = d.front.min(d.tabs.len().saturating_sub(1));
            }
            if wpf::button(ui, b(320.0, 382.0), "OK", !d.tabs.is_empty(), false).clicked() {
                close = Some(true);
            }
            if wpf::button(ui, b(401.0, 382.0), t("Cancel"), true, true).clicked() {
                close = Some(false);
            }
        });
        if shut {
            close = Some(false);
        }
        if let Some((from, to)) = drop
            && from != to
            && from < d.tabs.len()
        {
            let x = d.tabs.remove(from);
            d.tabs.insert(to.min(d.tabs.len()), x);
            d.sel = Some(to.min(d.tabs.len() - 1));
        }
        if let Some(text) = calc_dialog(ctx, doc, &mut d.calc) {
            d.name = text;
        }
        match close {
            Some(true) => self.apply_tabs(&d),
            Some(false) => {}
            None => self.controls.tabs = Some(d),
        }
    }
}

/// *Indiquer le calcul* over a text box (the Script Workspace's
/// calculation editor); the text when OK was pressed.
/// A script's icon in its 16 px square (BaseCraft's drawing): a scroll.
fn script_icon(p: &egui::Painter, r: egui::Rect) {
    let s = egui::Stroke::new(1.0, chrome::rgb(0x8C959D));
    let b = egui::Rect::from_min_max(r.min + egui::vec2(4.0, 2.0), r.max - egui::vec2(3.0, 2.0));
    p.rect_stroke(b, 1.5, s, egui::StrokeKind::Inside);
    for i in 0..3 {
        let y = b.top() + 3.5 + 2.5 * i as f32;
        p.hline(b.left() + 2.0..=b.right() - 2.0, y, s);
    }
}

pub(super) fn calc_dialog(
    ctx: &egui::Context,
    doc: &Doc,
    c: &mut Option<CalcEdit>,
) -> Option<String> {
    calc_dialog_titled(ctx, doc, c, t("Specify Calculation"), None, None)
}

/// LAY-09 v1.12 §2.1.5: the result types of a layout calculation's
/// « Calcul » (no *Conteneur*).
pub(crate) const RESULT_TYPES: [(&str, &str); 5] = [
    ("Texte", "Text"),
    ("Nombre", "Number"),
    ("Date", "Date"),
    ("Heure", "Time"),
    ("Horodatage", "Timestamp"),
];

/// [`calc_dialog`] under `title`, with `note` above the formula (LAY-09
/// v1.11 §2.1.4's « Calcul »), and with `result` its « Le résultat du
/// calcul est » list ([`RESULT_TYPES`], v1.12 §2.1.5).
pub(super) fn calc_dialog_titled(
    ctx: &egui::Context,
    doc: &Doc,
    c: &mut Option<CalcEdit>,
    title: &str,
    note: Option<&str>,
    result: Option<&mut usize>,
) -> Option<String> {
    let (text, to, search) = c.as_mut()?;
    let mut close = None;
    egui::Modal::new(egui::Id::NULL.with("controls_calc")).show(ctx, |ui| {
        ui.set_min_width(560.0);
        ui.set_max_width(640.0);
        ui.heading(title);
        if let Some(n) = note {
            ui.label(n);
        }
        crate::workspace::calc_editor(ui, &doc.db, to, search, text);
        if let Some(r) = result {
            let name = |i: usize| {
                let (fr, en) = RESULT_TYPES[i];
                if crate::i18n::french() { fr } else { en }
            };
            ui.horizontal(|ui| {
                let label = if crate::i18n::french() {
                    "Le résultat du calcul est"
                } else {
                    "Calculation result is"
                };
                ui.label(label);
                egui::ComboBox::from_id_salt("calc_result")
                    .selected_text(name(*r))
                    .show_ui(ui, |ui| {
                        for i in 0..RESULT_TYPES.len() {
                            ui.selectable_value(r, i, name(i));
                        }
                    });
            });
        }
        ui.horizontal(|ui| {
            if ui.button("OK").clicked() {
                close = Some(true);
            }
            if ui.button(t("Cancel")).clicked() {
                close = Some(false);
            }
        });
    });
    match close {
        Some(true) => c.take().map(|x| x.0),
        Some(false) => {
            *c = None;
            None
        }
        None => None,
    }
}

/// Label style `i`'s miniature (VIS-16) in button `b`: « Lorem » and a
/// square for the icon, blue when `on`.
fn style_face(p: &egui::Painter, b: egui::Rect, i: usize, on: bool) {
    use crate::chrome::rgb;
    p.rect_stroke(
        b,
        0.0,
        egui::Stroke::new(1.0, rgb(0xC8C8C8)),
        egui::StrokeKind::Inside,
    );
    let ink = if on { rgb(0x70ADFC) } else { rgb(0x797979) };
    // Small: 8 px alone, 6 px beside an icon.
    let px = if i == 0 { 8.0 } else { 6.0 };
    let word = p.layout_no_wrap("Lorem".into(), crate::chrome::font(px), ink);
    let (ww, wh) = (word.size().x, word.size().y);
    let side = if i == 1 { 9.0 } else { 6.0 };
    let sq = |c: egui::Pos2| egui::Rect::from_center_size(c, egui::vec2(side, side));
    let cc = b.center();
    let (icon, text) = match i {
        0 => (None, Some(cc - egui::vec2(ww, wh) / 2.0)),
        1 => (Some(sq(cc)), None),
        2 => (
            Some(sq(cc - egui::vec2(0.0, 4.0))),
            Some(cc + egui::vec2(-ww / 2.0, 0.0)),
        ),
        3 => (
            Some(sq(cc + egui::vec2(0.0, 4.0))),
            Some(cc - egui::vec2(ww / 2.0, wh)),
        ),
        4 => (
            Some(sq(cc - egui::vec2(ww / 2.0 + 2.0, 0.0))),
            Some(cc + egui::vec2(-ww / 2.0 + 4.0, -wh / 2.0)),
        ),
        _ => (
            Some(sq(cc + egui::vec2(ww / 2.0 + 2.0, 0.0))),
            Some(cc - egui::vec2(ww / 2.0 + 4.0, wh / 2.0)),
        ),
    };
    if let Some(q) = icon {
        p.rect_filled(q, 0.0, ink);
    }
    if let Some(at) = text {
        p.galley(at.round(), word, ink);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use crate::App;
    use crate::design::Tool;
    use crate::manage_layouts::tests::{click, ml};
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};

    /// `ml` in Layout mode on fnd, in French.
    fn layout_mode() -> Harness<'static, App> {
        let mut h = ml();
        h.state_mut().enter_layout();
        h.run_steps(3);
        h
    }

    fn ds<'a>(h: &'a mut Harness<'_, App>) -> &'a mut Designer {
        h.state_mut().designer.as_mut().unwrap()
    }

    fn ds_ref<'a>(h: &'a Harness<'_, App>) -> &'a Designer {
        h.state().designer.as_ref().unwrap()
    }

    /// Draws `tool` over a rectangle, as a drag on the layout would.
    fn draw(h: &mut Harness<'_, App>, tool: Tool) {
        let d = ds(h);
        d.tool = tool;
        d.create(egui::pos2(40.0, 60.0), egui::pos2(400.0, 280.0));
        h.run_steps(3);
    }

    fn has_combo(h: &Harness<'_, App>, value: &str) -> bool {
        h.get_all_by_role(egui::accesskit::Role::ComboBox)
            .any(|n| n.accesskit_node().value().as_deref() == Some(value))
    }

    /// Opens the drop-down showing `value`.
    fn combo(h: &mut Harness<'_, App>, value: &str) {
        h.get_all_by_role(egui::accesskit::Role::ComboBox)
            .find(|n| n.accesskit_node().value().as_deref() == Some(value))
            .unwrap()
            .click();
        h.run_steps(3);
    }

    fn enabled(h: &Harness<'_, App>, label: &str) -> bool {
        !h.get_all_by_label(label)
            .last()
            .unwrap()
            .accesskit_node()
            .is_disabled()
    }

    fn tab_dlg<'a>(h: &'a mut Harness<'_, App>) -> &'a mut TabDlg {
        ds(h).controls.tabs.as_mut().unwrap()
    }

    /// APP-09 B01–B04: the button popover, Définir le script, Bouton Action.
    #[test]
    fn app09_button_setup() {
        let mut h = layout_mode();
        // B01: the button at once, no action, its popover.
        draw(&mut h, Tool::Button);
        let id = ds_ref(&h).controls.button.unwrap();
        let b = ds_ref(&h).object(id).unwrap();
        assert_eq!((b.kind, b.button.is_none()), (kind::BUTTON, true));
        h.get_by_label("Configuration du bouton");
        assert_eq!(ds(&mut h).undo_steps().0, Some(Action::New));
        // B02: the Action list.
        combo(&mut h, "Aucune action");
        for n in ["Aucune action", "Action unique", "Exécuter script"] {
            h.get_all_by_label(n).next().unwrap();
        }
        // B03: Exécuter script: OK greyed (no script); Annuler: no action.
        click(&mut h, "Exécuter script");
        h.get_by_label("Définir le script");
        h.get_by_label(
            "Sélectionnez un script à exécuter dans ce fichier ou dans un autre fichier spécifié.",
        );
        h.get_by_label("Paramètre de script facultatif :");
        assert!(!enabled(&h, "OK"));
        click(&mut h, "Annuler");
        assert!(ds_ref(&h).controls.script.is_none());
        assert!(ds_ref(&h).object(id).unwrap().button.is_none());
        assert!(has_combo(&h, "Aucune action"));
        // B04: Action unique: one step from the Actions list.
        combo(&mut h, "Aucune action");
        click(&mut h, "Action unique");
        h.get_by_label("Bouton Action");
        h.get_by_label("Actions");
        assert!(!enabled(&h, "Convertir en script…"));
        click(&mut h, "Nouvel enreg./requête");
        click(&mut h, "OK");
        let b = ds_ref(&h).object(id).unwrap();
        assert_eq!(b.button.as_ref().map(|s| s.id), Some(7));
        assert_eq!(ds(&mut h).undo_steps().0, Some(Action::Format));
        // The label and a style with an icon.
        click(&mut h, "Icône à droite du libellé");
        let b = ds_ref(&h).object(id).unwrap();
        assert_eq!(b.icon.map(|i| i.position), Some(ly::icon_position::RIGHT));
        // Format › Button Setup… for the selected button.
        ds(&mut h).controls.button = None;
        assert!(ds_ref(&h).can_button_setup());
        ds(&mut h).open_button_setup_selected();
        assert_eq!(ds_ref(&h).controls.button, Some(id));
        i18n::set_french(None);
    }

    /// File › Save's bytes, opened again.
    fn reopened(h: &mut Harness<'_, App>) -> Harness<'static, App> {
        let app = h.state_mut();
        if let (Some(ds), Some(d)) = (app.designer.as_mut(), app.doc.as_mut()) {
            ds.apply(d);
        }
        let scripts = app.engine.as_ref().map(|e| e.scripts.clone());
        let b = crate::saved_bytes(app.doc.as_ref().unwrap(), scripts.as_deref()).unwrap();
        let mut back = App::default();
        back.open("ml".into(), b);
        let mut h = crate::ui_tests::harness_for(back);
        h.run_steps(3);
        h
    }

    /// The button `id` of the layout the designer shows, as `h` holds it.
    fn button_of(h: &Harness<'_, App>, layout: u32, id: u64) -> Step {
        let d = h.state().doc.as_ref().unwrap();
        let l = d.db.layouts.iter().find(|l| l.id == layout).unwrap();
        let o = l.objects.iter().find(|o| o.id == id).unwrap();
        o.button.clone().unwrap()
    }

    /// *Définir le script*: + makes a script and selects it; a parameter;
    /// saved, reopened, the button runs the script with it. − deletes.
    #[test]
    fn script_button_parameter_is_saved_and_runs() {
        let mut h = layout_mode();
        draw(&mut h, Tool::Button);
        let id = ds_ref(&h).controls.button.unwrap();
        let layout = ds_ref(&h).layout.id;
        combo(&mut h, "Aucune action");
        click(&mut h, "Exécuter script");
        assert!(!enabled(&h, "−"));
        click(&mut h, "+");
        let sid = ds_ref(&h).controls.script.as_ref().unwrap().script.unwrap();
        h.run_steps(2);
        h.get_by_label("Nouveau script");
        assert!(enabled(&h, "−"));
        // The script sets $$p to its parameter.
        let doc = h.state().doc.as_ref().unwrap();
        let get = crate::design::objects::compile(doc, "Get ( ScriptParameter )").unwrap();
        let mut sv = Step::new(step_id::SET_VARIABLE);
        sv.params = StepParams::SetVariable {
            name: "$$p".into(),
            value: Some(fmp12::scripts::Calc(get)),
            repetition: None,
        };
        let e = h.state_mut().engine.as_mut().unwrap();
        e.scripts.iter_mut().find(|s| s.id == sid).unwrap().steps = vec![sv];
        ds(&mut h).controls.script.as_mut().unwrap().param = "\"abc\"".into();
        click(&mut h, "OK");
        let step = ds_ref(&h).object(id).unwrap().button.clone().unwrap();
        assert!(matches!(
            step.params,
            StepParams::PerformScript {
                script: Some(s),
                parameter: Some(_),
            } if s == sid
        ));

        let mut back = reopened(&mut h);
        let step = button_of(&back, layout, id);
        let StepParams::PerformScript {
            script: Some(s),
            parameter: Some(p),
        } = &step.params
        else {
            panic!("{:?}", step.params);
        };
        assert_eq!(*s, sid);
        let doc = back.state().doc.as_ref().unwrap();
        assert_eq!(crate::design::objects::calc_text(doc, &p.0), "\"abc\"");
        back.state_mut()
            .start_run(false, |e, host| e.start_step(host, &step));
        back.run_steps(2);
        let g = &back.state().engine.as_ref().unwrap().session.globals;
        assert_eq!(
            g.get(&("$$p".into(), 1)).map(|v| v.to_text()),
            Some("abc".into())
        );

        // −: the selected script goes.
        ds(&mut h).controls.script = Some(ScriptDlg {
            id,
            script: Some(sid),
            ..Default::default()
        });
        h.run_steps(2);
        click(&mut h, "−");
        let e = h.state().engine.as_ref().unwrap();
        assert!(e.scripts.iter().all(|s| s.id != sid));
        assert!(
            ds_ref(&h)
                .controls
                .script
                .as_ref()
                .unwrap()
                .script
                .is_none()
        );
        i18n::set_french(None);
    }

    /// LAY-02 v1.14 §2.5 X31–X33 through the panel: Exécuter script sets
    /// « Suspendre » (16.3.2 = 4, flags `0040`); *Options* (collapsed)
    /// changes it to « Interrompre » and clears the hand cursor; saved and
    /// reopened, the option stays; copied, `<CurrentScript value="Halt">`;
    /// pasted back, the same option with flag `0002` added.
    #[test]
    fn button_current_script_option() {
        let mut h = layout_mode();
        draw(&mut h, Tool::Button);
        let id = ds_ref(&h).controls.button.unwrap();
        let layout = ds_ref(&h).layout.id;
        combo(&mut h, "Aucune action");
        click(&mut h, "Exécuter script");
        click(&mut h, "+");
        h.run_steps(2);
        click(&mut h, "OK");
        let b = ds_ref(&h).object(id).unwrap().button.clone().unwrap();
        assert_eq!((b.arg, b.options), (4, 0x40), "X33");
        // *Options* starts collapsed.
        assert!(!has_combo(&h, "Suspendre le script actif"));
        click(&mut h, "Options");
        combo(&mut h, "Suspendre le script actif");
        for n in [
            "Interrompre le script actif",
            "Quitter le script actif",
            "Reprendre le script actif",
        ] {
            h.get_all_by_label(n).next().unwrap();
        }
        click(&mut h, "Interrompre le script actif");
        let b = ds_ref(&h).object(id).unwrap();
        assert_eq!(b.button.as_ref().unwrap().arg, 1);
        assert_eq!(ds(&mut h).undo_steps().0, Some(Action::Format));
        click(&mut h, "Transformer en curseur main sur le bouton");
        assert!(ds_ref(&h).object(id).unwrap().arrow_cursor);

        let mut back = reopened(&mut h);
        i18n::set_french(Some(true));
        assert_eq!(button_of(&back, layout, id).arg, 1);
        back.state_mut().enter_layout();
        back.run_steps(3);
        let _one = crate::fmclip::tests::ONE.lock();
        let app = back.state_mut();
        let (ds, d) = (app.designer.as_mut().unwrap(), app.doc.as_ref().unwrap());
        ds.select([id]);
        crate::fmclip::copy_layout(ds, d, None);
        let xml = crate::fmclip::snippet(None).unwrap();
        assert!(xml.contains("<CurrentScript value=\"Halt\">"), "X31 {xml}");
        let before: Vec<u64> = ds.layout.objects.iter().map(|o| o.id).collect();
        assert_eq!(crate::fmclip::paste_layout(ds, d, &xml), 1);
        let n = ds
            .layout
            .objects
            .iter()
            .find(|o| !before.contains(&o.id))
            .unwrap();
        let s = n.button.as_ref().unwrap();
        assert_eq!(
            (n.kind, s.id, s.arg, s.options),
            (kind::BUTTON, 1, 1, 0x42),
            "X32"
        );
        i18n::set_french(None);
    }

    /// LAY-02 v1.14 §2.5: a text object given an action is a grouped
    /// button; its panel shows only *Action :*.
    #[test]
    fn text_object_becomes_grouped_button() {
        let mut h = layout_mode();
        draw(&mut h, Tool::Text);
        ds(&mut h).end_text_edit();
        h.run_steps(2);
        let id = *ds_ref(&h).sel.iter().next().unwrap();
        assert_eq!(ds_ref(&h).object(id).unwrap().kind, kind::TEXT);
        assert!(ds_ref(&h).can_button_setup());
        ds(&mut h).open_button_setup_selected();
        h.run_steps(3);
        h.get_by_label("Il s'agit d'un bouton regroupé. Seule son action peut être modifiée.");
        assert!(h.query_by_label("Libellé seul").is_none());
        assert!(h.query_by_label("Libellé").is_none());
        combo(&mut h, "Aucune action");
        click(&mut h, "Action unique");
        ds(&mut h).controls.step.as_mut().unwrap().step = Some(step_id::NEW_RECORD);
        h.run_steps(3);
        click(&mut h, "OK");
        let o = ds_ref(&h).object(id).unwrap();
        assert_eq!(
            (o.kind, o.button.as_ref().map(|s| s.id)),
            (kind::TEXT, Some(7))
        );
        assert!(has_combo(&h, "Action unique"));
        h.get_by_label("Il s'agit d'un bouton regroupé. Seule son action peut être modifiée.");
        i18n::set_french(None);
    }

    /// LAY-02 v1.14 §2.5: a Perform Script button clicked while a script
    /// is paused: 1 halts it, 2 exits it, 3 resumes it after the button's
    /// script, 4 leaves it paused.
    #[test]
    fn button_current_script_option_runs() {
        use fmp12::scripts::{Calc, Script};
        let mut h = ml();
        let doc = h.state().doc.as_ref().unwrap();
        let set = |src: &str| {
            let c = crate::design::objects::compile(doc, src).unwrap();
            let mut s = Step::new(step_id::SET_VARIABLE);
            s.params = StepParams::SetVariable {
                name: "$$l".into(),
                value: Some(Calc(c)),
                repetition: None,
            };
            s
        };
        let script = |id: u32, steps: Vec<Step>| Script {
            id,
            name: format!("s{id}"),
            options: 0,
            steps,
        };
        let paused = script(
            9001,
            vec![
                set("$$l & \"p\""),
                Step::new(step_id::PAUSE_RESUME),
                set("$$l & \"q\""),
            ],
        );
        let button = script(9002, vec![set("$$l & \"b\"")]);
        for (opt, want, still) in [
            (1, "pb", false),
            (2, "pb", false),
            (3, "pbq", false),
            (4, "pb", true),
        ] {
            let app = h.state_mut();
            let e = app.engine.as_mut().unwrap();
            e.scripts = vec![paused.clone(), button.clone()];
            e.session.globals.clear();
            app.active = None;
            app.start_run(false, |e, h| e.start(h, 9001, None));
            assert!(app.active.is_some(), "{opt}: paused");
            let mut step = fmp12::scripts::targeted_step(step_id::PERFORM_SCRIPT, 9002);
            step.params = StepParams::PerformScript {
                script: Some(9002),
                parameter: None,
            };
            step.arg = opt;
            app.run_button(step, 0.0);
            let g = &app.engine.as_ref().unwrap().session.globals;
            let l = g.get(&("$$l".into(), 1)).map(|v| v.to_text());
            assert_eq!(l.as_deref(), Some(want), "{opt}");
            assert_eq!(app.active.is_some(), still, "{opt}");
            assert!(app.held.is_empty(), "{opt}");
        }
    }

    /// Opens « Bouton Action » on button `id` and picks Go to Record.
    fn go_to_record(h: &mut Harness<'_, App>) {
        combo(h, "Aucune action");
        click(h, "Action unique");
        // The list scrolls; the step as a click on it would choose it.
        ds(h).controls.step.as_mut().unwrap().step = Some(step_id::GO_TO_RECORD);
        h.run_steps(3);
    }

    /// « Bouton Action » edits the step's options with the Script
    /// Workspace's editor: Go to Record [Next; exit after last] is kept,
    /// and saved.
    #[test]
    fn button_action_step_options_are_kept() {
        let mut h = layout_mode();
        draw(&mut h, Tool::Button);
        let id = ds_ref(&h).controls.button.unwrap();
        let layout = ds_ref(&h).layout.id;
        go_to_record(&mut h);
        let tr = crate::i18n::tr;
        for (cur, pick) in [("Next", "First"), ("First", "Next")] {
            h.get_all_by_role(egui::accesskit::Role::ComboBox)
                .find(|n| n.accesskit_node().value().as_deref() == Some(tr(cur)))
                .unwrap()
                .click();
            h.run_steps(3);
            click(&mut h, tr(pick));
        }
        click(&mut h, tr("Exit after last"));
        click(&mut h, "OK");
        let want = |s: &Step| {
            assert_eq!(s.id, step_id::GO_TO_RECORD);
            assert_eq!(
                s.params,
                StepParams::GoToRecord {
                    dest: fmp12::scripts::RecordDest::Next,
                    exit_after_last: true,
                    // A new Go to Record's default.
                    dialog: true,
                }
            );
        };
        want(ds_ref(&h).object(id).unwrap().button.as_ref().unwrap());
        let back = reopened(&mut h);
        want(&button_of(&back, layout, id));
        i18n::set_french(None);
    }

    /// « Convertir en script… »: a new script holding the step; the button
    /// performs it.
    #[test]
    fn convert_to_script() {
        let mut h = layout_mode();
        draw(&mut h, Tool::Button);
        let id = ds_ref(&h).controls.button.unwrap();
        go_to_record(&mut h);
        assert!(enabled(&h, "Convertir en script…"));
        click(&mut h, "Convertir en script…");
        assert!(ds_ref(&h).controls.step.is_none());
        let e = h.state().engine.as_ref().unwrap();
        let s = e.scripts.last().unwrap();
        assert_eq!(s.name, "Nouveau script");
        assert_eq!(s.steps.len(), 1);
        assert_eq!(s.steps[0].id, step_id::GO_TO_RECORD);
        let sid = s.id;
        let b = ds_ref(&h).object(id).unwrap().button.clone().unwrap();
        assert!(matches!(
            b.params,
            StepParams::PerformScript {
                script: Some(x),
                parameter: None,
            } if x == sid
        ));
        assert!(h.state().dirty);
        i18n::set_french(None);
    }

    fn labels(h: &Harness<'_, App>, c: u64) -> Vec<String> {
        let d = ds_ref(h);
        d.panels_of(c)
            .iter()
            .map(|p| d.object(*p).unwrap().text.clone().unwrap_or_default())
            .collect()
    }

    /// APP-09 T01–T06: the tab control dialog, at insertion and after.
    #[test]
    fn app09_tab_control_setup() {
        let mut h = layout_mode();
        // T01: no tab, OK greyed.
        draw(&mut h, Tool::TabControl);
        h.get_by_label("Configuration du panneau à onglets");
        assert!(tab_dlg(&mut h).tabs.is_empty());
        assert!(!enabled(&h, "OK"));
        // T02: justification and width.
        // (Drop-down lists as VIS-47 measures them.)
        assert!(has_combo(&h, "A gauche"));
        assert!(has_combo(&h, "Largeur de titre"));
        h.get_by_label("Les onglets partagent un seul style");
        tab_dlg(&mut h).width = 4;
        h.run_steps(2);
        assert!(has_combo(&h, "Largeur fixe de :"));
        assert!(has_combo(&h, "Points"));
        tab_dlg(&mut h).width = 0;
        h.run_steps(2);
        // T03: an empty name, then Un, Deux, Un: no message.
        click(&mut h, "Créer");
        for n in ["Un", "Deux", "Un"] {
            tab_dlg(&mut h).name = n.into();
            h.run_steps(2);
            click(&mut h, "Créer");
        }
        let names: Vec<String> = tab_dlg(&mut h).tabs.iter().map(|t| t.1.clone()).collect();
        assert_eq!(names, ["", "Un", "Deux", "Un"]);
        h.get_by_label("\"\"");
        assert_eq!(h.query_all_by_label("\"Un\"").count(), 2);
        assert!(!enabled(&h, "Renommer"));
        // T04: the empty tab goes without a question.
        click(&mut h, "\"\"");
        click(&mut h, "Supprimer");
        assert_eq!(tab_dlg(&mut h).tabs.len(), 3);
        assert!(!enabled(&h, "Supprimer"));
        // T05: the last "Un" renamed Trois.
        h.get_all_by_label("\"Un\"").last().unwrap().click();
        h.run_steps(3);
        assert_eq!(tab_dlg(&mut h).name, "\"Un\"");
        assert!(!enabled(&h, "Renommer"));
        tab_dlg(&mut h).name = "Trois".into();
        h.run_steps(2);
        assert!(enabled(&h, "Renommer"));
        click(&mut h, "Renommer");
        click(&mut h, "OK");
        let c = *ds_ref(&h).sel.iter().next().unwrap();
        assert_eq!(labels(&h, c), ["Un", "Deux", "Trois"]);
        assert_eq!(ds(&mut h).undo_steps().0, Some(Action::New));
        // T06: Format › Tab Control Setup… (as a double-click) reopens it.
        assert!(ds_ref(&h).can_tab_setup());
        ds(&mut h).open_tab_setup_selected();
        h.run_steps(3);
        for n in ["\"Un\"", "\"Deux\"", "\"Trois\""] {
            h.get_by_label(n);
        }
        tab_dlg(&mut h).name = "Quatre".into();
        h.run_steps(2);
        click(&mut h, "Créer");
        click(&mut h, "\"Un\"");
        tab_dlg(&mut h).name = "Premier".into();
        h.run_steps(2);
        click(&mut h, "Renommer");
        click(&mut h, "\"Deux\"");
        click(&mut h, "Supprimer");
        click(&mut h, "OK");
        assert_eq!(labels(&h, c), ["Premier", "Trois", "Quatre"]);
        assert_eq!(ds(&mut h).undo_steps().0, Some(Action::Format));
        // The tabs follow one another; the first is in front.
        let d = ds_ref(&h);
        let tabs: Vec<(u32, u32)> = d
            .panels_of(c)
            .iter()
            .map(|p| d.object(*p).unwrap().tab.unwrap())
            .collect();
        assert_eq!(tabs[1].0, tabs[0].0 + tabs[0].1);
        assert_eq!(
            d.object(c).unwrap().active_child,
            d.panels_of(c).first().copied()
        );
        i18n::set_french(None);
    }

    /// The width and justification choices place the tabs.
    #[test]
    fn tab_places() {
        let mut d = TabDlg {
            tabs: vec![(None, "Un".into()), (None, "Deux".into())],
            ..Default::default()
        };
        assert_eq!(d.places(400.0), [(0, 60), (60, 64)]);
        d.width = 4;
        d.value = "1".into();
        d.unit = 1;
        d.justify = 2;
        assert_eq!(d.places(400.0), [(256, 72), (328, 72)]);
        d.width = 2;
        d.justify = 3;
        assert_eq!(d.places(400.0), [(0, 200), (200, 200)]);
    }

    /// APP-09 S01: three panels, no dialog; VIS-77: its floating setup
    /// panel opens at once; the Inspector's panel count.
    #[test]
    fn app09_slide_control() {
        let mut h = layout_mode();
        draw(&mut h, Tool::SlideControl);
        let d = ds_ref(&h);
        let sc = *d.sel.iter().next().unwrap();
        assert_eq!(d.slide_panels(sc).len(), 3);
        assert!(d.controls.button.is_none() && d.controls.tabs.is_none());
        assert!(d.dialog.is_none() && d.parts_ui.is_none());
        assert_eq!(d.controls.slide, Some((sc, 0)));
        h.run_steps(3);
        h.get_by_label(t("Slide Control Setup"));
        h.get_by_label(t("Next panel")).click();
        h.run_steps(3);
        assert_eq!(ds_ref(&h).controls.slide, Some((sc, 1)));
        let d = ds_ref(&h);
        assert!(d.can_slide_setup());
        ds(&mut h).set_slide_panels(sc, 4);
        assert_eq!(ds_ref(&h).slide_panels(sc).len(), 4);
        assert_eq!(ds(&mut h).undo_steps().0, Some(Action::Format));
        ds(&mut h).set_slide_panels(sc, 2);
        assert_eq!(ds_ref(&h).slide_panels(sc).len(), 2);
        i18n::set_french(None);
    }

    /// APP-09 v1.1 §2.5, B10–B15: Insert › Popover Button and Button Bar
    /// make the object at once at the last click, its floating setup
    /// panel open (not the Inspector); Format › Popover Button Setup and
    /// Button Bar Setup are on only for their own object (a popover or a
    /// segment counts as its object) and reopen the same panel.
    #[test]
    fn app09_popover_and_button_bar_setup() {
        let mut h = layout_mode();
        i18n::set_french(Some(true));
        let d = ds(&mut h);
        d.place = Some(egui::pos2(30.0, 50.0));
        d.sel.clear();
        // B10: nothing selected, all greyed.
        assert!(!d.can_button_setup() && !d.can_popover_setup() && !d.can_button_bar_setup());
        // B11: the button at once, its popover drawn, the panel open.
        let before = d.layout.objects.len();
        d.insert_now(Tool::PopoverButton);
        assert_eq!(d.layout.objects.len(), before + 2);
        let pb = *d.sel.iter().next().unwrap();
        let o = d.object(pb).unwrap().clone();
        assert_eq!(o.kind, kind::POPOVER_BUTTON);
        assert_eq!((o.bounds.left, o.bounds.top), (30.0, 50.0));
        let pop = o.popover.unwrap();
        assert_eq!(d.controls.popover, Some(pb));
        d.show_inspector = false;
        h.run_steps(3);
        h.get_by_label("Configuration du bouton popover");
        assert!(
            h.query_all_by_label("Afficher barre de titre")
                .next()
                .is_some()
        );
        assert!(
            h.query_all_by_label("Définir les déclencheurs de script...")
                .next()
                .is_some()
        );
        assert!(h.query_by_label("OK").is_none(), "no OK");
        // B12: only the popover items; B13: the same panel again.
        h.get_by_label("Fermer ×").click();
        h.run_steps(3);
        let d = ds(&mut h);
        assert_eq!(d.controls.popover, None);
        for id in [pb, pop] {
            d.select([id]);
            assert!(d.can_popover_setup() && !d.can_button_setup() && !d.can_button_bar_setup());
            d.open_popover_setup();
            assert_eq!(d.controls.popover, Some(pb));
            assert!(!d.show_inspector, "not the Inspector");
        }
        // The panel's title box sets the popover's title.
        let app = h.state_mut();
        let (doc, d) = (app.doc.as_ref().unwrap(), app.designer.as_mut().unwrap());
        d.set_label_calc(doc, pop, "\"Titre\"");
        let shown = d.object(pop).and_then(|p| p.label.clone()).unwrap();
        assert_eq!(super::super::objects::calc_text(doc, &shown), "\"Titre\"");
        // B14: the bar at once, three segments, « 1 sur 3 ».
        let d = ds(&mut h);
        d.insert_now(Tool::ButtonBar);
        let bar = *d.sel.iter().next().unwrap();
        assert_eq!(d.object(bar).unwrap().kind, kind::BUTTON_BAR);
        assert_eq!(d.segments(bar).len(), 3);
        assert_eq!(d.controls.bar, Some((bar, 0)));
        assert_eq!(d.controls.popover, None);
        h.run_steps(3);
        h.get_by_label("Configuration de la barre de boutons");
        assert!(h.query_all_by_label("1 sur 3").next().is_some());
        // The strip: ▶ to the second segment, + adds a fourth.
        h.get_by_label("Segment suivant").click();
        h.run_steps(3);
        assert!(h.query_all_by_label("2 sur 3").next().is_some());
        h.get_by_label("Ajouter un segment").click();
        h.run_steps(3);
        assert!(h.query_all_by_label("4 sur 4").next().is_some());
        // B15: only Button Bar Setup, from the bar or a segment.
        let d = ds(&mut h);
        let seg = d.segments(bar)[1];
        d.open_panel(None, None);
        d.select([seg]);
        assert!(d.can_button_bar_setup() && !d.can_popover_setup());
        d.open_button_bar_setup();
        assert_eq!(d.sel.iter().copied().collect::<Vec<_>>(), [bar]);
        assert_eq!(d.controls.bar, Some((bar, 1)));
        assert!(!d.show_inspector);
        d.select([bar]);
        assert!(!d.can_button_setup() && !d.can_popover_setup());
        d.select([pb, bar]);
        assert!(!d.can_button_bar_setup() && !d.can_popover_setup());
        i18n::set_french(None);
    }
}
