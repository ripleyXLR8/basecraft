//! Table view as in FileMaker: one column per field of the layout's body,
//! one row per record; columns resized by dragging their right edge,
//! sorted by a click on their header (again: descending), fields added or
//! hidden from the header's menu, an optional total row; the current
//! record highlighted. Rows off screen are not drawn.

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::{self, Stroke};
use engine::Order;
use fmp12::layouts::Layout;

use crate::chrome::{self, rgb};
use crate::look::Look;
use crate::{App, i18n, tr};

pub fn tv(key: &'static str) -> &'static str {
    if !i18n::french() {
        return tr(key);
    }
    match key {
        "Sort Ascending" => "Tri croissant",
        "Sort Descending" => "Tri décroissant",
        "Unsort" => "Annuler le tri",
        "Hide Field" => "Supprimer la rubrique",
        "Add Field" => "Ajouter une rubrique",
        "Show Total" => "Afficher le total",
        "Total" => "Total",
        "Table header" => "En-tête du tableau",
        "Create Field" => "Créer une rubrique",
        "Row margin" => "Marge gauche des rangées",
        "New Record" => "Nouvel enregistrement",
        k => tr(k),
    }
}

/// Table view settings, per layout id.
#[derive(Default)]
pub struct State {
    widths: BTreeMap<(u32, u32), f32>,
    hidden: BTreeSet<(u32, u32)>,
    pub(crate) added: BTreeMap<u32, Vec<u32>>,
    totals: BTreeSet<(u32, u32)>,
    /// Column the found set is sorted by from its header, and the order.
    sorted_by: Option<(u32, Order)>,
}

const ROW: f32 = 22.0;
/// The header row's height, the rows' left margin and the « + » column.
const HEAD: f32 = 25.0;
const MARGIN: f32 = 23.0;
const PLUS: f32 = 16.0;

/// What a click in the header does, once the table is drawn.
type Action = Box<dyn FnOnce(&mut App)>;

impl App {
    /// The table view's columns: the layout's fields of its table, left
    /// to right, then the fields added, without the hidden ones.
    pub fn table_columns(&self, t: u32, layout: &Layout) -> Vec<u32> {
        let Some(d) = self.doc.as_ref() else {
            return Vec::new();
        };
        let mut cols: Vec<(f64, f64, u32)> = layout
            .objects
            .iter()
            .filter(|o| o.kind == 1)
            .filter_map(|o| {
                let (to, f, _) = o.field?;
                (d.db.table_of((to & 0xFFF) as u32)?.id == t).then_some((
                    o.bounds.left,
                    o.bounds.top,
                    f as u32,
                ))
            })
            .collect();
        // Left to right, then top to bottom (VIS-33: Nom, Id, NomMaj).
        cols.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1)));
        let mut v: Vec<u32> = cols.into_iter().map(|c| c.2).collect();
        v.extend(self.views.added.get(&layout.id).into_iter().flatten());
        let mut seen = BTreeSet::new();
        v.retain(|f| seen.insert(*f) && !self.views.hidden.contains(&(layout.id, *f)));
        v
    }

    /// Records › Sort by a column header (ascending, then descending).
    pub fn sort_by(&mut self, f: u32, order: Order) {
        if !self.commit() {
            return;
        }
        let o = match order {
            Order::Ascending => fmp12::scripts::SortOrder::Ascending,
            Order::Descending => fmp12::scripts::SortOrder::Descending,
        };
        let kept = self.table().and_then(|t| self.kept_sorts.get(&t));
        let keep = kept.is_some_and(|k| k.keep);
        self.sort_records(vec![(f, o)], false, keep);
        self.views.sorted_by = Some((f, order));
    }

    /// Table view (VIS-33): a 25 pt header of the column titles, 22 pt rows
    /// in the field's font after a 23 pt margin, a « + » to create a field,
    /// the related fields of the layout's portals (« ::Montant », the first
    /// related record's value) and a dark row that adds a record.
    pub fn table_view(
        &mut self,
        ui: &mut egui::Ui,
        t: u32,
        layout: &Layout,
        found: &[usize],
        looks: &[Look],
    ) {
        let lid = layout.id;
        let cols = self.table_columns(t, layout);
        let cur = self.current.get(&t).copied().unwrap_or(0);
        let sorted = self.sorted.get(&t).copied().unwrap_or(false);
        let Some(d) = self.doc.as_ref() else { return };
        let Some(tbl) = d.db.table(t) else { return };
        let names: BTreeMap<u32, (String, bool, bool)> = tbl
            .fields
            .iter()
            .map(|f| {
                let num = f.data_type == fmp12::schema::DataType::Number;
                let read = f.calc.is_some() || f.kind == fmp12::schema::FieldKind::Summary;
                (f.id, (f.name.clone(), read, num))
            })
            .collect();
        // The font and ink of a field's layout object (else the first
        // field's), for its column.
        let field_look = |f: Option<u32>| {
            let i = layout
                .objects
                .iter()
                .position(|o| {
                    o.kind == 1 && f.is_none_or(|f| o.field.is_some_and(|x| x.1 as u32 == f))
                })
                .or_else(|| layout.objects.iter().position(|o| o.kind == 1));
            let lk = i.and_then(|i| looks.get(i));
            let family = lk
                .and_then(|l| l.family.as_deref())
                .and_then(|f| f.split(',').next())
                .unwrap_or("Segoe UI")
                .to_string();
            let size = lk.map_or(12.0, |l| l.font_size);
            let (ff, _, _) =
                crate::fonts::family(lk.and_then(|l| l.family.as_deref()), false, false);
            (family, egui::FontId::new(size, ff), size)
        };
        let layout_to = (layout.table_occurrence & 0xFFF) as u32;
        // The portals' fields of other tables: (occurrence, field, title).
        let mut related: Vec<(u32, u32, String)> = Vec::new();
        let mut fields: Vec<_> = layout.objects.iter().filter(|o| o.kind == 1).collect();
        fields.sort_by(|a, b| {
            let (a, b) = (layout.absolute(a), layout.absolute(b));
            a.left.total_cmp(&b.left).then(a.top.total_cmp(&b.top))
        });
        for o in fields {
            let Some((to, f, _)) = o.field else { continue };
            let to = (to & 0xFFF) as u32;
            let Some(rt) = d.db.table_of(to).filter(|x| x.id != t) else {
                continue;
            };
            let Some(field) = rt.fields.iter().find(|x| x.id == f as u32) else {
                continue;
            };
            if !related.iter().any(|r| r.0 == to && r.1 == f as u32) {
                related.push((to, f as u32, format!("::{}", field.name)));
            }
        }
        let rel_num: Vec<bool> = related
            .iter()
            .map(|(to, f, _)| {
                d.db.table_of(*to)
                    .and_then(|x| x.fields.iter().find(|y| y.id == *f))
                    .is_some_and(|y| y.data_type == fmp12::schema::DataType::Number)
            })
            .collect();
        // FileMaker's default widths: 75 for numbers, 120 for the rest.
        let default = |num: bool| if num { 75.0 } else { 120.0 };
        let width = |s: &State, f: u32| {
            let num = names.get(&f).is_some_and(|n| n.2);
            s.widths.get(&(lid, f)).copied().unwrap_or(default(num))
        };
        let widths: Vec<f32> = cols.iter().map(|f| width(&self.views, *f)).collect();
        let rel_widths: Vec<f32> = rel_num.iter().map(|n| default(*n)).collect();
        let total_w = widths.iter().sum::<f32>() + rel_widths.iter().sum::<f32>();
        let mut action: Option<Action> = None;
        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
        let full = ui.available_width().max(MARGIN + total_w + PLUS);
        // Header: titles, sort arrows, resize handles, the column menu.
        let (hdr, _) = ui.allocate_exact_size(egui::vec2(full, HEAD), egui::Sense::hover());
        let painter = ui.painter_at(hdr);
        painter.rect_filled(hdr, 0.0, rgb(0xE1E1E1));
        painter.hline(
            hdr.x_range(),
            hdr.bottom() - 0.5,
            Stroke::new(1.0, rgb(0xBABABA)),
        );
        chrome::region(
            ui,
            egui::Rect::from_min_max(hdr.min + egui::vec2(MARGIN, 0.0), hdr.max),
            tv("Table header"),
        );
        let title = |ui: &egui::Ui, cell: egui::Rect, s: &str, f: Option<u32>, salt| {
            let (family, font, size) = field_look(f);
            let p = ui.painter();
            p.text(
                cell.center(),
                egui::Align2::CENTER_CENTER,
                s,
                font,
                rgb(0x282828),
            );
            p.vline(
                cell.right() - 0.5,
                cell.y_range(),
                Stroke::new(1.0, rgb(0xBFBFBF)),
            );
            let r = ui
                .interact(
                    cell,
                    ui.scope_id().with(("col", salt)),
                    egui::Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            // Named without its sort arrow.
            let label = s.trim_end_matches(['▲', '▼']).trim_end().to_owned();
            r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ColumnHeader, true, &label));
            crate::fonts::note(ui.ctx(), r.id, &family, size);
            r
        };
        let mut x = hdr.left() + MARGIN;
        for (k, &f) in cols.iter().enumerate() {
            let w = widths[k];
            let cell = egui::Rect::from_min_size(egui::pos2(x, hdr.top()), egui::vec2(w, HEAD));
            let (name, _, _) = names.get(&f).cloned().unwrap_or_default();
            let arrow = match self.views.sorted_by {
                Some((sf, o)) if sf == f && sorted => {
                    if o == Order::Descending {
                        " ▼"
                    } else {
                        " ▲"
                    }
                }
                _ => "",
            };
            let r = title(ui, cell, &format!("{name}{arrow}"), Some(f), (0, f));
            if r.clicked() {
                let o = match self.views.sorted_by {
                    Some((sf, Order::Ascending)) if sf == f && sorted => Order::Descending,
                    _ => Order::Ascending,
                };
                action = Some(Box::new(move |a: &mut App| a.sort_by(f, o)));
            }
            r.context_menu(|ui| {
                if ui.button(tv("Sort Ascending")).clicked() {
                    action = Some(Box::new(move |a: &mut App| a.sort_by(f, Order::Ascending)));
                    ui.close();
                }
                if ui.button(tv("Sort Descending")).clicked() {
                    action = Some(Box::new(move |a: &mut App| a.sort_by(f, Order::Descending)));
                    ui.close();
                }
                if ui.button(tv("Unsort")).clicked() {
                    action = Some(Box::new(|a: &mut App| {
                        a.unsort();
                        a.views.sorted_by = None;
                    }));
                    ui.close();
                }
                ui.separator();
                let mut total = self.views.totals.contains(&(lid, f));
                if ui.checkbox(&mut total, tv("Show Total")).clicked() {
                    action = Some(Box::new(move |a: &mut App| {
                        if !a.views.totals.remove(&(lid, f)) {
                            a.views.totals.insert((lid, f));
                        }
                    }));
                    ui.close();
                }
                if ui.button(tv("Hide Field")).clicked() {
                    action = Some(Box::new(move |a: &mut App| {
                        a.views.hidden.insert((lid, f));
                    }));
                    ui.close();
                }
                ui.menu_button(tv("Add Field"), |ui| {
                    for (id, (n, _, _)) in names.iter().filter(|(id, _)| !cols.contains(id)) {
                        if ui.button(n).clicked() {
                            let id = *id;
                            action = Some(Box::new(move |a: &mut App| {
                                a.views.hidden.remove(&(lid, id));
                                a.views.added.entry(lid).or_default().push(id);
                            }));
                            ui.close();
                        }
                    }
                });
            });
            // Resize: drag the right edge.
            let edge = egui::Rect::from_center_size(cell.right_center(), egui::vec2(6.0, HEAD));
            let drag = ui
                .interact(edge, ui.scope_id().with(("resize", f)), egui::Sense::drag())
                .on_hover_cursor(egui::CursorIcon::ResizeHorizontal);
            if drag.dragged() {
                let nw = (w + drag.drag_delta().x).max(30.0);
                self.views.widths.insert((lid, f), nw);
            }
            x += w;
        }
        // ponytail: related columns are read-only, not sortable nor
        // resizable; add when the table view keeps occurrence columns.
        for (k, (_, f, name)) in related.iter().enumerate() {
            let cell = egui::Rect::from_min_size(
                egui::pos2(x, hdr.top()),
                egui::vec2(rel_widths[k], HEAD),
            );
            title(ui, cell, name, Some(*f), (1, k as u32));
            x += rel_widths[k];
        }
        // « + »: Manage Database, to create a field.
        let plus = egui::Rect::from_min_size(egui::pos2(x, hdr.top()), egui::vec2(PLUS, HEAD));
        let p = ui.painter();
        p.rect_filled(plus, 0.0, rgb(0xD4D4D4));
        p.text(
            plus.center(),
            egui::Align2::CENTER_CENTER,
            "+",
            chrome::font(14.0),
            rgb(0x666666),
        );
        let r = ui.interact(
            plus,
            ui.scope_id().with("create_field"),
            egui::Sense::click(),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tv("Create Field")));
        if r.clicked() {
            action = Some(Box::new(|a: &mut App| a.open_manage_database()));
        }
        // Rows.
        let last_sort = self.current_sort().to_vec();
        let sort_keys: Vec<u32> = last_sort.iter().map(|(f, _)| *f).collect();
        let Some(d) = self.doc.as_mut() else { return };
        let shown = d.shown(t, found, &last_sort);
        // Summary fields among the columns: worked out once.
        let sums: Vec<u32> = (d.db.table(t).iter())
            .flat_map(|x| &x.fields)
            .filter(|f| f.kind == fmp12::schema::FieldKind::Summary)
            .map(|f| f.id)
            .collect();
        let mut clicked_row = None;
        let mut dirty = false;
        let row_w = MARGIN + total_w;
        let cell_text = |ui: &egui::Ui, cell: egui::Rect, v: &str, title: &str, f: u32| {
            let (family, font, size) = field_look(Some(f));
            let r = ui.interact(
                cell,
                ui.scope_id()
                    .with(("ro", cell.min.x as i32, cell.min.y as i32)),
                egui::Sense::click(),
            );
            let empty = v.is_empty();
            r.widget_info(|| {
                let mut info = egui::WidgetInfo::labeled(egui::Role::Cell, true, title);
                // An empty related cell is named by its column (VIS-33).
                if !(empty && title.starts_with("::")) {
                    info.label = None;
                    info.current_text_value = Some(v.to_owned());
                }
                info
            });
            // An empty cell has no text: the table's own font.
            if empty {
                crate::fonts::note(ui.ctx(), r.id, "Segoe UI", 11.0);
            } else {
                crate::fonts::note(ui.ctx(), r.id, &family, size);
            }
            let g = ui
                .painter()
                .layout_no_wrap(v.to_owned(), font, rgb(0x282828));
            let at = egui::pos2(cell.left() + 2.0, cell.center().y - g.size().y / 2.0);
            ui.painter()
                .with_clip_rect(cell)
                .galley(at, g, rgb(0x282828));
            r
        };
        // The rows in sight, and the one whose cell has the focus (egui
        // takes the focus from an editor not shown).
        let (top, clip) = (ui.cursor().top(), ui.clip_rect());
        let at = |y: f32| (((y - top) / ROW).floor().max(0.0) as usize).min(found.len());
        let mut rows: Vec<usize> =
            (at(clip.top())..(at(clip.bottom()) + 1).min(found.len())).collect();
        let focus = ui.memory(|m| m.focused());
        let entered = focus.and_then(|id| {
            let cell = |rec: usize| {
                cols.iter()
                    .any(|f| ui.scope_id().with(("cell", rec, *f)) == id)
            };
            // The entered row is the current one, found without a search.
            (found.get(cur).is_some_and(|r| cell(*r))).then_some(cur)
        });
        if let Some(i) = entered.filter(|i| !rows.contains(i)) {
            rows.push(i);
            rows.sort_unstable();
        }
        let mut next = 0;
        let gap = |ui: &mut egui::Ui, n: usize| {
            if n > 0 {
                ui.allocate_exact_size(egui::vec2(row_w, ROW * n as f32), egui::Sense::hover());
            }
        };
        for i in rows {
            let rec = found[i];
            gap(ui, i - next);
            next = i + 1;
            let (row, _) = ui.allocate_exact_size(egui::vec2(row_w, ROW), egui::Sense::hover());
            let p = ui.painter();
            let margin = egui::Rect::from_min_size(row.min, egui::vec2(MARGIN, ROW));
            p.rect_filled(row, 0.0, rgb(0xF9F9F9));
            p.rect_filled(margin, 0.0, rgb(if i == cur { 0xE6E6E6 } else { 0xBFBFBF }));
            p.hline(
                row.x_range(),
                row.bottom() - 0.5,
                Stroke::new(1.0, rgb(0xBABABA)),
            );
            if ui.input(|x| x.pointer.any_pressed()) && ui.rect_contains_pointer(row) {
                clicked_row = Some(i);
            }
            let mut x = row.left() + MARGIN;
            for (k, &f) in cols.iter().enumerate() {
                let w = widths[k];
                let cell = egui::Rect::from_min_size(egui::pos2(x, row.top()), egui::vec2(w, ROW));
                ui.painter().vline(
                    cell.right() - 0.5,
                    cell.y_range(),
                    Stroke::new(1.0, rgb(0xBABABA)),
                );
                x += w;
                let (name, is_calc, _) = names.get(&f).cloned().unwrap_or_default();
                if !d.db.can_see(t, rec, f) {
                    cell_text(ui, cell, tr(engine::NO_ACCESS_TEXT), &name, f);
                    continue;
                }
                if is_calc || !d.db.can_edit_field(t, rec, f) {
                    // As the window sees it: summaries over the found set.
                    let fs = engine::FoundSet {
                        table: t,
                        records: found,
                        sort: &sort_keys,
                    };
                    let v = if sums.contains(&f) {
                        shown.sums.at(&d.db, (t, f), rec, found, &sort_keys)
                    } else {
                        d.db.value_in(t, rec, f, 1, Some(fs))
                    };
                    let v = v.to_text();
                    cell_text(ui, cell, &v, &name, f);
                    continue;
                }
                // LAY-03 v1.13 V72: dates, times and timestamps are edited
                // and read as in a form (in the system's form under its
                // settings), and a refused entry shows the same alert.
                use fmp12::schema::DataType as Dt;
                let system = calc::functions::use_system_formats().0;
                let sys_loc =
                    d.db.table(t)
                        .and_then(|x| x.field(f))
                        .map(|x| x.data_type)
                        .filter(|x| system && matches!(x, Dt::Date | Dt::Time | Dt::Timestamp))
                        .map(|x| (x, d.db.locale.clone()));
                let edit_id = ui.scope_id().with(("cell", rec, f));
                let refusing = crate::refusing(ui, edit_id);
                let Some(s) = d.db.table_mut(t, rec).and_then(|x| x.raw_edit(rec, f)) else {
                    continue;
                };
                let was = s.clone();
                let focused = ui.memory(|m| m.has_focus(edit_id));
                let held = crate::system_edit(ui, edit_id, s, sys_loc.as_ref());
                let (family, font, size) = field_look(Some(f));
                let r = ui.put(
                    cell,
                    egui::TextEdit::singleline(s)
                        .id(edit_id)
                        .frame(egui::Frame::NONE)
                        .margin(egui::Margin::symmetric(2, 0))
                        .align(egui::Align2::LEFT_CENTER)
                        .font(font)
                        .text_color(rgb(0x282828))
                        .min_size(cell.size()),
                );
                crate::fonts::note(ui.ctx(), r.id, &family, size);
                let mut changed = r.changed();
                let mut left = r.lost_focus() && !refusing;
                let edit = (edit_id, (t, rec, f), focused, refusing);
                let edit_before =
                    crate::system_edit_end(ui, edit, s, held, &mut left, &mut changed);
                if r.gained_focus() {
                    clicked_row = Some(i);
                    ui.data_mut(|x| {
                        x.remove_temp::<bool>(edit_id.with("refocus"));
                        x.insert_temp(edit_id.with("before"), s.clone());
                    });
                }
                if *s != was
                    && let Some(tb) = d.db.table_mut(t, rec)
                {
                    tb.changed();
                }
                if r.has_focus() {
                    ui.data_mut(|x| x.insert_temp(crate::editing::cell_id(), edit_id));
                }
                if changed {
                    crate::typed(ui, t, &mut dirty);
                    d.db.touch(t, rec);
                }
                let read = !system || edit_before.is_some();
                let state = (changed, left, read, refusing);
                let edit = (edit_id, edit_before, sys_loc.as_ref());
                crate::commit_entry(ui, &mut d.db, (t, rec, f), state, edit);
            }
            for (k, (to, f, name)) in related.iter().enumerate() {
                let w = rel_widths[k];
                let cell = egui::Rect::from_min_size(egui::pos2(x, row.top()), egui::vec2(w, ROW));
                ui.painter().vline(
                    cell.right() - 0.5,
                    cell.y_range(),
                    Stroke::new(1.0, rgb(0xBABABA)),
                );
                x += w;
                let v = d
                    .related(layout_to, rec, *to)
                    .first()
                    .and_then(|r| {
                        let v = d.db.shown_value(d.db.table_of(*to)?.id, *r, *f, 1, None);
                        Some(v.map_or(tr(engine::NO_ACCESS_TEXT).into(), |v| v.to_text()))
                    })
                    .unwrap_or_default();
                cell_text(ui, cell, &v, name, *f);
            }
        }
        gap(ui, found.len() - next);
        chrome::region(
            ui,
            egui::Rect::from_min_max(
                egui::pos2(hdr.left(), hdr.bottom()),
                egui::pos2(hdr.left() + MARGIN, ui.clip_rect().bottom()),
            ),
            tv("Row margin"),
        );
        // The new-record row: dark, « + » in the margin.
        let (row, _) = ui.allocate_exact_size(egui::vec2(row_w, ROW), egui::Sense::click());
        ui.painter().rect_filled(row, 0.0, rgb(0xABABAB));
        ui.painter().text(
            egui::pos2(row.left() + MARGIN / 2.0, row.center().y),
            egui::Align2::CENTER_CENTER,
            "+",
            chrome::font(14.0),
            rgb(0x808080),
        );
        let r = ui.interact(
            row,
            ui.scope_id().with("new_record_row"),
            egui::Sense::click(),
        );
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tv("New Record")));
        if r.clicked() {
            action = Some(Box::new(|a: &mut App| a.new_record()));
        }
        // Total row.
        let totals: Vec<(usize, u32)> = cols
            .iter()
            .enumerate()
            .filter(|(_, f)| self.views.totals.contains(&(lid, **f)))
            .map(|(k, f)| (k, *f))
            .collect();
        if !totals.is_empty() {
            let (row, _) = ui.allocate_exact_size(egui::vec2(row_w, ROW), egui::Sense::hover());
            ui.painter().rect_filled(row, 0.0, rgb(0xE1E1E1));
            for (k, f) in totals {
                let x = row.left() + MARGIN + widths[..k].iter().sum::<f32>();
                let num = names.get(&f).is_some_and(|n| n.2);
                let known = shown.totals.borrow().get(&f).cloned();
                let total = known.unwrap_or_else(|| {
                    // Only the values the account may see count.
                    let seen = |r: &usize| d.db.shown_value(t, *r, f, 1, None);
                    let texts = found.iter().filter_map(seen).map(|v| v.to_text());
                    let total = if num {
                        let sum: f64 = texts.filter_map(|s| s.trim().parse::<f64>().ok()).sum();
                        sum.to_string()
                    } else {
                        texts.filter(|s| !s.is_empty()).count().to_string()
                    };
                    shown.totals.borrow_mut().insert(f, total.clone());
                    total
                });
                let what = tv(if num { "Total" } else { "Count" });
                let text = format!("{what} {total}");
                let cell = egui::Rect::from_min_size(
                    egui::pos2(x + 4.0, row.top()),
                    egui::vec2(widths[k] - 4.0, ROW),
                );
                ui.put(cell, egui::Label::new(egui::RichText::new(text).strong()));
            }
        }
        if dirty {
            self.dirty = true;
        }
        if let Some(i) = clicked_row.filter(|i| *i != cur) {
            self.go_to(i);
        }
        if let Some(a) = action {
            a(self);
        }
    }
}
