//! File › Manage › Custom Functions…: the list of the file's custom
//! functions (name, parameters, availability, folders as FileMaker shows
//! them), and an editor for one function. OK writes the changes into the
//! file in memory (`fmp12::schema_edit`), saved with the file.

use eframe::egui;
use fmp12::custom_functions::Kind;
use fmp12::schema_edit::CustomFunctionSpec;

use eframe::egui::{Color32, Stroke, StrokeKind::Inside};

use crate::chrome::{self, rgb};
use crate::{App, i18n, wpf};

/// UI strings: English keys, French as FileMaker 26's French UI writes them.
pub fn t(key: &'static str) -> &'static str {
    if !i18n::french() {
        return key;
    }
    match key {
        "Custom Functions…" => "Fonctions personnalisées…",
        "Manage Custom Functions" => "Gérer les fonctions personnalisées",
        "Function Name" => "Nom de fonction",
        "Parameters" => "Paramètres",
        "Availability" => "Disponibilité",
        "All accounts" => "Tous les comptes",
        "Only accounts assigned full access privileges" => "Comptes avec accès intégral uniquement",
        "New" => "Nouveau",
        "Duplicate" => "Dupliquer",
        "Delete" => "Supprimer",
        "Function name:" => "Nom de la fonction :",
        "Function parameters (separated by ;):" => "Paramètres de la fonction (séparés par ;) :",
        "Calculation:" => "Calcul :",
        "OK" => "OK",
        "Cancel" => "Annuler",
        "function(s)" => "fonction(s)",
        "Folder" => "Dossier",
        "Edit" => "Modifier",
        "for" => "pour",
        "Import" => "Importer",
        "View by:" => "Afficher par :",
        "creation order" => "ordre de création",
        "function name" => "nom de fonction",
        "Show All" => "Afficher tout",
        "Search" => "Recherche",
        "Edit Custom Function" => "Modifier la fonction personnalisée",
        INTRO => {
            "Les fonctions personnalisées peuvent être utilisées dans tous les calculs et \
             copiées, collées ou\nimportées d'un fichier à un autre. Ces fonctions sont \
             répertoriées dans la catégorie Fonction\npersonnalisée de la boîte de dialogue \
             Calcul."
        }
        _ => key,
    }
}

/// The intro above the list (its line breaks FileMaker's, VIS-37).
const INTRO: &str = "Custom functions can be used in any calculation and copied, pasted or\n\
                     imported from one file to another. They are listed in the Custom\n\
                     Functions category of the Specify Calculation dialog.";

/// One function being edited.
#[derive(Clone, Debug, Default)]
struct Row {
    /// `None` for a function added in the dialog.
    id: Option<u32>,
    folder: Option<String>,
    name: String,
    /// As FileMaker lists them: `a ; b`.
    params: String,
    formula: String,
    full_access_only: bool,
    changed: bool,
}

impl Row {
    fn spec(&self) -> CustomFunctionSpec {
        CustomFunctionSpec {
            name: self.name.trim().to_string(),
            params: self
                .params
                .split(';')
                .map(str::trim)
                .filter(|p| !p.is_empty())
                .map(str::to_string)
                .collect(),
            formula: self.formula.clone(),
            full_access_only: self.full_access_only,
        }
    }
}

#[derive(Clone, Debug, Default)]
struct Dialog {
    rows: Vec<Row>,
    selected: Option<usize>,
    deleted: Vec<u32>,
    error: Option<String>,
    /// The row open in the editor and its state before (`None`: new).
    editing: Option<(usize, Option<Row>)>,
    by_name: bool,
    folder: Option<String>,
    search: String,
}

fn dialog_id() -> egui::Id {
    egui::Id::NULL.with("manage_custom_functions")
}

impl App {
    /// Opens Manage Custom Functions for the open file.
    pub(crate) fn open_custom_functions(&mut self, ctx: &egui::Context) {
        let Some(d) = self.doc.as_ref() else { return };
        let cf = &d.db.custom_functions;
        let mut folders: Vec<String> = Vec::new();
        let mut rows = Vec::new();
        for f in &cf.list {
            match f.kind {
                Kind::Folder => folders.push(f.name.clone()),
                Kind::FolderEnd => {
                    folders.pop();
                }
                Kind::Function => rows.push(Row {
                    id: Some(f.id),
                    folder: folders.last().cloned(),
                    name: f.name.clone(),
                    params: f.params.join(" ; "),
                    formula: cf.formulas.get(&f.id).cloned().unwrap_or_default(),
                    full_access_only: f.full_access_only,
                    changed: false,
                }),
            }
        }
        let dlg = Dialog {
            selected: (!rows.is_empty()).then_some(0),
            rows,
            ..Default::default()
        };
        ctx.data_mut(|m| m.insert_temp(dialog_id(), dlg));
    }

    /// Shows Manage Custom Functions while it is open.
    pub(crate) fn custom_functions_dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dlg) = ctx.data(|m| m.get_temp::<Dialog>(dialog_id())) else {
            return;
        };
        let title = self.doc.as_ref().map_or(String::new(), |d| {
            format!("{} {} “{}”", t("Manage Custom Functions"), t("for"), d.name)
        });
        let mut close = None;
        // VIS-37: a 784 × 301 px client area, drawn as VIS-06.
        let shut = wpf::dialog(
            ctx,
            "manage_custom_functions",
            &title,
            [784.0, 301.0],
            |ui| {
                close = list(ui, &mut dlg).or(close);
                editor(ui, &mut dlg);
            },
        );
        if shut {
            close = Some(false);
        }
        self.custom_function_clipboard(ctx, &mut dlg);
        let done = match close {
            Some(false) => true,
            Some(true) => match self.apply_custom_functions(&dlg) {
                Ok(()) => true,
                Err(e) => {
                    dlg.error = Some(e);
                    false
                }
            },
            None => false,
        };
        ctx.data_mut(|m| {
            if done {
                m.remove::<Dialog>(dialog_id());
            } else {
                m.insert_temp(dialog_id(), dlg);
            }
        });
    }

    /// Ctrl+C on the selected function (one already in the file) writes
    /// `Mac-XMFN`; Ctrl+V pastes one into the file at once (IO-08: a taken
    /// name gets « 2 »), listed in the dialog.
    fn custom_function_clipboard(&mut self, ctx: &egui::Context, dlg: &mut Dialog) {
        let (copied, pasted) = crate::fmclip::keys(ctx);
        let Some(d) = self.doc.as_mut() else { return };
        let selected = dlg.selected.and_then(|i| dlg.rows.get(i)?.id);
        if copied && let Some(id) = selected {
            let sel = fmstore::clipboard::Selection::CustomFunctions(&[id]);
            if let Err(e) = crate::fmclip::copy(Some(ctx), &d.file, sel) {
                dlg.error = Some(e);
            }
        }
        let Some(text) = pasted else { return };
        match crate::fmclip::paste_schema(d, text.as_deref(), fmstore::clipboard::Target::File) {
            Ok(Some(p)) => {
                self.dirty = true;
                let cf = &d.db.custom_functions;
                for (_, id, _) in p.created.iter().filter(|c| c.0 == "CustomFunction") {
                    if let Some(f) = cf.list.iter().find(|f| f.id == *id) {
                        dlg.rows.push(Row {
                            id: Some(f.id),
                            name: f.name.clone(),
                            params: f.params.join(" ; "),
                            formula: cf.formulas.get(&f.id).cloned().unwrap_or_default(),
                            full_access_only: f.full_access_only,
                            ..Default::default()
                        });
                        dlg.selected = Some(dlg.rows.len() - 1);
                    }
                }
            }
            Ok(None) => {}
            Err(e) => dlg.error = Some(e),
        }
    }

    /// Writes the dialog's changes: deletions, then new functions, then
    /// changes (a function may call one added or renamed in the same
    /// session: those that fail are tried again once the others are in).
    fn apply_custom_functions(&mut self, dlg: &Dialog) -> Result<(), String> {
        let Some(d) = self.doc.as_mut() else {
            return Ok(());
        };
        let before = (d.db.clone(), d.file.replaced(d.file.bytes().to_vec()));
        // LOC-01 §2.4.1: the formulas are typed in the active locale.
        let loc = d.db.active_locale();
        let result = (|| -> Result<(), String> {
            for id in &dlg.deleted {
                d.db.delete_custom_function(&mut d.file, *id)
                    .map_err(|e| e.to_string())?;
            }
            let mut ids = Vec::new();
            for r in &dlg.rows {
                let id = match r.id {
                    Some(id) => id,
                    None => {
                        let mut spec = r.spec();
                        spec.formula = "\"\"".into();
                        d.db.add_custom_function(&mut d.file, &spec)
                            .map_err(|e| format!("{}: {e}", r.name))?
                    }
                };
                ids.push(id);
            }
            let mut pending: Vec<(u32, &Row)> = ids
                .into_iter()
                .zip(&dlg.rows)
                .filter(|(_, r)| r.changed || r.id.is_none())
                .collect();
            for round in 0..2 {
                let mut failed = Vec::new();
                for (id, r) in pending {
                    let mut spec = r.spec();
                    spec.formula = calc::parser::delocalize(&spec.formula, loc);
                    if let Err(e) = d.db.set_custom_function(&mut d.file, id, &spec) {
                        if round == 1 {
                            return Err(format!("{}: {e}", r.name));
                        }
                        failed.push((id, r));
                    }
                }
                pending = failed;
            }
            Ok(())
        })();
        if result.is_err()
            && let Ok(f) = before.1
        {
            d.db = before.0;
            d.file = f;
        } else if result.is_ok() && (!dlg.deleted.is_empty() || dlg.rows.iter().any(|r| r.changed))
        {
            self.dirty = true;
        }
        result
    }
}

/// The window as FileMaker draws it (VIS-37): intro, view order, folder
/// filter, count and search, the list, the buttons. OK or Cancel, if
/// clicked.
fn list(ui: &mut egui::Ui, dlg: &mut Dialog) -> Option<bool> {
    use egui::vec2;
    use wpf::{INK, ROW_INK, at};
    let o = wpf::origin(ui);
    let intro = t(INTRO);
    let r = at(o, [11.0, 41.0, 489.0, 45.0]);
    wpf::para_lines(ui, r, &intro.replace('\n', " "), intro);
    wpf::text(ui, o, 527.0, 45.0, t("View by:"), INK);
    let (by_c, by_n) = (t("creation order"), t("function name"));
    let cur = if dlg.by_name { by_n } else { by_c };
    let items = [(false, by_c, !dlg.by_name), (true, by_n, dlg.by_name)];
    let r = at(o, [601.0, 41.0, 174.0, 21.0]);
    if let Some(v) = wpf::combo(ui, r, "cf_by", cur, true, &items) {
        dlg.by_name = v;
    }
    let mut folders: Vec<String> = Vec::new();
    for r in &dlg.rows {
        if let Some(f) = &r.folder
            && !folders.contains(f)
        {
            folders.push(f.clone());
        }
    }
    let cur = dlg.folder.clone().unwrap_or_else(|| t("Show All").into());
    let mut items = vec![(None, t("Show All"), dlg.folder.is_none())];
    for (i, f) in folders.iter().enumerate() {
        items.push((Some(i), f.as_str(), dlg.folder.as_ref() == Some(f)));
    }
    let r = at(o, [11.0, 101.0, 414.0, 21.0]);
    if let Some(v) = wpf::combo(ui, r, "cf_folder", &cur, true, &items) {
        dlg.folder = v.map(|i| folders[i].clone());
    }
    let search = dlg.search.to_lowercase();
    let mut shown: Vec<usize> = (0..dlg.rows.len())
        .filter(|&i| {
            let r = &dlg.rows[i];
            (dlg.folder.is_none() || r.folder == dlg.folder)
                && r.name.to_lowercase().contains(&search)
        })
        .collect();
    if dlg.by_name {
        shown.sort_by_key(|&i| dlg.rows[i].name.to_lowercase());
    }
    let count = format!("{} {}", shown.len(), t("function(s)"));
    wpf::text(ui, o, 435.0, 103.0, &count, INK);
    crate::manage_layouts::magnifier(ui.painter(), at(o, [579.0, 101.0, 16.0, 16.0]));
    let frame = at(o, [602.0, 100.0, 172.0, 22.0]);
    ui.painter().rect_filled(frame, 0.0, Color32::WHITE);
    ui.painter()
        .rect_stroke(frame, 0.0, Stroke::new(1.0, rgb(0xC0C0C0)), Inside);
    let r = at(o, [604.0, 101.0, 151.0, 20.0]);
    let s = ui.put(
        r,
        egui::TextEdit::singleline(&mut dlg.search)
            .id_salt("cf_search")
            .font(chrome::font(wpf::PX))
            .text_color(INK)
            .frame(egui::Frame::NONE.inner_margin(egui::Margin::symmetric(2, 2)))
            .desired_width(r.width())
            .min_size(r.size()),
    );
    let name = t("Search").to_owned();
    ui.ctx().accesskit_node_builder(s.id, |n| n.set_label(name));
    wpf::list_box(ui, at(o, [11.0, 131.0, 764.0, 137.0]), rgb(0xB7D9ED));
    chrome::region(ui, at(o, [15.0, 133.0, 756.0, 20.0]), "en-tête de colonnes");
    for (x, w, title) in [
        (15.0, 180.0, t("Function Name")),
        (195.0, 80.0, t("Parameters")),
        (275.0, 496.0, t("Availability")),
    ] {
        wpf::header_cell(ui, at(o, [x, 133.0, w, 20.0]), &format!("colonne {title}"));
        wpf::text(ui, o, x + 2.0, 135.0, title, INK);
    }
    let rows_r = at(o, [13.0, 153.0, 760.0, 113.0]);
    let mut rows_ui = ui.new_child(egui::UiBuilder::new().max_rect(rows_r));
    egui::ScrollArea::vertical()
        .id_salt("cf_rows")
        .auto_shrink(false)
        .show(&mut rows_ui, |ui| {
            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
            for &i in &shown {
                let size = vec2(rows_r.width(), 20.0);
                let (rr, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let o = rr.min - vec2(13.0, 153.0);
                if dlg.selected == Some(i) {
                    ui.painter().rect_filled(rr, 0.0, rgb(0xDFF5FF));
                    ui.painter()
                        .rect_stroke(rr, 0.0, Stroke::new(1.0, rgb(0x98DDFB)), Inside);
                }
                let r = &dlg.rows[i];
                let avail = if r.full_access_only {
                    t("Only accounts assigned full access privileges")
                } else {
                    t("All accounts")
                };
                let mut hits = vec![wpf::row(ui, rr, i)];
                for (x, w, s) in [
                    (17.0, 176.0, r.name.as_str()),
                    (197.0, 76.0, r.params.as_str()),
                    (277.0, 490.0, avail),
                ] {
                    let tr = at(o, [x, 155.0, w, 15.0]);
                    hits.push(wpf::cell(ui, tr, w, s, ROW_INK));
                }
                if hits.iter().any(|h| h.clicked() || h.double_clicked()) {
                    dlg.selected = Some(i);
                }
                if hits.iter().any(|h| h.double_clicked()) {
                    dlg.editing = Some((i, Some(dlg.rows[i].clone())));
                }
            }
        });
    let sel = dlg.selected.filter(|i| *i < dlg.rows.len());
    let new = wpf::button(ui, at(o, [11.0, 300.0, 90.0, 22.0]), t("New"), true, false);
    // Its ▾ part (one item here: a new function).
    let ar = at(o, [86.0, 302.0, 14.0, 18.0]);
    let p = ui.painter();
    p.vline(
        ar.left() + 0.5,
        ar.y_range(),
        Stroke::new(1.0, rgb(0x707070)),
    );
    let c = ar.center() + vec2(1.0, 0.0);
    p.add(egui::Shape::convex_polygon(
        vec![
            c + vec2(-4.0, -2.0),
            c + vec2(4.0, -2.0),
            c + vec2(0.0, 2.0),
        ],
        INK,
        Stroke::NONE,
    ));
    if new.clicked() {
        dlg.rows.push(Row {
            name: format!("Function{}", dlg.rows.len() + 1),
            formula: "\"\"".into(),
            changed: true,
            ..Default::default()
        });
        dlg.selected = Some(dlg.rows.len() - 1);
        dlg.editing = Some((dlg.rows.len() - 1, None));
    }
    let b = |x: f32, w: f32| at(o, [x, 300.0, w, 22.0]);
    if wpf::button(ui, b(112.0, 60.0), t("Edit"), sel.is_some(), false).clicked()
        && let Some(i) = sel
    {
        dlg.editing = Some((i, Some(dlg.rows[i].clone())));
    }
    if wpf::button(ui, b(186.0, 63.0), t("Duplicate"), sel.is_some(), false).clicked()
        && let Some(i) = sel
    {
        let mut r = dlg.rows[i].clone();
        r.id = None;
        r.name = format!("{} Copy", r.name).replace(' ', "_");
        r.changed = true;
        dlg.rows.insert(i + 1, r);
        dlg.selected = Some(i + 1);
    }
    if wpf::button(ui, b(261.0, 63.0), t("Delete"), sel.is_some(), false).clicked()
        && let Some(i) = sel
    {
        let r = dlg.rows.remove(i);
        dlg.deleted.extend(r.id);
        dlg.selected = (!dlg.rows.is_empty()).then(|| i.min(dlg.rows.len() - 1));
    }
    // ponytail: Import from another file is greyed (Ctrl+V pastes one).
    wpf::button(ui, b(336.0, 60.0), t("Import"), false, false);
    if let Some(e) = &dlg.error {
        let r = at(o, [11.0, 274.0, 764.0, 15.0]);
        wpf::text_in(ui, r, e, e, Color32::RED);
    }
    if wpf::button(ui, b(633.0, 66.0), t("OK"), true, false).clicked() {
        return Some(true);
    }
    if wpf::button(ui, b(709.0, 66.0), t("Cancel"), true, false).clicked() {
        return Some(false);
    }
    None
}

/// Name, parameters, calculation and availability of the function being
/// edited, over the list.
fn editor(ui: &mut egui::Ui, dlg: &mut Dialog) {
    let Some((i, before)) = dlg.editing.clone() else {
        return;
    };
    let Some(r) = dlg.rows.get_mut(i) else {
        dlg.editing = None;
        return;
    };
    let mut done = None;
    let ctx = ui.ctx().clone();
    egui::Modal::new(dialog_id().with("editor")).show(&ctx, |ui| {
        ui.set_min_width(560.0);
        ui.strong(t("Edit Custom Function"));
        let mut changed = false;
        egui::Grid::new("custom_function_editor")
            .num_columns(2)
            .show(ui, |ui| {
                ui.label(t("Function name:"));
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut r.name).id_salt("cf_name"))
                    .changed();
                ui.end_row();
                ui.label(t("Function parameters (separated by ;):"));
                changed |= ui
                    .add(egui::TextEdit::singleline(&mut r.params).id_salt("cf_params"))
                    .changed();
                ui.end_row();
            });
        ui.label(t("Calculation:"));
        changed |= ui
            .add(
                egui::TextEdit::multiline(&mut r.formula)
                    .id_salt("cf_formula")
                    .code_editor()
                    .desired_rows(6)
                    .desired_width(f32::INFINITY),
            )
            .changed();
        ui.horizontal(|ui| {
            ui.label(t("Availability"));
            changed |= ui
                .radio_value(&mut r.full_access_only, false, t("All accounts"))
                .changed();
            changed |= ui
                .radio_value(
                    &mut r.full_access_only,
                    true,
                    t("Only accounts assigned full access privileges"),
                )
                .changed();
        });
        r.changed |= changed;
        ui.horizontal(|ui| {
            if ui.button(t("Cancel")).clicked() {
                done = Some(false);
            }
            if ui.button(t("OK")).clicked() {
                done = Some(true);
            }
        });
    });
    match done {
        Some(true) => dlg.editing = None,
        Some(false) => {
            match before {
                Some(b) => dlg.rows[i] = b,
                None => {
                    dlg.rows.remove(i);
                    dlg.selected = (!dlg.rows.is_empty()).then(|| i.min(dlg.rows.len() - 1));
                }
            }
            dlg.editing = None;
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use super::*;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    /// The dialog through egui's input: a new function, its calculation,
    /// OK; the file then evaluates it.
    #[test]
    fn new_function_through_the_dialog() {
        let mut app = App::default();
        let bytes = fmp12::schema_edit::new_file("Notes").unwrap();
        app.open("cf".into(), bytes);
        let mut h = Harness::builder()
            .with_size([900.0, 700.0])
            .with_context_setup(|ctx| {
                ctx.add_font_provider(std::sync::Arc::new(
                    egui_system_font_provider::SystemFontProvider::new(),
                ));
            })
            .build_eframe(move |cc| {
                cc.egui_ctx.set_visuals(egui::Visuals::light());
                app
            });
        h.run_steps(2);
        let ctx = h.ctx.clone();
        h.state_mut().open_custom_functions(&ctx);
        h.run_steps(2);
        h.get_by_label(t("New")).click();
        h.run_steps(2);
        let edit = |h: &mut Harness<'_, App>, id: &str, text: &str| {
            let mut dlg = h.ctx.data(|m| m.get_temp::<Dialog>(dialog_id())).unwrap();
            let r = dlg.rows.last_mut().unwrap();
            match id {
                "name" => r.name = text.into(),
                "params" => r.params = text.into(),
                _ => r.formula = text.into(),
            }
            dlg.editing = None;
            h.ctx.data_mut(|m| m.insert_temp(dialog_id(), dlg));
        };
        edit(&mut h, "name", "Twice");
        edit(&mut h, "params", "x");
        edit(&mut h, "formula", "x * 2");
        h.run_steps(2);
        h.get_by_label(t("OK")).click();
        h.run_steps(3);
        assert!(h.ctx.data(|m| m.get_temp::<Dialog>(dialog_id())).is_none());
        let d = h.state().doc.as_ref().unwrap();
        assert_eq!(d.db.custom_functions.list[0].name, "Twice");
        assert_eq!(
            d.db.eval_source("Twice ( 21 )", d.db.tables[0].id, 0, None)
                .to_text(),
            "42"
        );
        assert!(h.state().dirty);
    }
}
