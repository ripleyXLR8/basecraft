//! Records and View menu commands added for M5: the Sort Records dialog
//! (field list; ascending, descending or custom order by value list;
//! keep records in sorted order), Unsort, Go to Record…, saved and recent
//! finds (FND-08, kept in the file by `fmstore::savedfinds`), Revert Record…, View as Form / List / Table,
//! Zoom In / Out and the status toolbar.

use std::collections::BTreeMap;

use eframe::egui;
use fmp12::scripts::{FieldRef, SortOrder};
use fmstore::savedfinds as sf;
use fmstore::scripts::StoredRequest;

use crate::{App, View, i18n, tr};

/// UI strings: English keys, French as FileMaker 26 shows them.
pub fn t(key: &'static str) -> &'static str {
    if !i18n::french() {
        return tr(key);
    }
    match key {
        "Sort Records…" => "Trier les enregistrements…",
        "Sort Records" => "Trier les enregistrements",
        "Unsort Records" => "Annuler le tri",
        "Unsort" => "Annuler le tri",
        "Go to Record…" => "Atteindre l'enregistrement…",
        "Go to Record" => "Atteindre l'enregistrement",
        "Go to record" => "Activer enregistrement",
        "Number" => "Numéro",
        "Saved Finds" => "Recherches enregistrées",
        "Specify Options for the Saved Find" => sf::SAVE_TITLE,
        "Edit Saved Finds" => sf::MANAGER_TITLE,
        "View by:" => "Afficher par :",
        "name" => "nom",
        "creation order" => "ordre de création",
        "custom order" => "tri personnalisé",
        "Name" => "Nom",
        "Find Request Criteria (Summary)" => "Critères de requête de recherche (récapitulatif)",
        "Find Request List" => "Liste des requêtes de recherche",
        "New…" => "Nouveau...",
        "Edit…" => "Modifier...",
        "Duplicate" => "Dupliquer",
        "Delete" => "Supprimer",
        "Advanced…" => "Avancées...",
        "Find Requests" => "Requêtes de recherche",
        "Edit Find Request" => "Modifier une requête de recherche",
        "Find Records" => "Rechercher des enregistrements",
        "Action:" => "Action\u{a0}:",
        "Criteria" => "Critères",
        "Criteria:" => "Critères\u{a0}:",
        "Field" => "Rubrique",
        "Find records when:" => "Rechercher des enregistrements quand\u{a0}:",
        "Repetition:" => "Valeur n°\u{a0}:",
        "Insert Operator" => "Insérer un opérateur",
        "Add" => "Ajouter",
        "Change" => "Modifier",
        "Remove" => "Supprimer",
        "Fields" => "Rubriques",
        "New Saved Find" => "Nouvelle recherche enregistrée",
        "Name:" => "Nom\u{a0}:",
        "Revert Record…" => "Rétablir l'enregistrement…",
        "Revert record to last saved version?" => {
            "Souhaitez-vous annuler toutes les modifications apportées à cet enregistrement depuis son activation ?"
        }
        "Revert" => "Rétablir",
        "Save changes to this record?" => {
            "Souhaitez-vous enregistrer les modifications de cet enregistrement ?"
        }
        "Save" => "Enregistrer",
        "Don't Save" => "Ne pas enregistrer",
        "Move" => "Ajouter",
        "Clear All" => "Tout effacer",
        "Sort" => "Trier",
        "OK" => "OK",
        "Cancel" => "Annuler",
        "Sort Order" => "Ordre de tri",
        "Ascending order" => "Tri croissant",
        "Descending order" => "Tri décroissant",
        "Custom order based on value list" => "Tri selon liste de valeurs",
        "Keep records in sorted order" => "Conserver l'ordre de tri",
        "Current Layout" => "Modèle actif",
        "Current Table" => "Table actuelle",
        "<unknown>" => "<inconnu>",
        "Reorder based on summary field" => "Retrier selon rubrique de type Statistique",
        "Specify..." => "Définir...",
        "Override field's language for sort" => "Ignorer la langue de la rubrique",
        "Sort empty records last in ascending order" => {
            "Par ordre croissant, trier les enregistrements vierges en dernier"
        }
        "View as Form" => "Afficher sous forme de formulaire",
        "View as List" => "Afficher sous forme de liste",
        "View as Table" => "Afficher sous forme de tableau",
        "Zoom In" => "Zoom avant",
        "Zoom Out" => "Zoom arrière",
        "Fit Width" => "Ajuster à la largeur",
        "Status Toolbar" => "Barre d'outils d'état",
        k => tr(k),
    }
}

/// What the « Numéro » dialog goes to.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GoTo {
    /// Records › Go to Record › Go to…
    Record,
    /// APP-13 §2.2: Layouts › Go to Layout › Go to… (Layout mode).
    Layout,
    /// APP-13 §2.2: Requests › Go to Request › Go to… (Find mode).
    Request,
}

/// APP-13 §2.2 (N03): the alert for a number outside 1…`n`.
pub fn range_message(n: usize) -> String {
    if i18n::french() {
        format!("La valeur doit être comprise entre 1 et {n} inclus.")
    } else {
        format!("The value must be between 1 and {n} inclusive.")
    }
}

/// Find requests as the app keeps them: criteria by field, omit.
type Requests = Vec<(BTreeMap<u32, String>, bool)>;

/// One sort key of the dialog: field and order.
type Key = (u32, SortOrder);

/// A table's last sort by the user (Sort Records dialog, a Table view
/// header): its keys, « trier les enregistrements vierges en dernier »,
/// and « Conserver l'ordre de tri » (applied again after a commit).
#[derive(Clone, Default)]
pub struct Kept {
    keys: Vec<Key>,
    blank_last: bool,
    pub(crate) keep: bool,
}

pub struct SortDialog {
    pub order: Vec<Key>,
    /// Field picked in the left list, key picked in the right one.
    pick: Option<u32>,
    sel: Option<usize>,
    /// Order given to moved fields (and to the selected key).
    kind: SortOrder,
    keep: bool,
    /// Opened by Sort Records [With dialog] in a script.
    for_script: bool,
    /// The field list shows the current table's fields (else the layout's).
    table_fields: bool,
    /// « Par ordre croissant, trier les enregistrements vierges en dernier ».
    blank_last: bool,
}

impl SortDialog {
    /// A dialog on `order`, outside Sort Records (no script, no keep box).
    pub(crate) fn new(order: Vec<Key>) -> Self {
        SortDialog {
            order,
            pick: None,
            sel: None,
            kind: SortOrder::Ascending,
            keep: false,
            for_script: false,
            table_fields: true,
            blank_last: false,
        }
    }
}

/// A sort order's 16 px icon: three bars rising, falling or mixed.
fn order_icon(p: &egui::Painter, r: egui::Rect, kind: usize) {
    let heights = match kind {
        0 => [3.0, 6.0, 9.0],
        1 => [9.0, 6.0, 3.0],
        _ => [9.0, 3.0, 6.0],
    };
    for (i, h) in heights.into_iter().enumerate() {
        let x = r.left() + 4.0 + i as f32 * 3.0;
        let bar = egui::Rect::from_min_max(
            egui::pos2(x, r.bottom() - 3.0 - h),
            egui::pos2(x + 2.0, r.bottom() - 3.0),
        );
        p.rect_filled(bar, 0.0, egui::Color32::BLACK);
    }
}

/// « liste », the word the sheets name lists by.
fn list_word() -> &'static str {
    if i18n::french() { "liste" } else { "list" }
}

/// FND-08 §2.3.1 « Requêtes de recherche »: the requests being edited.
#[derive(Default)]
pub struct RequestsEditor {
    reqs: Vec<StoredRequest>,
    sel: Option<usize>,
    /// « Modifier une requête de recherche » over it: the request's index
    /// (`None`: *Nouveau…*) and its state.
    pub edit: Option<(Option<usize>, RequestEdit)>,
}

/// « Modifier une requête de recherche ».
#[derive(Default)]
pub struct RequestEdit {
    req: StoredRequest,
    /// The criterion selected.
    sel: Option<usize>,
    /// *Rechercher des enregistrements quand :*, an occurrence id.
    occ: u32,
    field: Option<u32>,
    /// *Critères :*.
    text: String,
}

/// The saved-finds manager's state.
#[derive(Default)]
pub struct FindsManager {
    order: sf::ManagerOrder,
    sel: Option<u32>,
    /// Deleted with *Supprimer*, written on OK.
    deleted: Vec<u32>,
}

#[derive(Default)]
pub struct Dialogs {
    pub sort: Option<SortDialog>,
    /// Go to Record's number; whether it was selected on opening; what
    /// it goes to (APP-13 §2.2: the same « Numéro » dialog).
    goto: Option<(String, bool, GoTo)>,
    /// APP-13 §2.2: « La valeur doit être comprise entre 1 et N inclus. »
    /// over the dialog, with N.
    goto_range: Option<usize>,
    revert: bool,
    /// APP-13 §2.3 Requests › Revert Request…: the alert is open.
    pub revert_request: bool,
    /// "Save record changes automatically" off: Save / Don't Save / Cancel.
    pub ask_save: bool,
    /// FND-08 « Spécifier les options de la recherche enregistrée »: the
    /// name being typed.
    pub save_name: Option<String>,
    /// The name was selected on opening.
    save_selected: bool,
    /// What *Enregistrer* saves: the current find's requests, or the
    /// saved find's opened with the manager's *Modifier…* (`save_id`).
    save_reqs: Vec<StoredRequest>,
    save_id: Option<u32>,
    /// *Avancées…*: « Requêtes de recherche » (§2.3.1).
    pub find_requests: Option<RequestsEditor>,
    /// FND-08 « Modifier les recherches enregistrées » (step 149, Records ›
    /// Saved Finds).
    pub finds_manager: Option<FindsManager>,
    /// *Effacer toutes les recherches récentes*: kept across restarts by
    /// file path (FND-08 v1.2 §2.7, [`App::load_cleared_finds`]).
    find_session: sf::FindSession,
    /// The finds of the open file, read once per version of its bytes
    /// (the menu bar is built every frame).
    finds_cache: std::cell::RefCell<Option<((usize, usize), sf::Finds)>>,
    /// Values of the current record before its first change (Revert).
    pub(crate) snapshot: Option<(u32, usize, engine::Record)>,
    /// The Sort dialog a script opened was closed: OK or not.
    pub script_sort: Option<bool>,
    /// Last text the engine copied, given to the OS clipboard.
    clip: Option<String>,
    zoom: u32,
    /// Install OnTimer Script: when the timer last fired (egui time).
    timer_at: Option<f64>,
}

/// The summary fields of `fields`: not sort keys (greyed, VIS-43).
pub(crate) fn summary_fields(fields: Option<&[engine::Field]>) -> Vec<u32> {
    fields
        .unwrap_or_default()
        .iter()
        .filter(|f| f.kind == fmp12::schema::FieldKind::Summary)
        .map(|f| f.id)
        .collect()
}

/// Which button closed the Sort dialog.
#[derive(Clone, Copy)]
pub(crate) enum SortEnd {
    Cancel,
    Unsort,
    Sort,
}

/// The Sort dialog's client area as measured (VIS-08): `sources` the
/// table drop-down's items, `sel` the one shown; `greyed` the fields not
/// to sort by. `rel`: opened from *Modifier le lien* (VIS-43): the source
/// greyed without a frame, no bottom check boxes, *OK* in *Trier*'s place
/// and no *Annuler tri*.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sort_body(
    ui: &mut egui::Ui,
    st: &mut SortDialog,
    fields: &[(u32, String)],
    greyed: &[u32],
    name: &dyn Fn(u32) -> String,
    lists: &[(u32, String)],
    sources: &[(bool, String)],
    sel: usize,
    rel: bool,
) -> Option<SortEnd> {
    use crate::chrome::rgb;
    use crate::wpf::{self, INK, ROW_INK, at};
    let o = wpf::origin(ui);
    let items: Vec<_> = sources
        .iter()
        .enumerate()
        .map(|(i, (v, n))| (*v, n.as_str(), i == sel))
        .collect();
    let cur = &sources[sel].1;
    let r = at(o, [13.0, 44.0, 231.0, 21.0]);
    if rel {
        // VIS-43: greyed, without a frame.
        wpf::text(ui, o, 17.0, 47.0, cur, rgb(0x6D6D6D));
    } else if let Some(v) = wpf::combo(ui, r, "sort_source", cur, true, &items) {
        st.table_fields = v;
        st.pick = None;
    }
    wpf::text(ui, o, 344.0, 50.0, t("Sort Order"), INK);
    // The two lists: rows 20 px from y 70, text 12 px in.
    let lists_at = [13.0, 344.0];
    for x in lists_at {
        wpf::list_box(ui, at(o, [x, 68.0, 231.0, 187.0]), rgb(0x828790));
    }
    let named = if i18n::french() {
        "liste Ordre de tri"
    } else {
        "Sort Order list"
    };
    crate::chrome::region(ui, at(o, [344.0, 68.0, 231.0, 187.0]), named);
    let n_rows = [fields.len(), st.order.len()];
    let mut clicked: [Option<(usize, bool)>; 2] = [None, None];
    for (side, x) in lists_at.into_iter().enumerate() {
        let r = at(o, [x + 1.0, 69.0, 229.0, 185.0]);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(r));
        egui::ScrollArea::vertical()
            .id_salt(("sort_list", side))
            .auto_shrink(false)
            .show(&mut child, |ui| {
                ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                ui.add_space(1.0);
                for i in 0..n_rows[side] {
                    let size = egui::vec2(r.width(), 20.0);
                    let (rr, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    let o = rr.min - egui::vec2(x + 1.0, 70.0);
                    let (key, on) = match side {
                        0 => (fields[i].0, st.pick == Some(fields[i].0)),
                        _ => (st.order[i].0, st.sel == Some(i)),
                    };
                    let off = side == 0 && greyed.contains(&key);
                    if on {
                        ui.painter().rect_filled(rr, 0.0, rgb(0xCCE8FF));
                    }
                    let s = if side == 0 {
                        fields[i].1.clone()
                    } else {
                        name(key)
                    };
                    let w = wpf::width(ui, &s).min(190.0);
                    let tr = at(o, [x + 12.0, 72.0, w, 15.0]);
                    let hits = [
                        wpf::row(ui, rr, ("sort", side, i)),
                        wpf::text_in(ui, tr, &s, &s, if off { rgb(0x6D6D6D) } else { ROW_INK }),
                    ];
                    if off {
                        continue;
                    }
                    if side == 1 {
                        let kind = match st.order[i].1 {
                            SortOrder::Ascending => 0,
                            SortOrder::Descending => 1,
                            SortOrder::Custom(_) | SortOrder::CustomReversed(_) => 2,
                        };
                        order_icon(ui.painter(), at(o, [x + 207.0, 71.0, 16.0, 16.0]), kind);
                    }
                    if hits.iter().any(|h| h.clicked()) {
                        clicked[side] = Some((i, false));
                    }
                    if hits.iter().any(|h| h.double_clicked()) {
                        clicked[side] = Some((i, true));
                    }
                }
            });
    }
    let add = |st: &mut SortDialog, f: u32| {
        st.order.retain(|k| k.0 != f);
        st.order.push((f, st.kind));
        // As in FileMaker, the moved field is selected: the order
        // buttons then apply to it.
        st.sel = Some(st.order.len() - 1);
    };
    if let Some((i, double)) = clicked[0] {
        st.pick = Some(fields[i].0);
        if double {
            add(st, fields[i].0);
        }
    }
    if let Some((i, double)) = clicked[1] {
        st.sel = Some(i);
        st.kind = st.order[i].1;
        if double {
            st.order.remove(i);
            st.sel = None;
        }
    }
    let r = at(o, [257.0, 68.0, 75.0, 22.0]);
    if wpf::button(ui, r, t("Clear All"), !st.order.is_empty(), false).clicked() {
        st.order.clear();
        st.sel = None;
    }
    let r = at(o, [257.0, 99.0, 75.0, 22.0]);
    if wpf::button(ui, r, t("Move"), st.pick.is_some(), false).clicked()
        && let Some(f) = st.pick
    {
        add(st, f);
    }
    // The order: greyed until a field is picked.
    let active = st.pick.is_some() || st.sel.is_some();
    let before = st.kind;
    let custom = match st.kind {
        SortOrder::Custom(v) | SortOrder::CustomReversed(v) => Some(v),
        _ => None,
    };
    let orders = [
        (273.0, t("Ascending order"), SortOrder::Ascending),
        (293.0, t("Descending order"), SortOrder::Descending),
        (
            312.0,
            t("Custom order based on value list"),
            SortOrder::Custom(custom.or(lists.first().map(|v| v.0)).unwrap_or(0)),
        ),
    ];
    for (i, (y, label, kind)) in orders.into_iter().enumerate() {
        order_icon(
            ui.painter(),
            at(o, [73.0, 269.0 + 20.0 * i as f32, 16.0, 16.0]),
            i,
        );
        let on = match i {
            2 => custom.is_some(),
            _ => st.kind == kind,
        };
        let enabled = active && (i < 2 || !lists.is_empty());
        if wpf::radio(ui, o, 98.0, y, label, on, enabled) {
            st.kind = kind;
        }
    }
    let cur = custom
        .and_then(|c| lists.iter().find(|v| v.0 == c))
        .map_or(t("<unknown>"), |v| v.1.as_str());
    let items: Vec<_> = lists
        .iter()
        .map(|(id, n)| (*id, n.as_str(), custom == Some(*id)))
        .collect();
    let r = at(o, [349.0, 308.0, 198.0, 21.0]);
    if let Some(v) = wpf::combo(ui, r, "sort_vl", cur, active && custom.is_some(), &items) {
        st.kind = SortOrder::Custom(v);
    }
    if st.kind != before
        && let Some(k) = st.sel.and_then(|i| st.order.get_mut(i))
    {
        k.1 = st.kind;
    }
    let line = at(o, [25.0, 341.0, 547.0, 1.0]);
    ui.painter().hline(
        line.x_range(),
        line.top() + 0.5,
        egui::Stroke::new(1.0, rgb(0xA0A0A0)),
    );
    // Not in BaseCraft: summary-field reorder, a sort language.
    let mut off = false;
    wpf::check(
        ui,
        o,
        98.0,
        357.0,
        t("Reorder based on summary field"),
        &mut off,
        false,
    );
    wpf::button(
        ui,
        at(o, [349.0, 353.0, 88.0, 22.0]),
        t("Specify..."),
        false,
        false,
    );
    let label = t("Override field's language for sort");
    wpf::check(ui, o, 98.0, 385.0, label, &mut off, false);
    let lang = if i18n::french() {
        "Français"
    } else {
        "English"
    };
    let r = at(o, [349.0, 382.0, 198.0, 21.0]);
    wpf::combo::<u8>(ui, r, "sort_language", lang, false, &[]);
    let b = |x: f32| at(o, [x, 438.0, 75.0, 22.0]);
    if rel {
        // VIS-43: OK in *Trier*'s place, no *Annuler tri*, no check boxes.
        if wpf::button(ui, b(415.0), "OK", true, false).clicked() {
            return Some(SortEnd::Sort);
        }
    } else {
        let r = at(o, [16.0, 421.0, 346.0, 15.0]);
        let label = t("Sort empty records last in ascending order");
        wpf::check_in(ui, r, label, true, &mut st.blank_last, true);
        let r = at(o, [16.0, 442.0, 346.0, 15.0]);
        let label = t("Keep records in sorted order");
        wpf::check_in(ui, r, label, true, &mut st.keep, true);
        let label = if i18n::french() {
            "Annuler tri"
        } else {
            "Unsort"
        };
        if wpf::button(ui, b(332.0), label, true, false).clicked() {
            return Some(SortEnd::Unsort);
        }
        if wpf::button(ui, b(415.0), t("Sort"), !st.order.is_empty(), false).clicked() {
            return Some(SortEnd::Sort);
        }
    }
    // VIS-08: the default button while the order is empty. 🔸 With one,
    // FileMaker's default was not observed: Enter does nothing.
    if wpf::button(ui, b(497.0), t("Cancel"), true, st.order.is_empty()).clicked() {
        return Some(SortEnd::Cancel);
    }
    None
}

impl App {
    /// Records › Go to Record › Go to…
    pub(crate) fn ask_go_to(&mut self) {
        let n = self
            .table()
            .and_then(|t| self.current.get(&t).copied())
            .map_or(1, |i| i + 1);
        self.m5.goto = Some((n.to_string(), false, GoTo::Record));
    }

    /// APP-13 §2.2: Go to Layout › Go to… (Layout mode, the box on the
    /// current layout's number) and Go to Request › Go to… (Find mode, the
    /// current request's).
    pub(crate) fn ask_go(&mut self, to: GoTo) {
        let n = match to {
            GoTo::Layout => self.layout + 1,
            _ => self.req + 1,
        };
        self.m5.goto = Some((n.to_string(), false, to));
        self.m5.goto_range = None;
    }

    /// How many layouts (all of them, those hidden from the menus too:
    /// N04) or requests the « Numéro » dialog counts.
    pub(crate) fn go_count(&self, to: GoTo) -> usize {
        match to {
            GoTo::Record => self.table().map_or(0, |t| self.found_or_all(t).0),
            GoTo::Layout => self.doc.as_ref().map_or(0, |d| d.layouts.len()),
            GoTo::Request => self.requests.len().max(self.req + 1),
        }
    }

    /// OK in the « Numéro » dialog with `k`: false (the range alert) when
    /// it is outside 1…N for a layout or a request.
    pub(crate) fn go_to_number(&mut self, to: GoTo, k: usize) -> bool {
        let count = self.go_count(to);
        if !(1..=count).contains(&k) {
            return to == GoTo::Record;
        }
        match to {
            GoTo::Record => {
                if let Some(tb) = self.table()
                    && self.commit()
                {
                    self.current.insert(tb, k - 1);
                    self.fire(fmp12::triggers::event::RECORD_LOAD);
                }
            }
            GoTo::Layout if k - 1 != self.layout => {
                self.leave_layout(crate::design::Then::Switch(k - 1));
            }
            GoTo::Layout => {}
            GoTo::Request => self.switch_request(k - 1),
        }
        true
    }

    /// APP-13 §2.3: whether the current request changed since it became
    /// the current request (Revert Request… enabled).
    pub(crate) fn request_changed(&self) -> bool {
        self.req_was
            .as_ref()
            .is_some_and(|(i, r)| *i == self.req && *r != (self.request.clone(), self.omit))
    }

    /// The current request as it is now is the one Revert Request goes
    /// back to (it just became the current request).
    pub(crate) fn mark_request(&mut self) {
        self.req_was = Some((self.req, (self.request.clone(), self.omit)));
    }

    /// Revert Request's *Rétablir*: the request as it was when it became
    /// current; no field is active any more.
    pub(crate) fn revert_request(&mut self, ctx: &egui::Context) {
        if let Some((i, (r, omit))) = self.req_was.clone()
            && i == self.req
        {
            self.request = r;
            self.omit = omit;
            if let Some(id) = ctx.memory(|m| m.focused()) {
                ctx.memory_mut(|m| m.surrender_focus(id));
            }
        }
    }

    /// Records › Revert Record…
    pub(crate) fn ask_revert(&mut self) {
        self.m5.revert = true;
    }

    /// Saved Finds › Save Current Find…: there is a find to save.
    pub(crate) fn can_save_find(&self) -> bool {
        !self.requests.iter().all(|r| r.0.is_empty())
    }

    /// *Enregistrer la recherche active…*: the name proposed is the
    /// find's recent-find label (FND-08 §2.3).
    pub(crate) fn ask_save_find(&mut self) {
        let reqs = self.stored(&self.app_requests());
        let label = sf::criteria_label(&sf::normalize(&reqs));
        // VIS-53: with no find yet, FileMaker proposes a generic name.
        let label = if label.is_empty() {
            t("New Saved Find").to_string()
        } else {
            label
        };
        self.m5.save_name = Some(label);
        self.m5.save_selected = false;
        self.m5.save_reqs = sf::normalize(&reqs);
        self.m5.save_id = None;
    }

    /// FND-08: the finds stored in the open file (node `02/5d/10`).
    pub(crate) fn finds(&self) -> sf::Finds {
        let Some(d) = self.doc.as_ref() else {
            return sf::Finds::default();
        };
        let b = d.file.bytes();
        let key = (b.as_ptr() as usize, b.len());
        let mut c = self.m5.finds_cache.borrow_mut();
        match c.as_ref() {
            Some((k, f)) if *k == key => f.clone(),
            _ => {
                let f = sf::read_finds(b).unwrap_or_default();
                *c = Some((key, f.clone()));
                f
            }
        }
    }

    /// Changes the finds stored in the open file; `None` when the file
    /// refuses the change.
    fn edit_finds<T>(
        &mut self,
        f: impl FnOnce(&mut Vec<u8>) -> Result<T, fmstore::update::UpdateError>,
    ) -> Option<T> {
        let d = self.doc.as_mut()?;
        let mut b = d.file.bytes().to_vec();
        let out = f(&mut b).ok()?;
        d.file = d.file.replaced(b).ok()?;
        Some(out)
    }

    /// The current layout's occurrence, as the file stores it.
    fn layout_occurrence(&self) -> u32 {
        self.doc
            .as_ref()
            .and_then(|d| d.layouts.get(self.layout))
            .map_or(0, |l| l.table_occurrence as u32)
    }

    /// The app's requests as stored ones: a criterion's occurrence is the
    /// layout's, or the related one of its key ([`engine::related_key`]).
    fn stored(&self, reqs: &[engine::Request]) -> Vec<StoredRequest> {
        let occ = self.layout_occurrence();
        reqs.iter()
            .map(|r| StoredRequest {
                omit: r.omit,
                criteria: r
                    .criteria
                    .iter()
                    .map(|(k, text)| {
                        let to = k >> 16;
                        let occurrence = if to == 0 { occ } else { 0x104000 | to };
                        let field = k & 0xFFFF;
                        (
                            fmstore::scripts::FieldRef { occurrence, field },
                            text.clone(),
                        )
                    })
                    .collect(),
            })
            .collect()
    }

    /// Stored requests as the app's, on the current layout.
    fn unstored(&self, reqs: &[StoredRequest]) -> Requests {
        let occ = self.layout_occurrence();
        reqs.iter()
            .map(|r| {
                let c = r.criteria.iter().map(|(f, text)| {
                    let key = if f.occurrence == occ {
                        f.field
                    } else {
                        engine::related_key(f.occurrence & 0xFFF, f.field)
                    };
                    (key, text.clone())
                });
                (c.collect(), r.omit)
            })
            .collect()
    }

    /// The Find mode requests, as performed.
    fn app_requests(&self) -> Vec<engine::Request> {
        self.requests
            .iter()
            .map(|(c, omit)| engine::Request {
                criteria: c.iter().map(|(k, v)| (*k, v.clone())).collect(),
                omit: *omit,
            })
            .collect()
    }

    /// FND-08 §2.2: a find performed with `reqs` that found `found`
    /// records joins the recent finds at the top (an identical one moves
    /// there); saved find `saved` moves there itself.
    pub(crate) fn remember_find(
        &mut self,
        saved: Option<u32>,
        reqs: &[engine::Request],
        found: usize,
    ) {
        let stored = self.stored(reqs);
        if saved.is_none() && sf::normalize(&stored).is_empty() {
            return;
        }
        let n = u32::try_from(found).unwrap_or(u32::MAX);
        let lay = fmstore::update::Layout::default();
        let id = self.edit_finds(|b| match saved {
            Some(id) => sf::run_saved_find(b, id, n, lay).map(|_| id),
            None => sf::record_find(b, &stored, n, lay),
        });
        if let Some(id) = id {
            self.m5.find_session.shown(id);
            self.keep_cleared_finds();
        }
    }

    /// Records › Saved Finds › a saved or recent find: performed again.
    pub fn run_find(&mut self, id: u32) {
        let Some(f) = self.finds().finds.remove(&id) else {
            return;
        };
        let reqs = self.unstored(&f.requests);
        if reqs.is_empty() || !self.commit() {
            return;
        }
        self.requests = reqs;
        self.req = 0;
        (self.request, self.omit) = self.requests[0].clone();
        self.mark_request();
        self.perform_find_as(f.name.is_some().then_some(id));
    }

    /// *Effacer toutes les recherches récentes* (the file is not changed).
    /// FND-08 v1.2 §2.7: still empty after a restart, so the cleared
    /// entries are kept in the preferences, by file path.
    pub(crate) fn clear_recent_finds(&mut self) {
        let f = self.finds();
        self.m5.find_session.clear_recent(&f);
        self.keep_cleared_finds();
    }

    fn cleared_finds_key(&self) -> Option<String> {
        let p = self.doc.as_ref()?.path.as_ref()?;
        let p = p.to_string_lossy().replace('=', "%3D");
        Some(format!("cleared_finds:{p}"))
    }

    fn keep_cleared_finds(&self) {
        let Some(k) = self.cleared_finds_key() else {
            return;
        };
        let ids: Vec<_> = self
            .m5
            .find_session
            .hidden
            .iter()
            .map(u32::to_string)
            .collect();
        let mut p = crate::prefs::get();
        if p.value(&k) != ids.join(",") {
            p.extra.insert(k, ids.join(","));
            crate::prefs::set(p);
        }
    }

    /// The file just opened: its recent finds cleared before.
    #[cfg_attr(target_arch = "wasm32", allow(dead_code))]
    pub(crate) fn load_cleared_finds(&mut self) {
        let Some(k) = self.cleared_finds_key() else {
            return;
        };
        let v = crate::prefs::get().value(&k).to_string();
        self.m5.find_session.hidden = v.split(',').filter_map(|x| x.parse().ok()).collect();
    }

    /// The Saved Finds menu (§2.1) in this session.
    pub(crate) fn finds_menu(&self) -> sf::Menu {
        sf::menu(&self.finds(), &self.m5.find_session)
    }

    /// *Modifier les recherches enregistrées…* and step 149.
    pub(crate) fn open_finds_manager(&mut self) {
        self.m5.finds_manager = Some(FindsManager::default());
    }

    /// Saves the current find under `name` (tests).
    #[cfg(test)]
    pub fn save_find(&mut self, name: &str) {
        let reqs = self.stored(&self.app_requests());
        let lay = fmstore::update::Layout::default();
        self.edit_finds(|b| sf::save_find(b, &reqs, 0, name, lay));
    }

    /// View › View as Form / List / Table.
    pub(crate) fn set_view(&mut self, v: View) {
        if self.view != v {
            self.view = v;
            self.fire(fmp12::triggers::event::VIEW_CHANGE);
        }
    }

    /// Edit › Copy with no field active, and the record context menu's
    /// Copy Record (SCR-12 §2.5, §2.8; APP-10 §2.2): the Copy Record step,
    /// whose text `m5_frame` gives to the system clipboard (again, even
    /// when the same text was copied before).
    pub(crate) fn copy_record(&mut self) {
        if self.engine.is_none() {
            return;
        }
        self.m5.clip = None;
        let step = fmp12::scripts::Step::new(fmp12::scripts::id::COPY_RECORD);
        self.start_run(false, |e, h| e.start_step(h, &step));
    }

    /// Called once per frame before the layout is drawn: dialogs, the
    /// Revert snapshot, "keep sorted", the clipboard, the zoom, the
    /// debugger.
    pub fn m5_frame(&mut self, ctx: &egui::Context) {
        // Revert Record: the record's values before its first change.
        let editing = self.editing.is_some();
        if !editing && let (Some(t), Some(r)) = (self.table(), self.current_record()) {
            let rec = self
                .doc
                .as_ref()
                .and_then(|d| d.db.table(t)?.records.get(r).cloned());
            self.m5.snapshot = rec.map(|x| (t, r, x));
        }
        // Cut / Copy steps: to the OS clipboard.
        if let Some(c) = self.engine.as_ref().and_then(|e| e.clipboard.clone())
            && self.m5.clip.as_ref() != Some(&c)
        {
            ctx.copy_text(c.clone());
            self.m5.clip = Some(c);
        }
        // Install OnTimer Script: the script runs every interval while
        // no other script runs (as FileMaker, it waits for idle).
        match self.engine.as_ref().and_then(|e| e.timer.clone()) {
            Some(tm) => {
                let now = ctx.input(|i| i.time);
                let since = *self.m5.timer_at.get_or_insert(now);
                if now - since >= tm.interval {
                    if self.active.is_none() && self.trigger_queue.is_empty() {
                        self.trigger_queue.push_back((tm.script, tm.parameter));
                    }
                    self.m5.timer_at = Some(now);
                }
                let left = (since + tm.interval - now).max(0.05);
                ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
            None => self.m5.timer_at = None,
        }
        // Zoom (Set Zoom Level, View › Zoom).
        // ponytail: the whole UI zooms, menus included; zooming only the
        // layout needs a scaled painter in the drawing code.
        // Phone mode scales the layout alone (`phone.rs`).
        self.phone_frame(ctx);
        let zoom = if self.phone { 100 } else { self.win.zoom };
        if self.m5.zoom != zoom {
            self.m5.zoom = zoom;
            ctx.set_zoom_factor(zoom.clamp(25, 400) as f32 / 100.0);
        }
        self.sort_ui(ctx);
        self.goto_ui(ctx);
        self.finds_manager_ui(ctx);
        self.saved_find_ui(ctx);
        self.find_requests_ui(ctx);
        self.revert_ui(ctx);
        self.revert_request_ui(ctx);
        self.save_ui(ctx);
        self.app15_ui(ctx);
        self.debugger_window(ctx);
        self.script_ui_frame(ctx);
    }

    /// Opens the Sort Records dialog on the last sort order.
    pub fn open_sort(&mut self, for_script: bool) {
        if !for_script && !self.commit() {
            return;
        }
        let kept = self.table().and_then(|t| self.kept_sorts.get(&t));
        let kept = kept.cloned().unwrap_or_default();
        self.m5.sort = Some(SortDialog {
            pick: None,
            sel: None,
            kind: SortOrder::Ascending,
            // Checked until a sort says otherwise, as FileMaker opens it.
            keep: kept.keep || kept.keys.is_empty(),
            for_script,
            table_fields: false,
            blank_last: kept.blank_last,
            order: kept.keys,
        });
    }

    /// Records › Unsort Records: creation order.
    pub fn unsort(&mut self) {
        if !self.commit() {
            return;
        }
        let Some(tb) = self.table() else { return };
        self.found(tb).sort_unstable();
        self.sorted.insert(tb, false);
        self.current.insert(tb, 0);
        self.last_sort.remove(&tb);
    }

    /// Sorts by `keys`, which the kept sort and the dialog then use.
    pub(crate) fn sort_records(&mut self, keys: Vec<Key>, blank_last: bool, keep: bool) {
        let Some(t) = self.table() else { return };
        self.apply_sort(&keys, blank_last);
        let kept = Kept {
            keys,
            blank_last,
            keep,
        };
        self.kept_sorts.insert(t, kept);
    }

    /// FND-04 §2.8 « Conserver l'ordre de tri »: after a commit the found
    /// set is sorted again, while it still is the one that was sorted (not
    /// after a find, Show All or a script's sort).
    pub(crate) fn keep_sort(&mut self) {
        let kept = self.table().and_then(|t| self.kept_sorts.get(&t));
        let Some(k) = kept.filter(|k| k.keep && !k.keys.is_empty()).cloned() else {
            return;
        };
        let now = self.current_sort().iter().map(|k| k.0);
        if now.eq(k.keys.iter().map(|k| k.0)) {
            self.apply_sort(&k.keys, k.blank_last);
        }
    }

    /// Sorts the found set by `keys` (fields of the current table); the
    /// current record stays current (FND-04 §2.1).
    fn apply_sort(&mut self, keys: &[Key], blank_last: bool) {
        let Some(tb) = self.table() else { return };
        let Some(to) = self
            .doc
            .as_ref()
            .and_then(|d| d.layouts.get(self.layout))
            .map(|l| (l.table_occurrence & 0xFFF) as u32)
        else {
            return;
        };
        let refs: Vec<(FieldRef, SortOrder)> = keys
            .iter()
            .map(|(f, o)| {
                // A related field's key: its occurrence above the field.
                let r = FieldRef {
                    to: if f >> 16 == 0 { to } else { f >> 16 },
                    field: f & 0xFFFF,
                    repetition: 1,
                };
                (r, *o)
            })
            .collect();
        let current = self.current_record();
        let mut found = self.found(tb).clone();
        if let Some(d) = &self.doc {
            script::sort(&d.db, to, &mut found, &refs, blank_last);
        }
        let at = found.iter().position(|r| Some(*r) == current);
        self.found.insert(tb, found);
        self.sorted.insert(tb, !keys.is_empty());
        self.current.insert(tb, at.unwrap_or(0));
        let last = keys
            .iter()
            .map(|(f, o)| {
                let o = match o {
                    SortOrder::Descending => engine::Order::Descending,
                    _ => engine::Order::Ascending,
                };
                (*f, o)
            })
            .collect();
        self.last_sort.insert(tb, last);
    }

    /// The Sort dialog (« Tri »), drawn as FileMaker's WPF dialog as
    /// measured (VIS-08, `wpf.rs`).
    fn sort_ui(&mut self, ctx: &egui::Context) {
        use crate::wpf;
        let Some(mut st) = self.m5.sort.take() else {
            return;
        };
        let Some(tb) = self.table() else { return };
        let Some(d) = self.doc.as_ref() else { return };
        let table: Vec<(u32, String)> =
            d.db.table(tb)
                .map(|x| x.fields.iter().map(|f| (f.id, f.name.clone())).collect())
                .unwrap_or_default();
        let greyed = summary_fields(d.db.table(tb).map(|x| x.fields.as_slice()));
        // « Modèle actif »: the layout's fields, local ones first, each
        // group by name; related ones as Occurrence::Field.
        let lay = d.layouts.get(self.layout);
        let lto = lay.map_or(0, |l| (l.table_occurrence & 0xFFF) as u32);
        let mut on_layout: Vec<(u32, String)> = Vec::new();
        for o in lay.iter().flat_map(|l| &l.objects) {
            let Some((to, f, _)) = o.field.filter(|_| o.kind == fmp12::layouts::kind::FIELD) else {
                continue;
            };
            let (to, f) = ((to & 0xFFF) as u32, f as u32);
            let item = if to == lto || to == 0 {
                table.iter().find(|x| x.0 == f).cloned()
            } else {
                let occ = d.db.occurrences.iter().find(|x| x.id == to);
                let field =
                    d.db.table_of(to)
                        .and_then(|t| t.fields.iter().find(|x| x.id == f));
                occ.zip(field).map(|(oc, fl)| {
                    let name = format!("{}::{}", oc.name, fl.name);
                    (engine::related_key(to, f), name)
                })
            };
            if let Some(i) = item
                && !on_layout.iter().any(|x| x.0 == i.0)
            {
                on_layout.push(i);
            }
        }
        on_layout.sort_by_key(|(k, n)| (*k >> 16 != 0, n.to_lowercase()));
        let lists: Vec<(u32, String)> =
            d.db.value_lists
                .iter()
                .map(|v| (v.id, v.name.clone()))
                .collect();
        let lay_name = lay.map_or("", |l| l.name.as_str());
        let to_name =
            d.db.occurrences
                .iter()
                .find(|x| x.id == lto)
                .map_or("", |x| x.name.as_str());
        let sources = [
            (false, format!("{} (“  {lay_name} ”)", t("Current Layout"))),
            (true, format!("{} (“  {to_name} ”)", t("Current Table"))),
        ];
        let from_table = st.table_fields || on_layout.is_empty();
        let fields = if from_table { &table } else { &on_layout };
        let name = |k: u32| {
            table
                .iter()
                .chain(&on_layout)
                .find(|f| f.0 == k)
                .map_or(String::new(), |f| f.1.clone())
        };
        // None: still open; Some(None): cancel; Some(Some(keys)): sort.
        let mut done: Option<Option<Vec<Key>>> = None;
        let mut unsort = false;
        let title = if i18n::french() {
            "Tri"
        } else {
            "Sort Records"
        };
        // VIS-08: a 586 × 439 px client area.
        let sel = usize::from(from_table);
        let shut = wpf::dialog(
            ctx,
            "sort_records",
            title,
            [586.0, 439.0],
            |ui| match sort_body(
                ui, &mut st, fields, &greyed, &name, &lists, &sources, sel, false,
            ) {
                Some(SortEnd::Cancel) => done = Some(None),
                Some(SortEnd::Unsort) => {
                    unsort = true;
                    done = Some(None);
                }
                Some(SortEnd::Sort) => done = Some(Some(st.order.clone())),
                None => {}
            },
        );
        if shut {
            done = Some(None);
        }
        let Some(result) = done else {
            self.m5.sort = Some(st);
            return;
        };
        if st.for_script {
            self.m5.script_sort = Some(result.is_some());
        }
        if unsort {
            self.unsort();
        }
        if let Some(keys) = result {
            self.sort_records(keys, st.blank_last, st.keep);
        }
    }

    /// « Numéro » at VIS-49's rectangles: « Activer enregistrement [1]
    /// sur 2. », a 286 × 93 px WPF dialog. APP-13 §2.2: the same dialog
    /// for « Activer modèle » and « Activer requête », digits only, and a
    /// number outside 1…N gives the range alert, the dialog staying.
    fn goto_ui(&mut self, ctx: &egui::Context) {
        use crate::wpf::{self, INK, at};
        let Some((mut n, mut selected, to)) = self.m5.goto.take() else {
            return;
        };
        if to == GoTo::Record && self.table().is_none() {
            return;
        }
        let count = self.go_count(to);
        let blocked = self.m5.goto_range.is_some();
        let mut done = None;
        let shut = wpf::dialog(ctx, "go_to_record", t("Number"), [286.0, 93.0], |ui| {
            if blocked {
                ui.disable();
            }
            let o = wpf::origin(ui);
            let label = match (to, i18n::french()) {
                (GoTo::Record, _) => t("Go to record"),
                (GoTo::Layout, true) => "Activer modèle",
                (GoTo::Layout, false) => "Go to layout",
                (GoTo::Request, true) => "Activer requête",
                (GoTo::Request, false) => "Go to request",
            };
            wpf::text(ui, o, 8.0, 47.0, label, INK);
            if !selected {
                wpf::select_all(ui, label);
                selected = true;
            }
            let r = wpf::text_box(ui, at(o, [135.0, 44.0, 55.0, 22.0]), &mut n, label, true);
            if to != GoTo::Record {
                n.retain(|c| c.is_ascii_digit());
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                done = Some(true);
            }
            let of = if i18n::french() {
                format!("sur {count}.")
            } else {
                format!("of {count}.")
            };
            // The label box (61 px) the text sits in, as WPF exposes it.
            crate::chrome::region(ui, at(o, [196.0, 47.0, 61.0, 15.0]), &of);
            wpf::text(ui, o, 196.0, 47.0, &of, INK);
            if wpf::button(ui, at(o, [128.0, 91.0, 60.0, 22.0]), t("OK"), true, true).clicked() {
                done = Some(true);
            }
            if wpf::button(
                ui,
                at(o, [197.0, 91.0, 60.0, 22.0]),
                t("Cancel"),
                true,
                false,
            )
            .clicked()
            {
                done = Some(false);
            }
        });
        if shut && !blocked {
            done = Some(false);
        }
        if let Some(max) = self.m5.goto_range {
            let msg = range_message(max);
            let hit = wpf::alert(
                ctx,
                "go_to_range",
                [330.0, 130.0],
                (&msg, [58.0, 39.0]),
                None,
                &[("OK", [250.0, 99.0, 60.0, 22.0])],
            );
            if hit.is_some() {
                self.m5.goto_range = None;
            }
            self.m5.goto = Some((n, selected, to));
            return;
        }
        match done {
            None => self.m5.goto = Some((n, selected, to)),
            Some(true) => {
                let k = n.trim().parse::<usize>().unwrap_or(0);
                if !self.go_to_number(to, k) {
                    self.m5.goto_range = Some(count);
                    self.m5.goto = Some((n, selected, to));
                }
            }
            Some(false) => {}
        }
    }

    /// « Spécifier les options de la recherche enregistrée » at VIS-53's
    /// rectangles (a 442 × 183 px WPF dialog, no close box): *Nom :*,
    /// *Avancées…* (« Requêtes de recherche », §2.3.1), *Enregistrer*,
    /// *Annuler*.
    fn saved_find_ui(&mut self, ctx: &egui::Context) {
        use crate::wpf::{self, at};
        let Some(mut name) = self.m5.save_name.take() else {
            return;
        };
        let mut done = None;
        let mut advanced = false;
        let mut selected = self.m5.save_selected;
        let title = t("Specify Options for the Saved Find");
        wpf::dialog_no_close(ctx, "save_find", title, [442.0, 183.0], |ui| {
            let o = wpf::origin(ui);
            let (intro, shown) = if i18n::french() {
                (
                    "Spécifier un nom représentant les critères de cette requête de recherche. Vous pouvez également modifier les critères qui seront enregistrés.",
                    "Spécifier un nom représentant les critères de cette requête de recherche. Vous
pouvez également modifier les critères qui seront enregistrés.",
                )
            } else {
                let s = "Specify a name that represents the criteria of this find request. You can also modify the criteria that will be saved.";
                (s, s)
            };
            wpf::para_lines(ui, at(o, [11.0, 42.0, 407.0, 30.0]), intro, shown);
            let label = t("Name:");
            wpf::text_right(ui, o, 65.0, 104.0, label);
            if !selected {
                wpf::select_all(ui, label);
                selected = true;
            }
            wpf::text_box(
                ui,
                at(o, [71.0, 100.0, 325.0, 22.0]),
                &mut name,
                label,
                true,
            );
            if wpf::button(
                ui,
                at(o, [11.0, 180.0, 114.0, 22.0]),
                t("Advanced…"),
                true,
                false,
            )
            .clicked()
            {
                advanced = true;
            }
            let ok = !name.trim().is_empty();
            if wpf::button(ui, at(o, [278.0, 180.0, 75.0, 22.0]), t("Save"), ok, true).clicked() {
                done = Some(true);
            }
            if wpf::button(
                ui,
                at(o, [358.0, 180.0, 75.0, 22.0]),
                t("Cancel"),
                true,
                false,
            )
            .clicked()
            {
                done = Some(false);
            }
        });
        self.m5.save_selected = selected;
        if advanced {
            self.m5.find_requests = Some(RequestsEditor {
                reqs: self.m5.save_reqs.clone(),
                ..RequestsEditor::default()
            });
        }
        match done {
            None => self.m5.save_name = Some(name),
            Some(true) => {
                let reqs = std::mem::take(&mut self.m5.save_reqs);
                let found = self.table().map_or(0, |t| self.found(t).len());
                let found = u32::try_from(found).unwrap_or(u32::MAX);
                let name = name.trim().to_string();
                let lay = fmstore::update::Layout::default();
                // ponytail: written at once; the manager's *Annuler* does
                // not undo it.
                match self.m5.save_id.take() {
                    Some(id) => {
                        self.edit_finds(|b| sf::update_saved_find(b, id, &reqs, &name, lay));
                    }
                    None => {
                        self.edit_finds(|b| sf::save_find(b, &reqs, found, &name, lay));
                    }
                }
            }
            Some(false) => self.m5.save_id = None,
        }
    }

    /// A stored criterion's field as the request editor names it:
    /// `occurrence::field`.
    fn criterion_name(&self, f: fmstore::scripts::FieldRef) -> String {
        let Some(d) = self.doc.as_ref() else {
            return String::new();
        };
        let to = f.occurrence & 0xFFF;
        let occ = d.db.occurrences.iter().find(|o| o.id == to);
        let field =
            d.db.table_of(to)
                .and_then(|t| t.fields.iter().find(|x| x.id == f.field));
        format!(
            "{}::{}",
            occ.map_or("", |o| o.name.as_str()),
            field.map_or("", |x| x.name.as_str())
        )
    }

    /// « Requêtes de recherche » (FND-08 §2.3.1): one row per request,
    /// *Action* | *Critères*; *Nouveau…* and *Modifier…* open « Modifier
    /// une requête de recherche » over it; *OK* gives the requests back to
    /// the save dialog. ponytail: no VIS sheet for either dialog, the
    /// rectangles are BaseCraft's.
    fn find_requests_ui(&mut self, ctx: &egui::Context) {
        use crate::chrome::rgb;
        use crate::wpf::{self, INK, at};
        let Some(mut e) = self.m5.find_requests.take() else {
            return;
        };
        let rows: Vec<(String, String)> = e
            .reqs
            .iter()
            .map(|r| {
                // 🔸 the omit choice's label: left empty.
                let action = if r.omit { "" } else { t("Find Records") };
                let crit: Vec<String> = r
                    .criteria
                    .iter()
                    .map(|(f, x)| format!("{}: [{x}]", self.criterion_name(*f)))
                    .collect();
                (action.to_string(), crit.join(" ET "))
            })
            .collect();
        let mut done = None;
        let mut open = None;
        wpf::dialog_no_close(
            ctx,
            "find_requests",
            t("Find Requests"),
            [600.0, 290.0],
            |ui| {
                let o = wpf::origin(ui);
                let list = at(o, [11.0, 41.0, 578.0, 230.0]);
                wpf::list_box(ui, list, rgb(0xB7D9ED));
                crate::chrome::region(ui, list, &format!("{} {}", list_word(), t("Find Requests")));
                let p = ui.painter();
                p.rect_filled(at(o, [212.0, 42.0, 1.0, 20.0]), 0.0, rgb(0xF2F2F2));
                p.rect_filled(at(o, [12.0, 61.0, 576.0, 1.0]), 0.0, rgb(0xF2F2F2));
                wpf::text(ui, o, 17.0, 45.0, t("Action"), INK);
                wpf::text(ui, o, 217.0, 45.0, t("Criteria"), INK);
                let mut y = 62.0;
                for (i, (action, crit)) in rows.iter().enumerate() {
                    if y + 20.0 > 270.0 {
                        break;
                    }
                    let rr = at(o, [12.0, y, 576.0, 20.0]);
                    if e.sel == Some(i) {
                        ui.painter().rect_filled(rr, 0.0, rgb(0xCCE8FF));
                    }
                    let hits = [
                        wpf::row(ui, rr, ("find_requests", i)),
                        wpf::cell(ui, at(o, [17.0, y + 3.0, 0.0, 15.0]), 190.0, action, INK),
                        wpf::cell(ui, at(o, [217.0, y + 3.0, 0.0, 15.0]), 366.0, crit, INK),
                    ];
                    if hits.iter().any(|h| h.clicked()) {
                        e.sel = Some(i);
                    }
                    if hits.iter().any(|h| h.double_clicked()) {
                        open = Some(Some(i));
                    }
                    y += 20.0;
                }
                let b = |x: f32, w: f32| at(o, [x, 286.0, w, 22.0]);
                let sel = e.sel.filter(|&i| i < e.reqs.len());
                if wpf::button(ui, b(11.0, 90.0), t("New…"), true, false).clicked() {
                    open = Some(None);
                }
                if wpf::button(ui, b(106.0, 90.0), t("Edit…"), sel.is_some(), false).clicked() {
                    open = Some(sel);
                }
                if wpf::button(ui, b(201.0, 90.0), t("Duplicate"), sel.is_some(), false).clicked()
                    && let Some(i) = sel
                {
                    e.reqs.insert(i + 1, e.reqs[i].clone());
                    e.sel = Some(i + 1);
                }
                if wpf::button(ui, b(296.0, 90.0), t("Delete"), sel.is_some(), false).clicked()
                    && let Some(i) = sel
                {
                    e.reqs.remove(i);
                    e.sel = None;
                }
                if wpf::button(ui, b(434.0, 75.0), t("OK"), true, true).clicked() {
                    done = Some(true);
                }
                if wpf::button(ui, b(514.0, 75.0), t("Cancel"), true, false).clicked() {
                    done = Some(false);
                }
            },
        );
        if e.edit.is_none()
            && let Some(i) = open
        {
            let req = i.and_then(|i| e.reqs.get(i)).cloned().unwrap_or_default();
            let occ = self.layout_occurrence() & 0xFFF;
            e.edit = Some((
                i,
                RequestEdit {
                    req,
                    occ,
                    ..RequestEdit::default()
                },
            ));
        }
        if let Some((i, mut r)) = e.edit.take() {
            match self.request_edit_ui(ctx, &mut r) {
                None => e.edit = Some((i, r)),
                Some(true) => match i {
                    Some(i) if i < e.reqs.len() => e.reqs[i] = r.req,
                    _ => {
                        e.reqs.push(r.req);
                        e.sel = Some(e.reqs.len() - 1);
                    }
                },
                Some(false) => {}
            }
        }
        match done {
            None => self.m5.find_requests = Some(e),
            Some(true) => self.m5.save_reqs = sf::normalize(&e.reqs),
            Some(false) => {}
        }
    }

    /// « Modifier une requête de recherche » (FND-08 §2.3.1, the request
    /// editor of FND-01's stored requests). `Some(true)`: OK.
    /// ponytail: *Valeur n°* is shown greyed at 1, the stored criteria have
    /// no repetition (§2.4).
    fn request_edit_ui(&self, ctx: &egui::Context, r: &mut RequestEdit) -> Option<bool> {
        use crate::chrome::rgb;
        use crate::toolbar::OPERATORS;
        use crate::wpf::{self, INK, at};
        let d = self.doc.as_ref()?;
        let occs: Vec<(u32, String)> =
            d.db.occurrences
                .iter()
                .map(|o| (o.id, o.name.clone()))
                .collect();
        let fields: Vec<(u32, String)> =
            d.db.table_of(r.occ)
                .map(|t| t.fields.iter().map(|f| (f.id, f.name.clone())).collect())
                .unwrap_or_default();
        let crits: Vec<(String, String)> = r
            .req
            .criteria
            .iter()
            .map(|(f, x)| (self.criterion_name(*f), x.clone()))
            .collect();
        // The layout's occurrence as `stored` writes it, else a reference.
        let lay = self.layout_occurrence();
        let stored_occ = |to: u32| {
            if to == lay & 0xFFF {
                lay
            } else {
                0x104000 | to
            }
        };
        let mut done = None;
        let title = t("Edit Find Request");
        wpf::dialog_no_close(ctx, "edit_find_request", title, [620.0, 470.0], |ui| {
            let o = wpf::origin(ui);
            let intro = if i18n::french() {
                "Ce panneau permet de créer ou de modifier une requête de rech., utilisée pour la recherche ou l'exclusion d'enregistrements. Vous pouvez spécifier des critères pour une ou plusieurs rubriques dans une même requête de recherche et inclure des variables."
            } else {
                "This panel lets you create or edit a find request, used to find or omit records. You can specify criteria for one or more fields in one find request and include variables."
            };
            wpf::para(ui, at(o, [11.0, 41.0, 598.0, 45.0]), intro);
            // *Action :* the find choice only (🔸 the omit choice's label).
            wpf::text(ui, o, 11.0, 98.0, t("Action:"), INK);
            let action = t("Find Records");
            wpf::combo(
                ui,
                at(o, [70.0, 94.0, 250.0, 21.0]),
                "find_request_action",
                action,
                true,
                &[(0, action, true)],
            );
            // The criteria: *Rubrique* | *Critères*.
            let list = at(o, [11.0, 125.0, 598.0, 150.0]);
            wpf::list_box(ui, list, rgb(0xB7D9ED));
            let p = ui.painter();
            p.rect_filled(at(o, [262.0, 126.0, 1.0, 20.0]), 0.0, rgb(0xF2F2F2));
            p.rect_filled(at(o, [12.0, 145.0, 596.0, 1.0]), 0.0, rgb(0xF2F2F2));
            wpf::text(ui, o, 17.0, 129.0, t("Field"), INK);
            wpf::text(ui, o, 267.0, 129.0, t("Criteria"), INK);
            let mut y = 146.0;
            for (i, (name, text)) in crits.iter().enumerate() {
                if y + 20.0 > 274.0 {
                    break;
                }
                let rr = at(o, [12.0, y, 596.0, 20.0]);
                if r.sel == Some(i) {
                    ui.painter().rect_filled(rr, 0.0, rgb(0xCCE8FF));
                }
                let hits = [
                    wpf::row(ui, rr, ("find_request_crit", i)),
                    wpf::cell(ui, at(o, [17.0, y + 3.0, 0.0, 15.0]), 240.0, name, INK),
                    wpf::cell(ui, at(o, [267.0, y + 3.0, 0.0, 15.0]), 336.0, text, INK),
                ];
                if hits.iter().any(|h| h.clicked()) {
                    r.sel = Some(i);
                    let (f, x) = &r.req.criteria[i];
                    r.occ = f.occurrence & 0xFFF;
                    r.field = Some(f.field);
                    r.text = x.clone();
                }
                y += 20.0;
            }
            // *Rechercher des enregistrements quand :* an occurrence and
            // its fields.
            wpf::text(ui, o, 11.0, 286.0, t("Find records when:"), INK);
            let cur = occs
                .iter()
                .find(|x| x.0 == r.occ)
                .map_or("", |x| x.1.as_str());
            let items: Vec<_> = occs
                .iter()
                .map(|(id, n)| (*id, n.as_str(), *id == r.occ))
                .collect();
            if let Some(id) = wpf::combo(
                ui,
                at(o, [11.0, 304.0, 250.0, 21.0]),
                "find_request_occ",
                cur,
                true,
                &items,
            ) && id != r.occ
            {
                r.occ = id;
                r.field = None;
            }
            let fl = at(o, [11.0, 330.0, 250.0, 130.0]);
            wpf::list_box(ui, fl, rgb(0xABADB3));
            crate::chrome::region(ui, fl, &format!("{} {}", list_word(), t("Fields")));
            let mut y = 331.0;
            for (id, name) in &fields {
                if y + 18.0 > 459.0 {
                    break;
                }
                let rr = at(o, [12.0, y, 248.0, 18.0]);
                if r.field == Some(*id) {
                    ui.painter().rect_filled(rr, 0.0, rgb(0xCCE8FF));
                }
                let hits = [
                    wpf::row(ui, rr, ("find_request_field", *id)),
                    wpf::cell(ui, at(o, [16.0, y + 2.0, 0.0, 15.0]), 240.0, name, INK),
                ];
                if hits.iter().any(|h| h.clicked()) {
                    r.field = Some(*id);
                }
                y += 18.0;
            }
            // *Valeur n° :*, *Critères :*, *Insérer un opérateur*.
            wpf::text(ui, o, 280.0, 308.0, t("Repetition:"), INK);
            let mut rep = "1".to_string();
            wpf::text_box(
                ui,
                at(o, [350.0, 304.0, 50.0, 22.0]),
                &mut rep,
                t("Repetition:"),
                false,
            );
            wpf::text(ui, o, 280.0, 336.0, t("Criteria:"), INK);
            wpf::text_box(
                ui,
                at(o, [280.0, 354.0, 329.0, 22.0]),
                &mut r.text,
                t("Criteria:"),
                true,
            );
            let names: Vec<String> = OPERATORS
                .iter()
                .map(|(op, what)| format!("{op}   {}", crate::toolbar::tx(what)))
                .collect();
            let items: Vec<_> = names
                .iter()
                .enumerate()
                .map(|(i, n)| (i, n.as_str(), false))
                .collect();
            // ponytail: the operator goes at the end of the text, not at
            // the cursor.
            let op = at(o, [280.0, 384.0, 180.0, 21.0]);
            wpf::region(ui, op, t("Insert Operator"));
            if let Some(i) = wpf::combo(
                ui,
                op,
                "find_request_op",
                t("Insert Operator"),
                true,
                &items,
            ) {
                r.text.push_str(OPERATORS[i].0);
            }
            // *Ajouter*, *Modifier*, *Supprimer*: greyed until a field and
            // a criterion are given (*Supprimer*: a criterion selected).
            let given = r.field.is_some() && !r.text.is_empty();
            let crit = (
                fmstore::scripts::FieldRef {
                    occurrence: stored_occ(r.occ),
                    field: r.field.unwrap_or_default(),
                },
                r.text.clone(),
            );
            let sel = r.sel.filter(|&i| i < r.req.criteria.len());
            let b = |x: f32, y: f32, w: f32| at(o, [x, y, w, 22.0]);
            if wpf::button(ui, b(280.0, 414.0, 80.0), t("Add"), given, false).clicked() {
                r.req.criteria.push(crit.clone());
                r.sel = Some(r.req.criteria.len() - 1);
            }
            if wpf::button(
                ui,
                b(365.0, 414.0, 80.0),
                t("Change"),
                given && sel.is_some(),
                false,
            )
            .clicked()
                && let Some(i) = sel
            {
                r.req.criteria[i] = crit;
            }
            if wpf::button(ui, b(450.0, 414.0, 80.0), t("Remove"), sel.is_some(), false).clicked()
                && let Some(i) = sel
            {
                r.req.criteria.remove(i);
                r.sel = None;
            }
            if wpf::button(ui, b(454.0, 470.0, 75.0), t("OK"), true, true).clicked() {
                done = Some(true);
            }
            if wpf::button(ui, b(534.0, 470.0, 75.0), t("Cancel"), true, false).clicked() {
                done = Some(false);
            }
        });
        done
    }

    /// « Modifier les recherches enregistrées »: *Afficher par :*, the
    /// list (*Nom*, *Critères de requête de recherche (récapitulatif)*),
    /// *Modifier…* (the save dialog on the selected find), *Supprimer*
    /// (written on OK), *OK* and *Annuler*. ponytail: *Nouveau…* and
    /// *Dupliquer* are greyed (not specified), and *tri personnalisé*
    /// keeps creation order (no dragging).
    fn finds_manager_ui(&mut self, ctx: &egui::Context) {
        use crate::chrome::rgb;
        use crate::wpf::{self, INK, at};
        let Some(mut m) = self.m5.finds_manager.take() else {
            return;
        };
        let rows = self
            .doc
            .as_ref()
            .and_then(|d| sf::manager(d.file.bytes(), &m.order).ok())
            .unwrap_or_default();
        let mut done = None;
        let mut edit = None;
        let title = t("Edit Saved Finds");
        // VIS-54: a 666 × 347 px WPF dialog with no close box.
        wpf::dialog_no_close(ctx, "saved_finds_manager", title, [666.0, 347.0], |ui| {
            let o = wpf::origin(ui);
            let (intro, shown) = if i18n::french() {
                (
                    "Utilisez ce panneau pour modifier la liste de toutes les recherches enregistrées. Vous pouvez créer, supprimer et dupliquer des recherches enregistrées figurant dans la liste Recherches enregistrées. Vous pouvez également renommer une recherche enregistrée ou en modifier les critères de recherche.",
                    "Utilisez ce panneau pour modifier la liste de toutes les recherches enregistrées. Vous pouvez créer, supprimer et dupliquer
des recherches enregistrées figurant dans la liste Recherches enregistrées. Vous pouvez également renommer une
recherche enregistrée ou en modifier les critères de recherche.",
                )
            } else {
                let s = "Use this panel to edit the list of all saved finds. You can create, delete and duplicate saved finds in the Saved Finds list. You can also rename a saved find or edit its find criteria.";
                (s, s)
            };
            wpf::para_lines(ui, at(o, [11.0, 41.0, 636.0, 45.0]), intro, shown);
            let view_by = t("View by:");
            wpf::text(ui, o, 412.0, 103.0, view_by, INK);
            let label = |o: &sf::ManagerOrder| match o {
                sf::ManagerOrder::Name => t("name"),
                sf::ManagerOrder::Creation => t("creation order"),
                sf::ManagerOrder::Custom(_) => t("custom order"),
            };
            let orders = [
                sf::ManagerOrder::Name,
                sf::ManagerOrder::Creation,
                sf::ManagerOrder::Custom(Vec::new()),
            ];
            let items: Vec<_> = orders
                .iter()
                .enumerate()
                .map(|(i, x)| (i, label(x), *x == m.order))
                .collect();
            let r = at(o, [489.0, 99.0, 168.0, 21.0]);
            let cur = label(&m.order);
            if let Some(i) = wpf::combo_look(ui, r, "finds_order", cur, true, &items, true) {
                m.order = orders[i].clone();
            }
            let named = format!("{} {view_by}", list_word());
            wpf::region(ui, r, &named);
            // The list: a header row, then 20 px rows.
            let list = at(o, [11.0, 130.0, 646.0, 183.0]);
            wpf::list_box(ui, list, rgb(0xB7D9ED));
            let named = format!("{} {}", list_word(), t("Find Request List"));
            crate::chrome::region(ui, list, &named);
            let head = at(o, [12.0, 131.0, 644.0, 20.0]);
            let p = ui.painter();
            for x in [212.0, 650.0] {
                p.rect_filled(at(o, [x, 131.0, 1.0, 20.0]), 0.0, rgb(0xF2F2F2));
            }
            p.rect_filled(head.with_min_y(head.max.y - 1.0), 0.0, rgb(0xF2F2F2));
            wpf::text(ui, o, 17.0, 134.0, t("Name"), INK);
            wpf::text(
                ui,
                o,
                217.0,
                134.0,
                t("Find Request Criteria (Summary)"),
                INK,
            );
            let mut y = 151.0;
            for r in rows.iter().filter(|r| !m.deleted.contains(&r.id)) {
                if y + 20.0 > 312.0 {
                    break;
                }
                let rr = at(o, [12.0, y, 644.0, 20.0]);
                if m.sel == Some(r.id) {
                    ui.painter().rect_filled(rr, 0.0, rgb(0xCCE8FF));
                }
                let hits = [
                    wpf::row(ui, rr, ("finds", r.id)),
                    wpf::cell(ui, at(o, [17.0, y + 3.0, 0.0, 15.0]), 190.0, &r.name, INK),
                    wpf::cell(
                        ui,
                        at(o, [217.0, y + 3.0, 0.0, 15.0]),
                        430.0,
                        &r.summary,
                        INK,
                    ),
                ];
                if hits.iter().any(|h| h.clicked()) {
                    m.sel = Some(r.id);
                }
                y += 20.0;
            }
            let b = |x: f32, y: f32, w: f32| at(o, [x, y, w, 22.0]);
            // ponytail: New and Duplicate greyed in BaseCraft (New is
            // FileMaker's default button).
            wpf::button(ui, b(11.0, 346.0, 105.0), t("New…"), false, false);
            let sel = m.sel.filter(|s| !m.deleted.contains(s));
            if wpf::button(ui, b(121.0, 346.0, 105.0), t("Edit…"), sel.is_some(), false).clicked()
            {
                edit = sel;
            }
            wpf::button(ui, b(231.0, 346.0, 105.0), t("Duplicate"), false, false);
            if wpf::button(
                ui,
                b(341.0, 346.0, 105.0),
                t("Delete"),
                sel.is_some(),
                false,
            )
            .clicked()
            {
                m.deleted.extend(sel);
            }
            if wpf::button(ui, b(503.0, 344.0, 75.0), t("OK"), true, false).clicked() {
                done = Some(true);
            }
            if wpf::button(ui, b(581.0, 344.0, 75.0), t("Cancel"), true, false).clicked() {
                done = Some(false);
            }
        });
        if let Some(f) = edit.and_then(|id| self.finds().finds.remove(&id)) {
            self.m5.save_name = f.name;
            self.m5.save_selected = false;
            self.m5.save_reqs = f.requests;
            self.m5.save_id = Some(f.id);
        }
        match done {
            None => self.m5.finds_manager = Some(m),
            Some(true) => {
                let lay = fmstore::update::Layout::default();
                for id in m.deleted {
                    self.edit_finds(|b| sf::delete_saved_find(b, id, lay));
                }
            }
            Some(false) => {}
        }
    }

    /// Layout Setup › "Save record changes automatically" (on unless the
    /// current layout turns it off).
    pub fn auto_save(&self) -> bool {
        self.doc
            .as_ref()
            .and_then(|d| d.layouts.get(self.layout))
            .is_none_or(|l| l.options & fmp12::layouts::setup::NO_AUTO_SAVE == 0)
    }

    pub fn ask_save(&mut self) {
        self.m5.ask_save = true;
    }

    /// Leaving a modified record with automatic saving off: Save commits
    /// it, Don't Save reverts it, Cancel stays in it.
    ///
    /// ponytail: the action that left the record is not done after the
    /// answer (FileMaker goes on with it); the user does it again.
    fn save_ui(&mut self, ctx: &egui::Context) {
        if !self.m5.ask_save {
            return;
        }
        // VIS-70: 347 × 132 px, the message at (61, 39).
        let done = crate::wpf::alert_wide(
            ctx,
            "save_record",
            [347.0, 132.0],
            (t("Save changes to this record?"), [61.0, 39.0], 276.0),
            &[
                (t("Don't Save"), [61.0, 99.0, 105.0, 22.0]),
                (t("Save"), [198.0, 99.0, 70.0, 22.0]),
                (t("Cancel"), [277.0, 99.0, 60.0, 22.0]),
            ],
        );
        let Some(i) = done else { return };
        self.m5.ask_save = false;
        match i {
            1 => {
                self.commit_record();
            }
            0 => self.revert_record(),
            _ => {}
        }
    }

    fn revert_ui(&mut self, ctx: &egui::Context) {
        if !self.m5.revert {
            return;
        }
        // VIS-56: 339 × 134 px, the message at (58, 39).
        let done = crate::wpf::alert(
            ctx,
            "revert_record",
            [339.0, 134.0],
            (t("Revert record to last saved version?"), [58.0, 39.0]),
            None,
            &[
                (t("Revert"), [205.0, 103.0, 60.0, 22.0]),
                (t("Cancel"), [274.0, 103.0, 60.0, 22.0]),
            ],
        );
        if let Some(i) = done {
            self.m5.revert = false;
            if i == 0 {
                self.revert_record();
            }
        }
    }

    /// APP-13 §2.3: « Souhaitez-vous annuler toutes les modifications
    /// apportées à cette requête de recherche depuis son activation ? »,
    /// *Rétablir* / *Annuler*.
    fn revert_request_ui(&mut self, ctx: &egui::Context) {
        if !self.m5.revert_request {
            return;
        }
        let msg = if i18n::french() {
            "Souhaitez-vous annuler toutes les modifications apportées à cette requête de recherche depuis son activation ?"
        } else {
            "Revert this find request to the way it was when it became active?"
        };
        let done = crate::wpf::alert(
            ctx,
            "revert_request",
            [339.0, 134.0],
            (msg, [58.0, 39.0]),
            None,
            &[
                (t("Revert"), [205.0, 103.0, 60.0, 22.0]),
                (t("Cancel"), [274.0, 103.0, 60.0, 22.0]),
            ],
        );
        if let Some(i) = done {
            self.m5.revert_request = false;
            if i == 0 {
                self.revert_request(ctx);
            }
        }
    }

    /// There is something for Revert Record to give back.
    fn revertible(&self) -> bool {
        if let Some(new) = self.created {
            return self.editing.is_none_or(|e| e == new);
        }
        let snapshot = self.m5.snapshot.as_ref().map(|s| (s.0, s.1));
        self.editing.is_some() && self.editing == snapshot || self.foreign_pending()
    }

    /// Puts back the values the record had before its first change.
    pub fn revert_record(&mut self) {
        // OnRecordRevert's script may move, commit or delete the record.
        if !self.revertible() || !self.record_revert() || !self.revertible() {
            return;
        }
        // Other files' records go back with it (a portal's rows), or alone.
        let foreign = self.foreign_pending();
        // SCR-14 §2: a new record is removed.
        if let Some(new) = self.created {
            if foreign {
                self.revert_foreign();
            }
            self.revert_lines(Some(new));
            self.created = None;
            self.editing = None;
            self.edits.undo.clear();
            self.changed(new.0);
            self.fire(fmp12::triggers::event::RECORD_LOAD);
            return;
        }
        if foreign {
            self.revert_foreign();
        }
        self.revert_lines(None);
        // Read last: the record moves when added lines of its table go.
        let own = self.editing.zip(self.m5.snapshot.clone());
        let own = own.filter(|(e, s)| *e == (s.0, s.1));
        let Some(((t, r), (.., rec))) = own else {
            self.editing = None;
            return;
        };
        if let Some(d) = self.doc.as_mut() {
            d.db.release(t, r);
            if let Some(tb) = d.db.tables.iter_mut().find(|x| x.id == t)
                && let Some(x) = tb.records.get_mut(r)
            {
                *x = rec;
            }
        }
        self.editing = None;
    }
}

/// FileMaker's zoom levels.
const LEVELS: [u32; 8] = [25, 50, 75, 100, 150, 200, 300, 400];

pub(crate) fn zoom_step(z: u32, up: bool) -> u32 {
    let z = if z == 0 { 100 } else { z };
    if up {
        LEVELS.iter().copied().find(|l| *l > z).unwrap_or(400)
    } else {
        LEVELS.iter().rev().copied().find(|l| *l < z).unwrap_or(25)
    }
}
