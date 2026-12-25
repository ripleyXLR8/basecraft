//! Editing in Browse mode: Edit › Undo / Redo of the field being edited
//! (APP-04, `fmstore::undo`; egui's own TextEdit undo never sees Ctrl+Z),
//! the Insert menu
//! (Current Date, Time, User Name, From Index, From Last Visited Record)
//! at the cursor of the field last edited, and Edit › Preferences.

use eframe::egui;
use fmstore::undo::Action;
use script::{FieldKey, FieldState};

use crate::toolbar::{Focus, insert_at_cursor, last_focus};
use crate::{App, Mode, i18n, tr};

pub fn tx(key: &'static str) -> &'static str {
    if !i18n::french() {
        return tr(key);
    }
    match key {
        "Current Date" => "Date du jour",
        "Current Time" => "Heure actuelle",
        "Current User Name" => "Nom de l'utilisateur actuel",
        "From Index…" => "Index…",
        "From Last Visited Record" => "Du dernier enregistrement consulté",
        "Insert from Index" => "Insérer depuis l'index",
        "Index list" => "liste Liste d'index",
        "Show individual words" => "Mots un par un",
        "Re-sort values based on:" => "Trier de nouveau les valeurs en fonction de :",
        "Paste" => "Coller",
        "OK" => "OK",
        "Cancel" => "Annuler",
        k => tr(k),
    }
}

/// Edit › Undo and Redo, `(label, enabled)` (APP-04 §2.1): fmstore's
/// French labels, or their English equivalents.
pub fn undo_labels((undo, redo): (Option<Action>, Option<Action>)) -> [(String, bool); 2] {
    if i18n::french() {
        return fmstore::undo::labels(undo, redo);
    }
    let item = |a: Option<Action>, verb: &'static str, none: &'static str| match a {
        Some(a) => (format!("{} {}", tx(verb), tx(a.english_name())), true),
        None => (tx(none).to_string(), false),
    };
    [
        item(undo, "Undo", "Can't Undo"),
        item(redo, "Redo", "Can't Redo"),
    ]
}

/// The selection of text edit `id`: start and size, in characters.
pub fn selection(ctx: &egui::Context, id: egui::Id) -> (usize, usize) {
    egui::TextEdit::load_state(ctx, id)
        .and_then(|s| s.cursor.char_range())
        .map_or((0, 0), |r| {
            let (a, b) = (r.primary.index.0, r.secondary.index.0);
            (a.min(b), a.abs_diff(b))
        })
}

/// A change of the field being edited, recorded while drawing.
type Change = (Action, FieldKey, FieldState, FieldState);

#[derive(Default)]
pub struct State {
    /// APP-04: the history of the field being edited (shared with
    /// scripts' step 45 while they run).
    pub undo: script::FieldHistory,
    /// A shortcut kept for the next frame, the field being ended first
    /// ([`App::end_field_first`]), and its window ([`script::Window::id`]).
    /// Dropped when a trigger's False keeps the field.
    pub held: Option<(u32, Vec<egui::Event>)>,
    /// The refused entry to go back to once its alert is gone: its editor
    /// and where its text ends.
    pub back: Option<(egui::Id, usize)>,
    /// APP-04 §2.3: the layout history kept over a trip to Browse mode
    /// (layout id, history).
    pub layout: Option<(u32, crate::design::LayoutUndo)>,
    /// Where the menu bar was drawn last.
    pub menu_bar: Option<egui::Rect>,
    /// Record shown now and the one shown before (From Last Visited).
    now: Option<(u32, usize)>,
    pub last: Option<(u32, usize)>,
    /// Insert › From Index…: the field, its values, the one picked,
    /// *Mots un par un*.
    index: Option<(Focus, Vec<String>, Option<usize>, bool)>,
}

/// The Table view cell being edited.
pub(crate) fn cell_id() -> egui::Id {
    egui::Id::NULL.with("bc_table_cell")
}

fn new_edits_id() -> egui::Id {
    egui::Id::NULL.with("bc_new_edits")
}

/// A change typed into field `key` while drawing (collected by
/// [`App::editing_frame`]): a cut or a paste this frame, else typing.
pub fn record(ctx: &egui::Context, key: FieldKey, before: FieldState, after: FieldState) {
    let action = ctx.input(|i| {
        i.events.iter().find_map(|e| match e {
            egui::Event::Cut => Some(Action::Cut),
            egui::Event::Paste(_) => Some(Action::Paste),
            _ => None,
        })
    });
    let c = (action.unwrap_or(Action::Typing), key, before, after);
    ctx.data_mut(|d| {
        d.get_temp_mut_or_default::<Vec<Change>>(new_edits_id())
            .push(c)
    });
}

/// The field being edited in Browse mode: its text edit has the focus.
fn field_here(ctx: &egui::Context) -> Option<FieldKey> {
    last_focus(ctx)
        .filter(|f| ctx.memory(|m| m.has_focus(f.id)))
        .and_then(|f| f.record)
}

impl App {
    /// Each frame: changes typed while drawing join the field's history;
    /// the record shown is remembered (From Last Visited Record).
    pub fn editing_frame(&mut self, ctx: &egui::Context) {
        let new: Vec<Change> = ctx.data_mut(|d| d.remove_temp(new_edits_id()).unwrap_or_default());
        let h = &mut self.edits.undo;
        for (action, key, before, after) in new {
            if h.top_key() != Some(&key) {
                h.clear();
            }
            h.push(action, key, before, after);
        }
        if self.mode() == Mode::Browse
            && let (Some(t), Some(r)) = (self.table(), self.current_record())
            && self.edits.now != Some((t, r))
        {
            self.edits.last = self.edits.now.replace((t, r));
        }
        self.index_dialog(ctx);
    }

    /// After drawing: the field's history is emptied once the field is
    /// left (APP-04 §2.2: Tab, a click elsewhere, a mode change), not for
    /// the menus (the field gets the focus back after Undo).
    pub fn editing_end_frame(&mut self, ctx: &egui::Context) {
        let here = field_here(ctx).filter(|_| self.mode() == Mode::Browse);
        let menu = ctx.any_popup_open()
            || ctx
                .pointer_latest_pos()
                .is_some_and(|p| self.edits.menu_bar.is_some_and(|r| r.contains(p)));
        let h = &mut self.edits.undo;
        if h.top_key().is_some_and(|k| Some(k) != here.as_ref()) && !menu {
            h.clear();
        }
    }

    /// A shortcut that leaves the record or its mode while a field is
    /// being edited: the field is left first, as Tab leaves it (its text
    /// read, lookups, a refusal), and the shortcut acts on the next frame.
    /// `keys`: this window takes the keyboard. A refused entry drops the
    /// shortcut.
    pub(crate) fn end_field_first(&mut self, ctx: &egui::Context, keys: bool) {
        use egui::{Event, Key, Modifiers as M};
        const LEAVE: [Key; 13] = [
            Key::N,
            Key::D,
            Key::T,
            Key::J,
            Key::R,
            Key::F,
            Key::U,
            Key::L,
            Key::S,
            Key::W,
            Key::Q,
            Key::ArrowUp,
            Key::ArrowDown,
        ];
        // Only in the window it was typed in: every window of the file is
        // drawn through here.
        let window = self.win.id;
        if let Some((_, held)) = self.edits.held.take_if(|h| h.0 == window)
            && keys
            && !crate::entry_refused(ctx)
        {
            ctx.input_mut(|i| i.events.extend(held));
        }
        if !keys || self.mode() != Mode::Browse || self.active.is_some() {
            return;
        }
        let focus = ctx.memory(|m| m.focused());
        let cell = ctx.data(|d| d.get_temp::<egui::Id>(cell_id()));
        let field = last_focus(ctx).filter(|f| f.record.is_some()).map(|f| f.id);
        let Some(id) = focus.filter(|f| Some(*f) == field || Some(*f) == cell) else {
            return;
        };
        let leaves = |e: &Event| {
            matches!(e, Event::Key { key, pressed: true, modifiers, .. }
                if LEAVE.contains(key) && modifiers.matches_exact(M::COMMAND))
        };
        let held: Vec<Event> = ctx.input_mut(|i| {
            let (held, rest) = std::mem::take(&mut i.events).into_iter().partition(leaves);
            i.events = rest;
            held
        });
        if held.is_empty() {
            return;
        }
        self.edits.held = Some((window, held));
        ctx.request_repaint();
        // Text typed in this very frame goes into the field first.
        if !ctx.input(|i| {
            i.events
                .iter()
                .any(|e| matches!(e, Event::Text(_) | Event::Paste(_) | Event::Ime(_)))
        }) {
            ctx.memory_mut(|m| m.surrender_focus(id));
        }
    }

    /// Undo or Redo of the field being edited: its text and selection
    /// come back, and it keeps the focus.
    pub(crate) fn undo_redo(&mut self, ctx: &egui::Context, redo: bool) {
        let h = &mut self.edits.undo;
        let Some(e) = (if redo { h.redo() } else { h.undo() }) else {
            return;
        };
        let (t, rec, key) = e.key;
        let (text, (a, n)) = if redo { &e.after } else { &e.before }.clone();
        let Some(d) = self.doc.as_mut() else { return };
        let Some(s) =
            d.db.tables
                .iter_mut()
                .find(|x| x.id == t)
                .and_then(|x| x.raw_mut(rec, key))
        else {
            return;
        };
        *s = text;
        d.db.touch(t, rec);
        self.dirty = true;
        self.editing = self.layout_record().or(Some((t, rec)));
        if let Some(f) = last_focus(ctx).filter(|f| f.record == Some((t, rec, key))) {
            use egui::text::{CCursor, CCursorRange};
            let mut st = egui::TextEdit::load_state(ctx, f.id).unwrap_or_default();
            let range = CCursorRange::two(CCursor::new(a), CCursor::new(a + n));
            st.cursor.set_char_range(Some(range));
            st.store(ctx, f.id);
            ctx.memory_mut(|m| m.request_focus(f.id));
        }
    }

    /// The field last edited, if it shows on the current record.
    pub(crate) fn insert_target(&mut self, ctx: &egui::Context) -> Option<Focus> {
        let f = last_focus(ctx)?;
        let (t, rec, _) = f.record?;
        (self.mode() == Mode::Browse
            && self.table() == Some(t)
            && self.current_record() == Some(rec))
        .then_some(f)
    }

    /// Inserts `text` at the cursor of the field last edited.
    pub(crate) fn insert_text(&mut self, ctx: &egui::Context, f: Focus, text: &str) {
        let Some((t, rec, key)) = f.record else {
            return;
        };
        let Some(d) = self.doc.as_mut() else { return };
        if !d.db.can_edit_field(t, rec, engine::split_rep_key(key).0) {
            return;
        }
        let Some(tbl) = d.db.tables.iter_mut().find(|x| x.id == t) else {
            return;
        };
        let Some(s) = tbl.raw_mut(rec, key) else {
            return;
        };
        let before = (s.clone(), selection(ctx, f.id));
        insert_at_cursor(ctx, f.id, s, text);
        let after = (s.clone(), selection(ctx, f.id));
        d.db.touch(t, rec);
        self.dirty = true;
        self.editing = Some((t, rec));
        record(ctx, (t, rec, key), before, after);
    }

    /// Insert › Current Date, Current Time, Current User Name. In Find
    /// mode the text itself goes into the request field, never an
    /// operator such as `//` (FND-01 §2.9).
    pub(crate) fn insert_now(&mut self, ctx: &egui::Context, what: &str) {
        let flag = match what {
            "Current Date" => "CurrentDate",
            "Current Time" => "CurrentTime",
            _ => "UserName",
        };
        if self.mode() == Mode::Find {
            let Some(f) = last_focus(ctx) else { return };
            let (Some(field), Some(d)) = (f.find, self.doc.as_ref()) else {
                return;
            };
            let t = self.table().unwrap_or(0);
            let v = d.db.eval_source(&format!("Get ( {flag} )"), t, 0, None);
            let text = engine::stored_text(&v, &d.db.locale);
            let s = self.request.entry(field).or_default();
            return insert_at_cursor(ctx, f.id, s, &text);
        }
        let Some(f) = self.insert_target(ctx) else {
            return;
        };
        let Some(d) = self.doc.as_ref() else { return };
        let Some((t, rec, _)) = f.record else { return };
        let v =
            d.db.eval_source(&format!("Get ( {flag} )"), t, 0, Some(rec));
        let text = engine::stored_text(&v, &d.db.locale);
        self.insert_text(ctx, f, &text);
    }

    /// The find request field that has the insertion point (FND-01 §2.9).
    pub(crate) fn find_target(&self, ctx: &egui::Context) -> Option<Focus> {
        let focused = ctx.memory(|m| m.focused());
        last_focus(ctx)
            .filter(|f| self.mode() == Mode::Find && f.find.is_some() && Some(f.id) == focused)
    }

    /// Whether the insert target is a global field (REC-02 v1.2 J10).
    pub(crate) fn in_global(&mut self, ctx: &egui::Context) -> bool {
        let (Some(f), Some(d)) = (self.insert_target(ctx), self.doc.as_ref()) else {
            return false;
        };
        f.record
            .is_some_and(|(t, _, key)| d.db.table(t).is_some_and(|x| x.is_global(key)))
    }

    /// Insert › From Index…: the field's values in all records, sorted;
    /// nothing in a global field (J10).
    pub(crate) fn open_index(&mut self, ctx: &egui::Context) {
        if self.in_global(ctx) {
            return;
        }
        let Some(f) = self.insert_target(ctx) else {
            return;
        };
        let (Some((t, _, key)), Some(d)) = (f.record, self.doc.as_ref()) else {
            return;
        };
        let values = d.db.index_values(t, engine::split_rep_key(key).0);
        self.edits.index = Some((f, values, None, false));
    }

    /// « Index » at VIS-52's rectangles: a resizable 279 × 281 px WPF
    /// dialog; *Mots un par un* lists the values' words.
    fn index_dialog(&mut self, ctx: &egui::Context) {
        use crate::wpf::{self, INK, ROW_INK, at};
        let Some((f, values, pick, words)) = self.edits.index.as_mut() else {
            return;
        };
        let shown: Vec<String> = if *words {
            let mut w: Vec<String> = values
                .iter()
                .flat_map(|v| v.split_whitespace().map(str::to_string))
                .collect();
            w.sort_by_key(|x| x.to_lowercase());
            w.dedup();
            w
        } else {
            values.clone()
        };
        let mut answer = None;
        let shut = wpf::sizable_dialog(ctx, "bc_insert_index", tx("Index"), [279.0, 281.0], |ui| {
            let o = wpf::origin(ui);
            // Anchored to the client area's right and bottom edges.
            let (dw, dh) = (
                ui.max_rect().width() - 279.0,
                ui.max_rect().height() - 281.0,
            );
            let list = at(o, [11.0, 41.0, 259.0 + dw, 179.0 + dh]);
            wpf::list_box(ui, list, egui::Color32::from_rgb(0x82, 0x87, 0x90));
            crate::chrome::region(ui, list, tx("Index list"));
            let inner = list.shrink(1.0);
            let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
            egui::ScrollArea::vertical()
                .id_salt("index_rows")
                .auto_shrink(false)
                .show(&mut child, |ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    ui.add_space(2.0);
                    for (i, v) in shown.iter().enumerate() {
                        let size = egui::vec2(inner.width(), 20.0);
                        let (rr, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        if *pick == Some(i) {
                            ui.painter().rect_filled(
                                rr,
                                0.0,
                                egui::Color32::from_rgb(0xCC, 0xE8, 0xFF),
                            );
                        }
                        let w = wpf::width(ui, v).min(inner.width() - 12.0);
                        let tr = egui::Rect::from_min_size(
                            rr.min + egui::vec2(9.0, 2.0),
                            egui::vec2(w, 15.0),
                        );
                        let hits = [
                            wpf::row(ui, rr, ("index", i)),
                            wpf::text_in(ui, tr, v, v, ROW_INK),
                        ];
                        if hits.iter().any(|h| h.clicked()) {
                            *pick = Some(i);
                        }
                        if hits.iter().any(|h| h.double_clicked()) {
                            answer = Some(true);
                        }
                    }
                });
            let by = 225.0 + dh;
            let before = *words;
            wpf::check_in(
                ui,
                at(o, [11.0, by, 235.0, 15.0]),
                tx("Show individual words"),
                true,
                words,
                true,
            );
            if *words != before {
                *pick = None;
            }
            wpf::text(ui, o, 11.0, by + 18.0, tx("Re-sort values based on:"), INK);
            // The language menu button, cut by the right edge at this width.
            // ponytail: no menu (the index is sorted in the file's order).
            let lang = at(o, [256.0 + dw, by + 16.0, 22.0, 22.0]);
            wpf::tool_button(
                ui,
                lang,
                "▸",
                true,
                [
                    egui::Color32::from_rgb(0xDD, 0xDD, 0xDD),
                    egui::Color32::from_rgb(0x70, 0x70, 0x70),
                ],
                |p, r, ink| {
                    let c = r.center();
                    p.add(egui::Shape::convex_polygon(
                        vec![
                            c + egui::vec2(-2.0, -4.0),
                            c + egui::vec2(2.0, 0.0),
                            c + egui::vec2(-2.0, 4.0),
                        ],
                        ink,
                        egui::Stroke::NONE,
                    ));
                },
            );
            let b = |x: f32| at(o, [x + dw, 280.0 + dh, 75.0, 22.0]);
            if wpf::button(ui, b(115.0), tx("Paste"), pick.is_some(), true).clicked() {
                answer = Some(true);
            }
            if wpf::button(ui, b(195.0), tx("Cancel"), true, false).clicked() {
                answer = Some(false);
            }
            wpf::grip(ui);
        });
        if shut {
            answer = Some(false);
        }
        let f = *f;
        let v = pick.and_then(|i| shown.get(i).cloned());
        match (answer, v) {
            (Some(true), Some(v)) => {
                self.edits.index = None;
                self.insert_text(ctx, f, &v);
            }
            (Some(_), _) => self.edits.index = None,
            _ => {}
        }
    }

    /// Insert › From Last Visited Record: the field's value there.
    pub(crate) fn insert_last_visited(&mut self, ctx: &egui::Context) {
        let Some(f) = self.insert_target(ctx) else {
            return;
        };
        let (Some((t, _, key)), Some((lt, lr)), Some(d)) =
            (f.record, self.edits.last, self.doc.as_ref())
        else {
            return;
        };
        if lt != t {
            return;
        }
        let v = value_of(&d.db, t, lr, key);
        self.insert_text(ctx, f, &v);
    }

    /// Ctrl+Z / Ctrl+Y (Ctrl+Shift+Z) in or out of a field, taken before
    /// the field's text edit sees them, and the Insert menu's shortcuts.
    pub fn edit_keys(&mut self, ctx: &egui::Context) {
        use egui::{Key, Modifiers as M};
        // FND-01 §2.9: the Insert shortcuts in a find request field.
        if self.mode() == Mode::Find && self.active.is_none() && self.find_target(ctx).is_some() {
            let key = |m: M, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
            if key(M::COMMAND, Key::Minus) {
                self.insert_now(ctx, "Current Date");
            } else if key(M::COMMAND, Key::Semicolon) {
                self.insert_now(ctx, "Current Time");
            } else if key(M::COMMAND | M::SHIFT, Key::N) {
                self.insert_now(ctx, "Current User Name");
            }
        }
        crate::fmclip::flush_rtf(ctx);
        if self.mode() != Mode::Browse || self.active.is_some() {
            return;
        }
        // APP-11 v1.1 §2.6: what was typed after a style set at the
        // insertion point takes it.
        self.typing_style(ctx);
        let key = |m: M, k: Key| ctx.input_mut(|i| i.consume_key(m, k));
        let field = last_focus(ctx).filter(|f| f.record.is_some()).map(|f| f.id);
        let focus = ctx.memory(|m| m.focused());
        // APP-11 §2.5: Copy or Cut in a field also puts the selection on
        // the clipboard as Rich Text Format.
        if let Some(f) = last_focus(ctx).filter(|f| f.record.is_some() && Some(f.id) == focus)
            && ctx.input(|i| {
                i.events
                    .iter()
                    .any(|e| matches!(e, egui::Event::Copy | egui::Event::Cut))
            })
            && let Some(r) = self.selection_rtf(ctx, f)
        {
            crate::fmclip::add_rtf_later(ctx, r);
        }
        // Edit › Spelling › Correct Word… (Ctrl+Shift+Y), LOC-03 §2.1.
        if field.is_some()
            && focus == field
            && self.field_text(true).is_some()
            && key(M::COMMAND | M::SHIFT, Key::Y)
        {
            self.open_spelling(crate::spelling_ui::Scope::Word);
            return;
        }
        if focus.is_none() || focus == field {
            if key(M::COMMAND | M::SHIFT, Key::Z) || key(M::COMMAND, Key::Y) {
                self.undo_redo(ctx, true);
            } else if key(M::COMMAND, Key::Z) {
                self.undo_redo(ctx, false);
            }
        }
        // Ctrl+C with no field active: Edit › Copy copies the record.
        if focus.is_none()
            && self.copy_record_on()
            && ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Copy)))
        {
            self.copy_record();
        }
        // APP-11 §2.1: Format's shortcuts in the field entered (before
        // Ctrl+I, which they would match too).
        if let Some(f) = last_focus(ctx).filter(|f| f.record.is_some() && Some(f.id) == focus) {
            use crate::textstyle::Fmt;
            use fmstore::styled::{align, attr};
            let cs = M::COMMAND | M::SHIFT;
            let cmd = [
                (Key::P, Fmt::Plain),
                (Key::B, Fmt::Face(attr::BOLD)),
                (Key::I, Fmt::Face(attr::ITALIC)),
                (Key::U, Fmt::Face(attr::UNDERLINE)),
                (Key::L, Fmt::Align(align::LEFT)),
            ]
            .into_iter()
            .find(|(k, _)| key(cs, *k));
            if let Some((_, c)) = cmd {
                self.format_text(ctx, f, &c);
                return;
            }
        }
        if self.insert_target(ctx).is_none() {
            return;
        }
        if key(M::COMMAND, Key::Minus) {
            self.insert_now(ctx, "Current Date");
        } else if key(M::COMMAND, Key::Semicolon) {
            self.insert_now(ctx, "Current Time");
        } else if key(M::COMMAND | M::SHIFT, Key::N) {
            self.insert_now(ctx, "Current User Name");
        } else if key(M::COMMAND, Key::I) {
            self.open_index(ctx);
        } else if key(M::COMMAND, Key::Quote) {
            self.insert_last_visited(ctx);
        }
    }
}

/// Text of the value at `key` (field and repetition) of a record.
fn value_of(db: &engine::Database, t: u32, r: usize, key: u32) -> String {
    let (field, rep) = engine::split_rep_key(key);
    db.value_rep(t, r, field, rep).to_text()
}
