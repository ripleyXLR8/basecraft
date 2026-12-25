//! Steps added for M5: windows, portal rows, related records, editing,
//! fields, records, found sets, files and the miscellaneous steps. Their
//! parameters stay raw ([`StepParams::Other`]); the storage of each one
//! was read from steps pasted into FileMaker Pro 26 (FORMAT.md §8).

use super::*;
use fmstore::runtime::editsteps::Edit;
use fmstore::runtime::windowsteps;

/// Step ids handled here.
pub mod sid {
    pub const NEXT_FIELD: u16 = 4;
    pub const PREVIOUS_FIELD: u16 = 5;
    pub const INSERT_FROM_INDEX: u16 = 11;
    pub const INSERT_FROM_LAST_VISITED: u16 = 12;
    pub const MODIFY_LAST_FIND: u16 = 24;
    pub const SHOW_HIDE_TOOLBARS: u16 = 29;
    pub const VIEW_AS: u16 = 30;
    pub const ADJUST_WINDOW: u16 = 31;
    pub const OPEN_FILE: u16 = 33;
    pub const CLOSE_FILE: u16 = 34;
    pub const IMPORT_RECORDS: u16 = 35;
    pub const EXPORT_RECORDS: u16 = 36;
    pub const SAVE_A_COPY_AS: u16 = 37;
    pub const PRINT_SETUP: u16 = 42;
    pub const PRINT: u16 = 43;
    pub const UNDO_REDO: u16 = 45;
    pub const CUT: u16 = 46;
    pub const COPY: u16 = 47;
    pub const CLEAR: u16 = 49;
    pub const SELECT_ALL: u16 = 50;
    pub const SEND_MAIL: u16 = 63;
    pub const DIAL_PHONE: u16 = 65;
    pub const SPEAK: u16 = 66;
    pub const GO_TO_RELATED_RECORD: u16 = 74;
    pub const SCROLL_WINDOW: u16 = 81;
    pub const NEW_FILE: u16 = 82;
    pub const SET_MULTI_USER: u16 = 84;
    pub const SHOW_HIDE_TEXT_RULER: u16 = 92;
    pub const RECOVER_FILE: u16 = 95;
    pub const SAVE_AS_ADDON: u16 = 96;
    pub const SET_ZOOM_LEVEL: u16 = 97;
    pub const COPY_ALL_RECORDS: u16 = 98;
    pub const GO_TO_PORTAL_ROW: u16 = 99;
    pub const COPY_RECORD: u16 = 101;
    pub const FLUSH_CACHE: u16 = 102;
    pub const OPEN_URL: u16 = 111;
    pub const SET_NEXT_SERIAL: u16 = 116;
    pub const EXECUTE_SQL: u16 = 117;
    pub const MOVE_RESIZE_WINDOW: u16 = 119;
    pub const ARRANGE_WINDOWS: u16 = 120;
    pub const CLOSE_WINDOW: u16 = 121;
    pub const NEW_WINDOW: u16 = 122;
    pub const SELECT_WINDOW: u16 = 123;
    pub const SET_WINDOW_TITLE: u16 = 124;
    pub const CONSTRAIN: u16 = 126;
    pub const EXTEND: u16 = 127;
    pub const SET_SELECTION: u16 = 130;
    pub const EXPORT_FIELD: u16 = 132;
    pub const OPEN_RECORD: u16 = 133;
    pub const SAVE_AS_EXCEL: u16 = 143;
    pub const SAVE_AS_PDF: u16 = 144;
    pub const SET_WEB_VIEWER: u16 = 146;
    pub const PERFORM_JAVASCRIPT: u16 = 175;
    pub const INSTALL_ON_TIMER: u16 = 148;
    pub const QUICK_FIND: u16 = 150;
    pub const FIND_MATCHING: u16 = 155;
    pub const SHOW_HIDE_MENUBAR: u16 = 166;
    pub const INSTALL_MENU_SET: u16 = 142;
    pub const SET_ANIMATION: u16 = 168;
    pub const GET_FOLDER_PATH: u16 = 181;
    pub const TRUNCATE_TABLE: u16 = 182;
    pub const REGION_MONITOR: u16 = 185;
    pub const SET_ERROR_LOGGING: u16 = 200;
    pub const ENABLE_TOUCH_KEYBOARD: u16 = 174;
    pub const CHECK_SELECTION: u16 = 18;
    pub const CHECK_RECORD: u16 = 19;
    pub const CHECK_FOUND_SET: u16 = 20;
    pub const EXIT_APPLICATION: u16 = 44;
    pub const SET_USE_SYSTEM_FORMATS: u16 = 94;
    pub const DELETE_PORTAL_ROW: u16 = 104;
    pub const SORT_BY_FIELD: u16 = 154;
    pub const REFRESH_OBJECT: u16 = 167;
    pub const CLOSE_POPOVER: u16 = 169;
    pub const REFRESH_PORTAL: u16 = 180;
    pub const OPEN_TRANSACTION: u16 = 205;
    pub const COMMIT_TRANSACTION: u16 = 206;
    pub const REVERT_TRANSACTION: u16 = 207;
    pub const SET_DICTIONARY: u16 = 209;
    pub const REVERT_ON_ERROR: u16 = 223;
    pub const FLUSH_WEB_COOKIES: u16 = 237;
    pub const SET_ALLOWED_ORIENTATIONS: u16 = 176;
    pub const LOCAL_NOTIFICATION: u16 = 187;
    pub const CONFIGURE_AI_ACCOUNT: u16 = 212;
    pub const OPEN_SCRIPT_WORKSPACE: u16 = 88;
    pub const OPEN_SETTINGS: u16 = 105;
    pub const OPEN_FIND_REPLACE: u16 = 129;
    pub const OPEN_EDIT_SAVED_FINDS: u16 = 149;
    pub const CORRECT_WORD: u16 = 106;
    pub const SPELLING_OPTIONS: u16 = 107;
    pub const SELECT_DICTIONARIES: u16 = 108;
    pub const EDIT_USER_DICTIONARY: u16 = 109;
    pub const ALLOW_FORMATTING_BAR: u16 = 115;
    pub const OPEN_FAVORITES: u16 = 183;
    pub const OPEN_STARTER_SOLUTION: u16 = 184;
    pub const INSTALL_PLUGIN: u16 = 157;
    pub const SAVE_AS_SNAPSHOT: u16 = 152;
    pub const EXECUTE_URL: u16 = 224;
    pub const VALIDATE_SCRIPTS: u16 = 239;
}

/// FileMaker's design dialogs (Manage Database, Value Lists, Sharing,
/// File Options, Data Sources, Layouts, Containers, Themes): full access
/// is asked first (Claris, Open Manage Database: "your account must have
/// full access privileges"; the same rule is assumed for the others),
/// error 9 without it. BaseCraft opens them all but Sharing (3).
pub const DESIGN_DIALOGS: [u16; 8] = [38, 112, 113, 114, 140, 151, 156, 165];

/// Steps that cannot run in a desktop, local application: iOS-only,
/// server-only, plug-ins, AI, macOS-only, transactions over a host: they
/// return [`error::UNAVAILABLE`] as FileMaker does on Windows (FORMAT.md
/// §8). Also FileMaker's dialogs BaseCraft does not have (Open Help,
/// Sharing, Hosts, Upload to Host): FileMaker opens them, BaseCraft
/// returns 3.
pub const UNSUPPORTED: &[u16] = &[
    32, 57, 59, 64, 67, 113, 118, 139, 161, 164, 172, 177, 178, 179, 201, 202, 208, 210, 211, 213,
    214, 215, 216, 217, 218, 219, 220, 221, 222, 226, 227, 240, 241,
];

/// Option bits of these steps (record bytes 24–27, FORMAT.md §8).
pub(crate) mod bit {
    /// "With dialog: Off".
    pub const NO_DIALOG: u32 = 0x80;
    /// Go to Portal Row, Insert…, Cut/Copy/Paste/Clear: select entire contents.
    pub const SELECT: u32 = 0x1000;
    /// Go to Portal Row: exit after last.
    pub const EXIT_AFTER_LAST: u32 = 0x2000;
    /// Set Layout Object Animation and other switches: On.
    pub const ON: u32 = 0x2_0000;
    /// Go to Related Record (SCR-11 §2.5, N18): show only related
    /// records, match all records of the found set, show in a new window.
    /// `0x100` is « use external table's layouts ».
    pub const ONLY_RELATED: u32 = 0x200_0000;
    pub const MATCH_ALL: u32 = 0x200;
    pub const NEW_WINDOW: u32 = 0x2_0000;
}

/// FileMaker's error codes used here, as FileMaker 26 returned them
/// (FORMAT.md §8).
mod err {
    /// Command is invalid: Set Next Serial Value on a field that is not
    /// a serial number, Execute
    /// SQL without a data source.
    pub const COMMAND_INVALID: u32 = 5;
    /// Set Allowed Orientations on the desktop; Execute URL and Validate
    /// Scripts (SCR-24 §2.2).
    pub const UNKNOWN_COMMAND: u32 = 4;
    /// Install Plug-In File (SCR-24 §2.5, SCR-25 §2.6).
    pub const PLUGIN_INSTALL: u32 = 1551;
    pub const WINDOW_MISSING: u32 = 112;
    pub const TABLE_MISSING: u32 = 106;
}

/// PRN-02 v1.5 §2.1b: the paper and orientation of a step's value `87`.
/// 🔸 The spec shows it on Print; Print Setup is read the same way.
fn stored_page_setup(p: &fmp12::scripts::RawParams) -> Option<print::PageSetup> {
    let v = p.get(&[], u32::from(fmstore::scripts::PAGE_SETUP))?;
    let (w, h) = fmstore::scripts::page_setup_size(&v)?;
    print::PageSetup::of_size(w.into(), h.into())
}

/// The output path stored in parameter `[128]` key 130 (the first of
/// its path list, [`crate::files::decode_path_list`]): `file:out.txt` as
/// FileMaker shows it.
pub fn stored_path(p: &fmp12::scripts::RawParams) -> Option<String> {
    crate::files::decode_path_list(&p.get(&[128], 130)?)
        .into_iter()
        .next()
}

/// PRN-02 v1.5 §2.1b: Save Records as PDF's page numbering: the first
/// page's number (*NumberFrom*, part `0004`; 1 without) and, when part
/// `0001` key `03` is `00`, the *From* / *To* range (parts `0005`, `0006`).
type PdfPages = (usize, Option<(usize, usize)>);

/// A portal's rows for the current record.
pub(crate) struct PortalRows {
    /// Its occurrence and its object id.
    pub to: u32,
    pub portal: u64,
    /// The related records, in its order.
    pub rows: Vec<usize>,
    /// Rows shown, initial row.
    pub shown: (u32, u32),
    /// An empty row that creates a record follows them.
    pub creates: bool,
}

impl PortalRows {
    /// The first and last row a step reaches (SCR-11 §2.3), the creation
    /// row included.
    fn reach(&self) -> (u32, u32) {
        let (rows, first) = self.shown;
        navsteps::reachable(first, rows, self.rows.len() + usize::from(self.creates))
    }
}

/// Whether `o` is inside object `id` of layout `l`, directly or in a group.
fn within(l: &fmp12::layouts::Layout, o: &fmp12::layouts::LayoutObject, id: u64) -> bool {
    let up = |p: &u64| l.objects.iter().find(|x| x.id == *p)?.parent;
    std::iter::successors(o.parent, up)
        .take(l.objects.len())
        .any(|p| p == id)
}

/// CAL-34 §2.2: no portal row is active with no active field, or with one
/// outside the active row's portal.
pub(crate) fn leave_portal(host: &mut dyn Host) {
    let (layout, field) = (host.window().layout, host.window().field);
    let Some(p) = host.window().portal_record else {
        return;
    };
    let l = host.db().layouts.iter().find(|l| l.id == layout);
    let inside = field.zip(l).is_some_and(|(f, l)| {
        l.objects.iter().any(|o| {
            within(l, o, p.portal)
                && o.field
                    .is_some_and(|(t, x, _)| (t & 0xFFF) as u32 == f.to && x as u32 == f.field)
        })
    });
    if !inside {
        host.window().portal_row = 0;
    }
}

impl Engine {
    /// [`PdfPages`] of a Save Records as PDF step. A value below 1 is 1
    /// (🔸 zero and negative numbers).
    fn pdf_pages(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        p: &fmp12::scripts::RawParams,
    ) -> Result<PdfPages, u32> {
        let mut n = |i| -> Result<Option<usize>, u32> {
            let Some(c) = p.calc(i) else { return Ok(None) };
            let v = self.eval(host, frame, &c)?.to_text();
            Ok(Some(
                v.trim().parse::<f64>().map_or(1, |v| v.max(1.0) as usize),
            ))
        };
        let first = n(4)?.unwrap_or(1);
        if p.byte(1) != Some(0) {
            return Ok((first, None));
        }
        let from = n(5)?.unwrap_or(1);
        Ok((first, Some((from, n(6)?.unwrap_or(usize::MAX)))))
    }

    /// Runs the steps of this module; `None` for any other step.
    pub(crate) fn exec_more(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
    ) -> Option<Result<Flow, u32>> {
        use sid::*;
        let p = &s.raw_params;
        let o = s.options;
        let dialog = o & bit::NO_DIALOG == 0;
        let r: Result<Flow, u32> = match s.id {
            // Control.
            INSTALL_ON_TIMER => (|| {
                let interval = match p.calc(1) {
                    Some(c) => self.eval(host, frame, &c)?.to_text().trim().parse().ok(),
                    None => None,
                };
                self.timer = match (s.inline_id(), interval) {
                    (Some(script), Some(i)) if i > 0.0 => Some(Timer {
                        script,
                        parameter: p.calc(0),
                        interval: i,
                    }),
                    _ => None,
                };
                Ok(Flow::Next)
            })(),
            SET_ANIMATION => {
                self.animation = o & bit::ON != 0;
                Ok(Flow::Next)
            }
            SET_ERROR_LOGGING => {
                self.error_logging = (o & bit::ON != 0).then(|| p.calc(0));
                Ok(Flow::Next)
            }
            // Navigation.
            GO_TO_PORTAL_ROW => self.go_to_portal_row(host, frame, s),
            GO_TO_RELATED_RECORD => self.go_to_related(host, frame, s),
            NEXT_FIELD | PREVIOUS_FIELD => {
                let fields = layout_fields(host);
                let w = host.window();
                let at = w.field.and_then(|f| fields.iter().position(|x| *x == f));
                let n = fields.len();
                let next = match (at, s.id) {
                    (_, _) if n == 0 => return Some(Err(error::FIELD_MISSING)),
                    (None, NEXT_FIELD) => 0,
                    (None, _) => n - 1,
                    (Some(i), NEXT_FIELD) => (i + 1) % n,
                    (Some(i), _) => (i + n - 1) % n,
                };
                let f = fields[next];
                host.window().field = Some(f);
                host.window().object.clear();
                leave_portal(host);
                host.go_to_field(Some(f), false);
                Ok(Flow::Next)
            }
            // Editing.
            CUT | sid::COPY | CLEAR => self.cut_copy_clear(host, s),
            SELECT_ALL => {
                // SCR-12 §2.5 (Q): 3 with no active field.
                let Some(f) = host.window().field else {
                    return Some(Err(error::UNAVAILABLE));
                };
                let len = self.field_value(host, f).map_or(0, |v| v.chars().count());
                host.window().selection = (0, len);
                Ok(Flow::Next)
            }
            SET_SELECTION => (|| {
                let f = s
                    .inline_field()
                    .or(host.window().field)
                    .ok_or(error::FIELD_MISSING)?;
                let num = |e: &mut Self,
                           h: &mut dyn Host,
                           fr: &mut Frame,
                           i|
                 -> Result<Option<f64>, u32> {
                    Ok(match p.calc(i) {
                        Some(c) => e.eval(h, fr, &c)?.to_text().trim().parse().ok(),
                        None => None,
                    })
                };
                let start = num(self, host, frame, 0)?;
                let end = num(self, host, frame, 1)?;
                if !host.go_to_field(Some(f), false) {
                    return Err(error::FIELD_MISSING);
                }
                // SCR-12: from 1, inclusive end, within the text.
                let len = self.field_value(host, f).map_or(0, |v| v.chars().count());
                let len = u32::try_from(len).unwrap_or(u32::MAX);
                let (at, size) = fmstore::runtime::editsteps::selection(start, end, len);
                let w = host.window();
                w.field = Some(f);
                w.object.clear();
                w.selection = (at as usize - 1, size as usize);
                Ok(Flow::Next)
            })(),
            UNDO_REDO => {
                // Bytes 22–23: 1 undo, 2 redo, 3 toggle.
                self.undo_redo(host, s.arg);
                Ok(Flow::Next)
            }
            // Fields.
            SET_NEXT_SERIAL => (|| {
                let f = s.inline_field().ok_or(error::FIELD_MISSING)?;
                let v = match p.calc(0) {
                    Some(c) => self.eval(host, frame, &c)?,
                    None => return Err(err::COMMAND_INVALID),
                };
                let db = host.db();
                if let Some(code) = db.external_error(f.to) {
                    return Err(code);
                }
                let tid = db.table_of(f.to).ok_or(error::FIELD_MISSING)?.id;
                let t = db
                    .tables
                    .iter_mut()
                    .find(|t| t.id == tid)
                    .ok_or(error::FIELD_MISSING)?;
                let fd = t
                    .fields
                    .iter_mut()
                    .find(|x| x.id == f.field)
                    .ok_or(error::FIELD_MISSING)?;
                if !fd.def.auto_serial() {
                    return Err(err::COMMAND_INVALID);
                }
                fd.def.serial_next = v.to_text();
                Ok(Flow::Next)
            })(),
            INSERT_FROM_INDEX => (|| {
                let f = s
                    .inline_field()
                    .or(host.window().field)
                    .ok_or(error::FIELD_MISSING)?;
                let db = host.db();
                let t = db.table_of(f.to).ok_or(error::FIELD_MISSING)?;
                t.field(f.field).ok_or(error::FIELD_MISSING)?;
                let values = db.index_values(t.id, f.field);
                Ok(Flow::Suspend(
                    Suspend::Ui(UiRequest::Index { values }),
                    Pending::Ui(UiPending::Insert(f, o & bit::SELECT != 0)),
                ))
            })(),
            INSERT_FROM_LAST_VISITED => (|| {
                let f = s
                    .inline_field()
                    .or(host.window().field)
                    .ok_or(error::FIELD_MISSING)?;
                // SCR-13 v1.3 §2.4, V14: a field not on the layout is 102,
                // nothing written; with no earlier value, 0 and nothing
                // changed, the field entered.
                if crate::off_layout(host, f) {
                    return Err(error::FIELD_MISSING);
                }
                let Some((t, r)) = self.last_visited else {
                    host.window().field = Some(f);
                    host.window().object.clear();
                    return Ok(Flow::Next);
                };
                // v1.4 V16: a field of another occurrence of the current
                // table takes the table's most recently visited record,
                // the current one. 🔸 Another table: 101 (not observed).
                let (ct, cto, cur) = Self::context(host);
                let db = host.db();
                let ft = db.table_of(f.to).map(|x| x.id);
                let (t, r) = match cur {
                    Some(c) if f.to != cto && ft == Some(ct) => (ct, c),
                    _ if ft == Some(t) => (t, r),
                    _ => return Err(error::RECORD_MISSING),
                };
                let v = db.shown_value(t, r, f.field, 1, None);
                let v = v.map_or(String::new(), |v| v.to_text());
                self.insert(host, f, &v, o & bit::SELECT != 0)?;
                Ok(Flow::Next)
            })(),
            EXPORT_FIELD | SAVE_AS_EXCEL if !host.db().can_export() => Err(engine::PRIVILEGES),
            // 🔸 Which right governs it: printing, as `print-pdf`.
            SAVE_AS_PDF if !host.db().can_print() => Err(engine::PRIVILEGES),
            EXPORT_FIELD => (|| {
                if let Some(r) = self.export_field_stored(host, frame, s) {
                    return r;
                }
                let f = s.inline_field().ok_or(error::FIELD_MISSING)?;
                let text = self
                    .shown_field_value(host, f)
                    .ok_or(error::RECORD_MISSING)?;
                ui(UiRequest::ExportField {
                    path: stored_path(p),
                    text,
                })
            })(),
            // Records.
            OPEN_RECORD => {
                let r =
                    fmstore::runtime::recordsteps::open_record(&mut crate::Recs::new(self, host));
                crate::recordsteps::code(r).map(|()| Flow::Next)
            }
            COPY_RECORD | COPY_ALL_RECORDS => self.copy_records(host, s.id == COPY_ALL_RECORDS),
            TRUNCATE_TABLE => (|| {
                // Inline slot `03 02 <path int>`: a base table (arg 1).
                // No table chosen: 106, nothing deleted (FileMaker 26).
                let table = match (s.arg, s.raw.get(6..)) {
                    (1, Some([3, 2, rest @ ..])) => {
                        fmp12::path_int(rest.get(..2).unwrap_or_default())
                            .ok_or(err::TABLE_MISSING)?
                    }
                    _ => return Err(err::TABLE_MISSING),
                };
                let n = host
                    .db()
                    .table(table)
                    .ok_or(err::TABLE_MISSING)?
                    .records
                    .len();
                let all: Vec<usize> = (0..n).collect();
                let db = host.db();
                let own = db.foreign(table).is_none();
                if own
                    && !all
                        .iter()
                        .all(|&r| db.can(engine::Action::Delete, table, Some(r)))
                {
                    return Err(engine::PRIVILEGES); // FileMaker 26
                }
                if dialog {
                    return Ok(confirm_delete(
                        "Permanently delete ALL records in this table?",
                        Pending::Delete {
                            table,
                            records: all,
                            cascade: false,
                        },
                    ));
                }
                // The related records stay (FileMaker 26).
                self.delete_records(host, table, &all, false)?;
                Ok(Flow::Next)
            })(),
            // With a stored file and no dialog they run as stored.
            IMPORT_RECORDS => match self.import_stored(host, frame, s) {
                Some(r) => r,
                // The dialog opens with the stored XML or ODBC source.
                None => match self.import_source(host, frame, s) {
                    Ok(stored) => ui(UiRequest::Import {
                        dialog,
                        source: s.arg,
                        stored,
                    }),
                    Err(e) => Err(e),
                },
            },
            EXPORT_RECORDS => self
                .export_stored(host, frame, s)
                .unwrap_or_else(|| ui(UiRequest::Export { dialog })),
            // Found sets.
            MODIFY_LAST_FIND => (|| {
                self.commit(host)?;
                let w = host.window();
                w.requests = foundsteps::modify_last_find(&w.last_find);
                w.current_request = 0;
                w.mode = Mode::Find;
                Ok(Flow::Next)
            })(),
            CONSTRAIN | EXTEND => (|| {
                self.commit(host)?;
                let (_, to, _) = Self::context(host);
                let reqs = if o & fmp12::scripts::opt::RESTORE != 0 {
                    let stored = fmp12::scripts::find_requests(p);
                    self.requests(host, to, &stored)
                } else {
                    host.window().requests.clone()
                };
                if reqs.iter().all(|r| r.criteria.is_empty()) {
                    return Err(error::NO_CRITERIA);
                }
                self.combine(host, to, s.id == EXTEND, reqs)
            })(),
            FIND_MATCHING => (|| {
                self.commit(host)?;
                let f = s
                    .inline_field()
                    .or(host.window().field)
                    .ok_or(error::NO_MATCH)?;
                let (table, to, _) = Self::context(host);
                if host.db().table_of(f.to).map(|t| t.id) != Some(table) {
                    return Err(error::FIELD_MISSING);
                }
                let v = self.field_value(host, f).ok_or(error::RECORD_MISSING)?;
                let crit = if v.is_empty() {
                    "=".to_string()
                } else {
                    format!("=={v}")
                };
                let reqs = vec![Request {
                    criteria: vec![(f.field, crit)],
                    omit: false,
                }];
                // ponytail: bytes 22–23 read as 2 constrain, 3 extend, as
                // the other window steps number their choices.
                match s.arg {
                    2 => self.combine(host, to, false, reqs),
                    3 => self.combine(host, to, true, reqs),
                    _ => {
                        let hits = engine::find(host.db(), table, &reqs);
                        self.found(host, hits, reqs)
                    }
                }
            })(),
            QUICK_FIND => (|| {
                self.commit(host)?;
                let text = match p.calc(0) {
                    Some(c) => self.eval(host, frame, &c)?.to_text(),
                    None => String::new(),
                };
                // FND-07: the front layout's quick-find fields, even with
                // Quick Find off on the layout; 400 and 401 keep the
                // found set (§2.4).
                let layout = host.window().layout;
                let db = host.db();
                let hits = match db.layouts.iter().find(|l| l.id == layout) {
                    Some(l) => engine::quick_find(db, l, &text),
                    None => Err(engine::fmfind::FindError::NoRecords),
                };
                match hits {
                    Ok(h) => self.found(host, Ok(h), Vec::new()),
                    Err(e) => Err(u32::from(e.code())),
                }
            })(),
            // Windows.
            NEW_WINDOW => self.new_window(host, frame, s, s.inline_id().filter(|_| s.arg == 5)),
            SELECT_WINDOW => (|| {
                if let Some(name) = self.window_name(host, frame, s)? {
                    // SCH-05 v1.4 X13: another file's window comes to the
                    // front; the script stays in its file's front window.
                    if self.window_at(host, &name).is_err() && host.raise_window(&name) {
                        return Ok(Flow::Next);
                    }
                    self.select_window(host, &name)?;
                }
                Ok(Flow::Next)
            })(),
            CLOSE_WINDOW => (|| {
                if let Some(name) = self.window_name(host, frame, s)?
                    && let Some(i) = self.window_at(host, &name)?
                {
                    let w = self.windows.remove(i);
                    self.locks.close_window(w.id);
                    self.removed.retain(|x| x.0 != w.id);
                    return Ok(Flow::Next);
                }
                self.commit(host)?;
                self.locks.close_window(host.window().id);
                match self.windows.pop() {
                    Some(w) => {
                        *host.window() = w;
                        Ok(Flow::Next)
                    }
                    // The file's last window: FileMaker closes the file.
                    None => Ok(Flow::Suspend(
                        Suspend::Ui(UiRequest::CloseFile),
                        Pending::Ui(UiPending::Halt),
                    )),
                }
            })(),
            MOVE_RESIZE_WINDOW => (|| {
                let geo = self.geometry(host, frame, s)?;
                self.with_window(host, frame, s, |w| apply_geometry(w, geo))?;
                Ok(Flow::Next)
            })(),
            SET_WINDOW_TITLE => (|| {
                // ponytail: the new title read at position 1 ([129]); the
                // window name, when chosen by name, at position 0.
                let title = match p.calc(1) {
                    Some(c) => self.eval(host, frame, &c)?.to_text(),
                    None => return Ok(Flow::Next),
                };
                self.with_window(host, frame, s, |w| w.name = title.clone())?;
                Ok(Flow::Next)
            })(),
            ADJUST_WINDOW => {
                use fmstore::scripts as fs;
                // SCR-16 v1.1 (W09).
                let a = match s.arg {
                    fs::ADJUST_MAXIMIZE => Adjust::Maximize,
                    fs::ADJUST_MINIMIZE => Adjust::Minimize,
                    fs::ADJUST_RESTORE => Adjust::Restore,
                    fs::ADJUST_HIDE => Adjust::Hide,
                    _ => Adjust::ResizeToFit,
                };
                host.window().hidden = matches!(a, Adjust::Minimize | Adjust::Hide);
                // Resize to Fit: the window's content takes the layout's size.
                // ponytail: width and height then count the content only;
                // the host adds its own window chrome.
                if a == Adjust::ResizeToFit {
                    let id = host.window().layout;
                    let size = host.db().layouts.iter().find(|l| l.id == id).map(|l| {
                        let h = l.parts.iter().map(|p| p.top + p.height).fold(0.0, f64::max);
                        (l.width, h)
                    });
                    // SCR-16 §2.3: at (0, 0), in whole points.
                    let r = |v: f64| v.round() as i32;
                    let size = size
                        .filter(|s| s.0 > 0.0 && s.1 > 0.0)
                        .map(|(w, h)| (r(h), r(w)));
                    let win = host.window();
                    let cur = [win.height, win.width, win.top, win.left].map(r);
                    let fit = windowsteps::resize_to_fit(cur, size).map(f64::from);
                    [win.height, win.width, win.top, win.left] = fit;
                }
                ui(UiRequest::Adjust(a))
            }
            // SCR-16 v1.3 §2.5: the application's windows, the window's
            // content; no `Get` value changes.
            ARRANGE_WINDOWS => ui(UiRequest::Arrange(s.arg)),
            SCROLL_WINDOW => ui(UiRequest::Scroll(s.arg)),
            FLUSH_CACHE | SET_MULTI_USER => Ok(Flow::Next),
            // SCH-08 v1.4 §2.7: the window's menu bar becomes the set's;
            // with « use as file default » too, nothing is written to the
            // file (🔸 whether it lasts for windows opened later).
            INSTALL_MENU_SET => {
                // v1.5: a step with no set stores `02 01 00` (id 0).
                self.installed_menu_set = s.inline_id().filter(|&id| id != 0);
                Ok(Flow::Next)
            }
            SHOW_HIDE_TOOLBARS | SHOW_HIDE_MENUBAR | SHOW_HIDE_TEXT_RULER => {
                let w = host.window();
                let v = match s.id {
                    SHOW_HIDE_TOOLBARS => &mut w.toolbar,
                    SHOW_HIDE_MENUBAR => &mut w.menubar,
                    _ => &mut w.ruler,
                };
                *v = windowsteps::show_hide(*v, s.arg);
                Ok(Flow::Next)
            }
            VIEW_AS => {
                // LAY-07 §2.3: any view, allowed or not; Cycle (4) goes to
                // the next allowed one, Form → List → Table; in any mode.
                let layout = host.window().layout;
                let views = host
                    .db()
                    .layouts
                    .iter()
                    .find(|l| l.id == layout)
                    .map_or(fmstore::layouts::Views::decode(0), |l| {
                        fmstore::layouts::Views::decode(l.options)
                    });
                let w = host.window();
                let to = windowsteps::view_as(s.arg, views, w.view as u8);
                if let Some(v) = to {
                    w.view = [View::Form, View::List, View::Table][usize::from(v)];
                }
                Ok(Flow::Next)
            }
            SET_ZOOM_LEVEL => {
                use fmstore::scripts::ZOOM_LEVELS as LEVELS;
                let w = host.window();
                let at = LEVELS.iter().position(|z| u32::from(*z) >= w.zoom);
                let at = at.unwrap_or(3);
                // 9 and 10 (zoom in, out) are the engine's own.
                let z = match s.arg {
                    9 => Some(LEVELS[(at + 1).min(7)]),
                    10 => Some(LEVELS[at.saturating_sub(1)]),
                    k => windowsteps::zoom(k),
                };
                if let Some(z) = z {
                    w.zoom = u32::from(z);
                }
                Ok(Flow::Next)
            }
            // Files.
            NEW_FILE => ui(UiRequest::NewFile),
            // SCH-05 §2.3: a data source in the step node (key `20`).
            OPEN_FILE | CLOSE_FILE if p.get(&[], 0x20).is_some() => {
                let id = p
                    .get(&[], 0x20)
                    .and_then(|v| fmstore::tables::parse_id_value(&v))
                    .unwrap_or(0);
                if s.id == CLOSE_FILE {
                    // 🔸 a source not open: nothing, error 0. Its window
                    // closes too (v1.3 X12).
                    for (_, p) in self.more.open_sources.iter().filter(|(src, _)| *src == id) {
                        host.close_source_file(p);
                    }
                    self.more.open_sources.retain(|(src, _)| *src != id);
                    Ok(Flow::Next)
                } else {
                    let hidden = s.options & u32::from(fmstore::scripts::OPEN_HIDDEN) != 0;
                    self.open_source(host, frame, id, hidden)
                }
            }
            OPEN_FILE => ui(UiRequest::OpenFile),
            // Closing the current file stops the script.
            CLOSE_FILE => Ok(Flow::Suspend(
                Suspend::Ui(UiRequest::CloseFile),
                Pending::Ui(UiPending::Halt),
            )),
            // Bytes 22–23: 1 copy, 2 compacted, 3 clone, 4 self-contained.
            SAVE_A_COPY_AS => ui(UiRequest::SaveCopy {
                path: stored_path(p),
                kind: s.arg,
                folders: o & 0x200 != 0,
            }),
            // SCR-24 §2.8 (R01): without dialog, the stored file recovered
            // with the default options into `<name> Récupéré.fmp12` next to
            // it, and `Recuperer.log` there (`fmstore::recover`, STO-06).
            // 🔸 The error codes; with its dialog BaseCraft refuses it (3).
            RECOVER_FILE if !dialog => (|| {
                let path = stored_path(p).ok_or(error::UNAVAILABLE)?;
                let bytes = host.file_read(&path)?;
                let cut = path
                    .rfind('/')
                    .or_else(|| path.find(':'))
                    .map_or(0, |i| i + 1);
                let (dir, name) = path.split_at(cut);
                let out = format!("{dir}{}", fmstore::recover::output_name(name));
                let log = format!("{dir}{}", fmstore::recover::LOG_NAME);
                let opts = fmstore::recover::Options::default();
                let (r, lines) = match fmstore::recover::recover(name, &bytes, &opts) {
                    Ok((file, report)) => (Ok(file), report.lines),
                    Err(e) => (Err(u32::from(e.code)), e.lines),
                };
                if let Ok(file) = &r {
                    let w = host.file_write(&out, file, false);
                    if w.is_err() {
                        return crate::datafiles::write_result(w, &out);
                    }
                }
                let ms = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_millis() as i64);
                let off = (calc::functions::utc_offset_secs() / 60) as i16;
                let at = fmstore::recover::LogTime::from_unix_millis(ms, off);
                let old = host.file_read(&log).ok();
                let text = fmstore::recover::log_text(old.as_deref(), name, at, &lines);
                let _ = host.file_write(&log, &text, false);
                r.map(|_| Flow::Next)
            })(),
            RECOVER_FILE => Err(error::UNAVAILABLE),
            // ADD-01 §2.1: the package goes to the host's add-on folder.
            SAVE_AS_ADDON => match host.file_bytes() {
                Some(b) => match host.save_addon(&b) {
                    0 => Ok(Flow::Next),
                    e => Err(e),
                },
                None => Err(error::UNAVAILABLE),
            },
            PRINT_SETUP => ui(UiRequest::PrintSetup {
                dialog,
                setup: stored_page_setup(p),
            }),
            // PRN-02 v1.5 §2.1b: the `Comm` block of value `88`: the
            // offset + 1 numbers the first page; a range unless all pages.
            PRINT => {
                let job = p
                    .get(&[], u32::from(fmstore::scripts::PRINT_JOB))
                    .and_then(|v| fmstore::scripts::PrintJob::of_value(&v));
                ui(UiRequest::Print {
                    dialog,
                    first_page: job.map_or(1, |j| usize::from(j.offset) + 1),
                    pages: job
                        .filter(|j| !j.all_pages)
                        .map(|j| (usize::from(j.from), usize::from(j.to))),
                    setup: stored_page_setup(p),
                })
            }
            SAVE_AS_PDF => (|| {
                let (first_page, pages) = self.pdf_pages(host, frame, p)?;
                ui(UiRequest::SavePdf {
                    path: stored_path(p),
                    dialog,
                    // ponytail: the stored bit of « Append to existing PDF »
                    // is not decoded (FORMAT.md); read it here once known.
                    append: false,
                    source: s.arg,
                    first_page,
                    pages,
                })
            })(),
            // SCR-24 §2.7: the APP-15 §2.3.2 file of the found set (`01`)
            // or the current record (`02`, bytes 22–23); e-mail ignored.
            SAVE_AS_SNAPSHOT => (|| {
                let w = host.window().clone();
                let db = host.db();
                let (table, _) = layout_table(db, w.layout).ok_or(error::LAYOUT_MISSING)?;
                let t = db.table(table).ok_or(error::LAYOUT_MISSING)?;
                let rows: Vec<usize> = if s.arg == 2 {
                    w.record().into_iter().collect()
                } else {
                    w.found.to_vec()
                };
                let ids: Vec<u32> = rows
                    .iter()
                    .filter_map(|&r| Some(t.records.get(r)?.id))
                    .collect();
                let xml = crate::snapshot::fmpsl(&w, table, &ids);
                let name = format!("{}.fmpsl", w.host.file_name);
                match stored_path(p) {
                    Some(path) => {
                        let folders = o & 0x200 != 0;
                        crate::datafiles::write_result(
                            host.file_write(&path, xml.as_bytes(), folders),
                            &path,
                        )
                    }
                    None if host.save_file(&name, xml.as_bytes()) => Ok(Flow::Next),
                    None => Err(error::USER_CANCELED),
                }
            })(),
            SAVE_AS_EXCEL => ui(UiRequest::SaveExcel {
                path: stored_path(p),
                dialog,
            }),
            // Miscellaneous.
            OPEN_URL => (|| {
                let url = match p.calc(0) {
                    Some(c) => self.eval(host, frame, &c)?.to_text(),
                    None => String::new(),
                };
                if url.trim().is_empty() {
                    return Err(err::COMMAND_INVALID);
                }
                ui(UiRequest::OpenUrl { url, dialog })
            })(),
            SEND_MAIL => (|| {
                // [128] To, [129] CC, [130] BCC, [131] subject, [132] message.
                let mut part = |i| -> Result<String, u32> {
                    Ok(match p.calc(i) {
                        Some(c) => self.eval(host, frame, &c)?.to_text(),
                        None => String::new(),
                    })
                };
                let to = part(0)?;
                let q: Vec<String> = [("cc", 1), ("bcc", 2), ("subject", 3), ("body", 4)]
                    .into_iter()
                    .filter_map(|(k, i)| match part(i) {
                        Ok(v) if !v.is_empty() => Some(Ok(format!("{k}={}", url_escape(&v)))),
                        Ok(_) => None,
                        Err(e) => Some(Err(e)),
                    })
                    .collect::<Result<_, u32>>()?;
                let mut url = format!("mailto:{}", url_escape(&to));
                if !q.is_empty() {
                    url = format!("{url}?{}", q.join("&"));
                }
                ui(UiRequest::OpenUrl { url, dialog })
            })(),
            GET_FOLDER_PATH => (|| {
                let name = p.text(0).ok_or(err::COMMAND_INVALID)?;
                // [131] dialog title, [132] default location.
                let title = match p.calc(3) {
                    Some(c) => self.eval(host, frame, &c)?.to_text(),
                    None => String::new(),
                };
                let default = match p.calc(4) {
                    Some(c) => self.eval(host, frame, &c)?.to_text(),
                    None => String::new(),
                };
                Ok(Flow::Suspend(
                    Suspend::Ui(UiRequest::FolderPath { title, default }),
                    Pending::Ui(UiPending::Variable(name)),
                ))
            })(),
            // Set Web Viewer ([128] object name, [129] URL) and Perform
            // JavaScript in Web Viewer ([128] object name, [129] function
            // name, [128] key 3 the parameter count, the parameters at
            // [138 + i]): the host acts on the web viewer named on the
            // window's layout. Read from steps FileMaker 26 wrote (FORMAT.md §8).
            SET_WEB_VIEWER | PERFORM_JAVASCRIPT => (|| {
                let mut text = |e: &mut Self, h: &mut dyn Host, i: u32| -> Result<String, u32> {
                    Ok(match p.calc(i) {
                        Some(c) => e.eval(h, frame, &c)?.to_text(),
                        None => String::new(),
                    })
                };
                let name = text(self, host, 0)?;
                let second = text(self, host, 1)?;
                let layout = host.window().layout;
                let found = host
                    .db()
                    .layouts
                    .iter()
                    .find(|l| l.id == layout)
                    .is_some_and(|l| l.objects.iter().any(|o| o.name == name));
                if !found {
                    return Err(error::OBJECT_MISSING);
                }
                // NET-05 v1.1 §2.3.1: bytes 22–23 1 Reset, 2 Reload, 3 Go
                // Forward, 4 Go Back, 5 Go to URL (URL at part 0001);
                // any other value is Reset (§2.3).
                let action = if s.id == PERFORM_JAVASCRIPT {
                    let n = js_parameter_count(p);
                    let mut parameters = Vec::new();
                    for i in 0..n {
                        parameters.push(text(self, host, 10 + i)?);
                    }
                    WebAction::Js {
                        function: second,
                        parameters,
                    }
                } else {
                    match s.arg {
                        2 => WebAction::Reload,
                        3 => WebAction::Forward,
                        4 => WebAction::Back,
                        5 => WebAction::Go(second),
                        _ => WebAction::Reset,
                    }
                };
                match host.web_viewer(&name, action) {
                    0 => Ok(Flow::Next),
                    e => Err(e),
                }
            })(),
            FLUSH_WEB_COOKIES => {
                host.web_viewer("", WebAction::FlushCookies);
                Ok(Flow::Next)
            }
            // No speech, telephony, region monitoring or SQL data source
            // on Windows; FileMaker 26 returns these codes.
            SPEAK | DIAL_PHONE | REGION_MONITOR => Err(error::UNAVAILABLE),
            EXECUTE_SQL => Err(err::COMMAND_INVALID),
            ENABLE_TOUCH_KEYBOARD => Ok(Flow::Next),
            // SCR-12 §2.6, LOC-03 §1: the Spelling steps do what the
            // commands of Edit › Spelling do.
            CHECK_SELECTION => self.check_selection(host, s),
            CHECK_RECORD => ui(UiRequest::Dialog(crate::AppDialog::CheckRecord)),
            CHECK_FOUND_SET => ui(UiRequest::Dialog(crate::AppDialog::CheckFoundSet)),
            CORRECT_WORD => ui(UiRequest::Dialog(crate::AppDialog::CorrectWord)),
            SPELLING_OPTIONS => ui(UiRequest::Dialog(crate::AppDialog::SpellingOptions)),
            SELECT_DICTIONARIES => ui(UiRequest::Dialog(crate::AppDialog::SelectDictionaries)),
            EDIT_USER_DICTIONARY => ui(UiRequest::Dialog(crate::AppDialog::UserDictionary)),
            // SCR-21 §2.4: « Oui » stores 3 in bytes 24–25 (`bit::ON`).
            ALLOW_FORMATTING_BAR => {
                self.allow_formatting_bar = o & bit::ON != 0;
                Ok(Flow::Next)
            }
            // SCR-20 §2.1: the Launch Center's Favorites and Create tab.
            OPEN_FAVORITES => ui(UiRequest::Dialog(crate::AppDialog::Favorites)),
            OPEN_STARTER_SOLUTION => ui(UiRequest::Dialog(crate::AppDialog::StarterSolution)),
            // No main dictionaries ship with BaseCraft (SCR-12 §2.7 gives
            // only two numbers); popovers are not drawn, and the layout is
            // drawn every frame: nothing to do.
            // SCR-25 §2.3 (S01): no dictionary given (bytes 22–23 0): 5.
            SET_DICTIONARY if s.arg == 0 => Err(err::COMMAND_INVALID),
            SET_DICTIONARY | REFRESH_OBJECT | REFRESH_PORTAL => Ok(Flow::Next),
            // SCR-24 §2.3: closes the open popover; none open, 0.
            CLOSE_POPOVER => ui(UiRequest::ClosePopover),
            // SCR-24 §2.2: unknown at run time in FileMaker Pro 26 (4).
            EXECUTE_URL | VALIDATE_SCRIPTS => Err(err::UNKNOWN_COMMAND),
            // SCR-24 §2.5 (P01): 1551 from a picture or an empty container.
            INSTALL_PLUGIN => Err(err::PLUGIN_INSTALL),
            // Get ( UseSystemFormatsState ) and the locale elements' Active.
            SET_USE_SYSTEM_FORMATS => {
                calc::functions::set_use_system_formats(o & bit::ON != 0);
                Ok(Flow::Next)
            }
            REVERT_ON_ERROR => {
                self.revert_on_error = o & bit::ON != 0;
                Ok(Flow::Next)
            }
            // Exit Application: BaseCraft closes the file.
            EXIT_APPLICATION => Ok(Flow::Suspend(
                Suspend::Ui(UiRequest::CloseFile),
                Pending::Ui(UiPending::Halt),
            )),
            DELETE_PORTAL_ROW => self.delete_portal_row(host, dialog),
            SORT_BY_FIELD => (|| {
                self.commit(host)?;
                let f = s
                    .inline_field()
                    .or(host.window().field)
                    .ok_or(error::FIELD_MISSING)?;
                // ponytail: ascending; the stored order (bytes 22–23 read
                // as 2 = descending) was not seen in a file.
                let o = if s.arg == 2 {
                    SortOrder::Descending
                } else {
                    SortOrder::Ascending
                };
                let (table, to, _) = Self::context(host);
                let mut found = host.window().found.clone();
                sort(host.db(), to, &mut found, &[(f, o)], false);
                let fields = crate::sort_fields(host.db(), table, std::iter::once(f));
                let w = host.window();
                w.found = found;
                w.current = 0;
                w.sorted = true;
                w.sorted_now = true;
                w.sort = fields;
                Ok(Flow::Next)
            })(),
            // Transactions (REC-07): the records as they were at Open
            // Transaction. One already open goes on (`fmstore`'s
            // `Transaction::open`: a sub-script sees its caller's, §2.7).
            // The record being edited is committed first, outside the
            // block (v1.3 §2.2, X22, X23).
            OPEN_TRANSACTION => (|| {
                if self.transaction.is_some() {
                    return Ok(Flow::Next);
                }
                self.commit(host)?;
                let records = host
                    .db()
                    .tables
                    .iter()
                    .map(|t| (t.id, t.records.clone()))
                    .collect();
                self.transaction = Some(crate::Transaction {
                    records,
                    level: 0,
                    skip_auto: o & 0x1000 != 0,
                    skip_validation: o & 0x100 != 0,
                    entered: Vec::new(),
                    touched: Default::default(),
                });
                Ok(Flow::Next)
            })(),
            // Outside a block: the record is committed, 0 (`fmstore`'s
            // `Transaction::commit`; the editor refuses it, v1.3 §2.8). A
            // validation that fails here reverts the whole block, whatever
            // revert on error says; the detail names this step (§2.10, X42,
            // X46).
            COMMIT_TRANSACTION => (|| {
                // Other files are written now, before this one: the block
                // is reverted when one cannot be. 🔸 The detail then says why
                // too: of several files, some may be written already.
                let r = self.commit(host).map_err(|c| (c, String::new()));
                if let Err((c, why)) = r.and_then(|()| host.save_external()) {
                    let Some(level) = self.revert_transaction(host) else {
                        return Err(c);
                    };
                    self.error_detail = crate::location(frame, s);
                    if !why.is_empty() {
                        self.error_detail += &format!("\r{why}");
                    }
                    return Ok(Flow::Reverted(level, c));
                }
                self.transaction = None;
                Ok(Flow::Next)
            })(),
            // Revert Transaction: `0x100` with a condition ([128]), `0x200`
            // with an error code ([129]) and its message ([130]), as FileMaker
            // 26 writes them. With its options on, it reverts only when the
            // condition is a non-zero number (no condition: never, X33);
            // the code and message are `fmstore`'s `revert_error` (v1.3
            // §2.9). Outside a block: 3, no alert, on (§2.8).
            REVERT_TRANSACTION => (|| {
                if self.transaction.is_none() {
                    return Err(fmstore::transactions::NO_TRANSACTION.into());
                }
                if o & 0x300 != 0 {
                    let cond = p.calc(0).filter(|_| o & 0x100 != 0);
                    if !self.truth(host, frame, &cond)? {
                        return Ok(Flow::Next);
                    }
                }
                let code = match p.calc(1).filter(|_| o & 0x200 != 0) {
                    Some(c) => Some(self.eval(host, frame, &c)?.to_text()),
                    None => None,
                };
                let message = match p.calc(2).filter(|_| o & 0x200 != 0) {
                    Some(c) => self.eval(host, frame, &c)?.to_text(),
                    None => String::new(),
                };
                let (code, detail) = fmstore::transactions::revert_error(
                    code.as_deref(),
                    &message,
                    &crate::location(frame, s),
                );
                let level = self.revert_transaction(host).unwrap_or(1);
                self.error_detail = detail;
                Ok(Flow::Reverted(level, code.into()))
            })(),
            SET_ALLOWED_ORIENTATIONS => Err(err::UNKNOWN_COMMAND),
            // iOS notifications and AI accounts: 5 with no parameters
            // (FileMaker 26 on Windows), 3 otherwise.
            LOCAL_NOTIFICATION | CONFIGURE_AI_ACCOUNT => Err(if !has_params(p) {
                err::COMMAND_INVALID
            } else {
                error::UNAVAILABLE
            }),
            // The Script Workspace stops the running script (Claris: "FileMaker
            // Pro halts execution of the current script").
            // ponytail: full access asked as for the other design dialogs;
            // FileMaker's own rule for this step is not documented.
            // In a full-access script too: the dialog then works with the
            // account's own set.
            OPEN_SCRIPT_WORKSPACE if !host.db().own_full_access() => Err(engine::PRIVILEGES),
            OPEN_SCRIPT_WORKSPACE => Ok(Flow::Suspend(
                Suspend::Ui(UiRequest::Dialog(crate::AppDialog::ScriptWorkspace)),
                Pending::Ui(UiPending::Halt),
            )),
            OPEN_SETTINGS => ui(UiRequest::Dialog(crate::AppDialog::Preferences)),
            OPEN_FIND_REPLACE => ui(UiRequest::Dialog(crate::AppDialog::FindReplace)),
            OPEN_EDIT_SAVED_FINDS => ui(UiRequest::Dialog(crate::AppDialog::EditSavedFinds)),
            id if DESIGN_DIALOGS.contains(&id) && !host.db().own_full_access() => {
                Err(engine::PRIVILEGES)
            }
            id if UNSUPPORTED.contains(&id) => Err(error::UNAVAILABLE),
            // SCR-20 §2.1: the design dialogs BaseCraft has.
            id if DESIGN_DIALOGS.contains(&id) => {
                use crate::AppDialog as D;
                ui(UiRequest::Dialog(match id {
                    38 => D::ManageDatabase,
                    112 => D::ManageValueLists,
                    114 => D::FileOptions,
                    140 => D::ManageDataSources,
                    151 => D::ManageLayouts,
                    156 => D::ManageContainers,
                    _ => D::ManageThemes,
                }))
            }
            _ => return None,
        };
        Some(r)
    }

    /// Check Selection (SCR-12 §2.7: `0x1000` select entire contents, the
    /// field in the reference): a field named that is not active goes
    /// active first, its insertion point at the end, as for the editing
    /// steps (§2.5.1). Nothing selected, or a related field: nothing to
    /// check (🔸 the spec ran none of these).
    fn check_selection(&mut self, host: &mut dyn Host, s: &Step) -> Result<Flow, u32> {
        let active = host.window().field;
        let Some(f) = s.inline_field().or(active) else {
            return Ok(Flow::Next);
        };
        let Some(len) = self.field_value(host, f).map(|v| v.chars().count()) else {
            return Ok(Flow::Next);
        };
        if active != Some(f) {
            if !host.go_to_field(Some(f), false) {
                return Err(error::FIELD_MISSING);
            }
            let w = host.window();
            w.field = Some(f);
            w.object.clear();
            w.selection = (len, 0);
        }
        let (start, n) = if s.options & bit::SELECT != 0 {
            (0, len)
        } else {
            host.window().selection
        };
        let (table, _, rec) = Self::context(host);
        let same = host.db().table_of(f.to).map(|t| t.id) == Some(table);
        match rec {
            Some(record) if same && n > 0 => {
                ui(UiRequest::Dialog(crate::AppDialog::CheckSelection {
                    table,
                    record,
                    field: f.field,
                    start,
                    len: n,
                }))
            }
            _ => Ok(Flow::Next),
        }
    }

    /// Delete Portal Row: the related record of the current portal row,
    /// unless the account may not delete it or another window holds it.
    fn delete_portal_row(&mut self, host: &mut dyn Host, dialog: bool) -> Result<Flow, u32> {
        Self::context(host);
        let row = host.db().windows.portal_row;
        let Some((pto, r)) = row.filter(|r| r.1 != engine::CREATION_ROW) else {
            // 3 when no portal is concerned, else no row is active.
            self.active_portal_rows(host)?;
            return Err(error::RECORD_MISSING);
        };
        let table = host.db().table_of(pto).ok_or(err::TABLE_MISSING)?.id;
        if !host.db().can(engine::Action::Delete, table, Some(r)) {
            return Err(engine::RECORD_DENIED);
        }
        self.lock(host, table, r).map_err(u32::from)?;
        if !self.is_open(table, r) {
            let me = host.window().id;
            self.locks.release(me, table, r as u32);
        }
        if dialog {
            return Ok(confirm_delete(
                "Permanently delete this related record?",
                Pending::DeleteRow(table, r),
            ));
        }
        self.delete_row(host, table, r)?;
        host.window().portal_row = 0;
        Ok(Flow::Next)
    }

    /// The active portal row's occurrence and related record; none on the
    /// creation row, or in a master-detail portal, whose row is the
    /// layout's record.
    pub(crate) fn related_row(host: &mut dyn Host) -> Option<(u32, usize)> {
        let to = Self::context(host).1;
        let row = host.db().windows.portal_row;
        row.filter(|r| r.0 != to && r.1 != engine::CREATION_ROW)
    }

    /// Duplicate Record with a portal row active: the row's record is the
    /// one duplicated (FileMaker 26), as part of the layout's record's edit:
    /// Revert Record takes the copy out. 🔸 The copy's row is then active.
    pub(crate) fn duplicate_row(
        &mut self,
        host: &mut dyn Host,
        to: u32,
        r: usize,
    ) -> Result<(), u32> {
        let db = host.db();
        let table = db.table_of(to).ok_or(err::TABLE_MISSING)?.id;
        if !db.can(engine::Action::Create, table, None) {
            return Err(engine::RECORD_DENIED);
        }
        let copy = db.duplicate_record(table, r);
        let copy = copy.ok_or(error::RECORD_MISSING)?;
        self.open.push((table, copy, None));
        self.lock(host, table, copy).map_err(u32::from)?;
        let rows = self.active_portal_rows(host)?;
        if let Some(i) = rows.rows.iter().position(|&x| x == copy) {
            Self::enter_row(host, &rows, i as u32 + 1);
        }
        Ok(())
    }

    /// Portal filters see the script's `$$` variables, not those of the
    /// last frame drawn.
    fn publish_globals(&self, host: &mut dyn Host) {
        host.db().windows.globals = self.session.globals.clone();
    }

    /// The rows of the portal holding the active field, or of the layout's
    /// first portal.
    fn active_portal_rows(&mut self, host: &mut dyn Host) -> Result<PortalRows, u32> {
        let (_, to, rec) = Self::context(host);
        self.publish_globals(host);
        let w = host.window().clone();
        let db = host.db();
        let layout = db
            .layouts
            .iter()
            .find(|l| l.id == w.layout)
            .ok_or(error::LAYOUT_MISSING)?;
        let portals: Vec<&fmp12::layouts::LayoutObject> = layout
            .objects
            .iter()
            .filter(|o| o.portal.is_some())
            .collect();
        let in_portal = |o: &&fmp12::layouts::LayoutObject| {
            w.field.is_some_and(|f| {
                layout.objects.iter().any(|x| {
                    within(layout, x, o.id)
                        && x.field.is_some_and(|(t, fid, _)| {
                            (t & 0xFFF) as u32 == f.to && fid as u32 == f.field
                        })
                })
            })
        };
        // The active row's portal, else the active field's; a field
        // outside any portal: 3 (FileMaker 26); no active field: the first
        // portal.
        let row = w.portal_record.filter(|_| w.portal_row > 0);
        let active = |o: &&&fmp12::layouts::LayoutObject| {
            row.is_some_and(|p| p.portal == o.id) && (w.field.is_none() || in_portal(o))
        };
        let portal = portals
            .iter()
            .find(active)
            .or_else(|| match w.field {
                Some(_) => portals.iter().find(|o| in_portal(o)),
                // The list is front to back; ids are in creation order.
                // 🔸 FileMaker took the older, rearmost of two.
                None => portals.iter().min_by_key(|o| o.id),
            })
            .ok_or(error::UNAVAILABLE)?;
        Ok(Self::rows_of(db, &w, to, rec, portal))
    }

    /// The rows of the layout's first portal `is` accepts.
    pub(crate) fn portal_where(
        &mut self,
        host: &mut dyn Host,
        is: impl Fn(&fmp12::layouts::Layout, &fmp12::layouts::LayoutObject) -> bool,
    ) -> Option<PortalRows> {
        let (_, to, rec) = Self::context(host);
        self.publish_globals(host);
        let w = host.window().clone();
        let db = host.db();
        let layout = db.layouts.iter().find(|l| l.id == w.layout)?;
        let mut portals = layout.objects.iter().filter(|o| o.portal.is_some());
        let portal = portals.find(|o| is(layout, o))?;
        Some(Self::rows_of(db, &w, to, rec, portal))
    }

    /// Go to Field entered a field of a portal with no active row: the
    /// portal's first row is active (FileMaker 26). Not in a master-detail
    /// portal, whose rows are the layout's own records (🔸).
    pub(crate) fn enter_portal(&mut self, host: &mut dyn Host) {
        let w = host.window();
        let Some(f) = w
            .field
            .filter(|_| w.portal_row == 0 && w.mode != Mode::Find)
        else {
            return;
        };
        let rows = self.portal_where(host, |l, p| {
            let shows = |o: &&fmp12::layouts::LayoutObject| {
                o.field
                    .is_some_and(|(t, x, _)| (t & 0xFFF) as u32 == f.to && x as u32 == f.field)
            };
            l.objects
                .iter()
                .find(shows)
                .is_some_and(|o| within(l, o, p.id))
        });
        self.enter_related(host, rows);
    }

    /// [`Self::enter_first_row`] of a portal on related records.
    pub(crate) fn enter_related(&mut self, host: &mut dyn Host, rows: Option<PortalRows>) {
        let to = Self::context(host).1;
        if let Some(rows) = rows.filter(|p| p.to != to) {
            Self::enter_first_row(host, &rows);
        }
    }

    /// The portal's first reachable row is active, none when it has none.
    pub(crate) fn enter_first_row(host: &mut dyn Host, p: &PortalRows) {
        let (first, last) = p.reach();
        Self::enter_row(host, p, if first <= last { first } else { 0 });
    }

    /// The rows of `portal` on record `rec` of the layout's occurrence `to`.
    fn rows_of(
        db: &engine::Database,
        w: &crate::Window,
        to: u32,
        rec: Option<usize>,
        portal: &fmp12::layouts::LayoutObject,
    ) -> PortalRows {
        let (pto, shown) = portal
            .portal
            .map_or((0, (1, 1)), |p| ((p.0 & 0xFFF) as u32, (p.1, p.2)));
        let creates = rec.is_some() && pto != to && db.creates_related(to, pto).is_some();
        // A portal on the layout's own occurrence lists the found set.
        let mut related = match rec {
            Some(_) if pto == to => w.found.to_vec(),
            Some(r) => db.related(to, r, pto),
            None => Vec::new(),
        };
        db.filter_portal(portal, pto, &mut related);
        PortalRows {
            to: pto,
            portal: portal.id,
            rows: related,
            shown,
            creates,
        }
    }

    /// Go to Portal Row: the portal holding the active field, or the
    /// layout's first portal; the rows it shows (SCR-11 §2.3) and its
    /// creation row. The record stays open (FileMaker 26).
    fn go_to_portal_row(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
    ) -> Result<Flow, u32> {
        use fmstore::runtime::foundsteps::Dest;
        let rows = self.active_portal_rows(host)?;
        let (reach, portal) = (rows.reach(), rows.portal);
        let to = match s.arg {
            1 => Dest::First,
            2 => Dest::Last,
            3 => Dest::Previous,
            4 => Dest::Next,
            _ => Dest::Nth(match s.raw_params.calc(0) {
                Some(c) => self
                    .eval(host, frame, &c)?
                    .to_text()
                    .trim()
                    .parse()
                    .unwrap_or(0.0),
                None => 0.0,
            }),
        };
        let cur = u32::try_from(host.window().portal_row).unwrap_or(u32::MAX);
        let Some(row) = navsteps::portal_row(to, cur, reach) else {
            let exit = s.options & bit::EXIT_AFTER_LAST != 0;
            if navsteps::leaves_portal(to, exit, cur, reach.1) {
                host.window().portal_row = 0;
                return Ok(Flow::Next);
            }
            return Err(error::RECORD_MISSING);
        };
        Self::enter_row(host, &rows, row);
        // SCR-11 §2.3, CAL-34 §2.1: the step enters the row's first field,
        // the insertion point at its end, and no object is named.
        let layout = host.window().layout;
        let first = host.db().layouts.iter().find(|l| l.id == layout);
        let first = first.and_then(|l| {
            let mut inside = l.objects.iter().filter(|o| within(l, o, portal));
            inside.find_map(|o| o.field)
        });
        let field = first.map(|(t, f, rep)| FieldRef {
            to: (t & 0xFFF) as u32,
            field: f as u32,
            repetition: u16::try_from(rep.max(1)).unwrap_or(1),
        });
        let len = field.and_then(|f| self.field_value(host, f));
        let w = host.window();
        w.field = field;
        w.object.clear();
        w.selection = (len.map_or(0, |v| v.chars().count()), 0);
        Ok(Flow::Next)
    }

    /// Makes row `row` (0: none) of portal `p` the active one.
    pub(crate) fn enter_row(host: &mut dyn Host, p: &PortalRows, row: u32) {
        let (_, to, rec) = Self::context(host);
        let (pto, portal) = (p.to, p.portal);
        let at = (row as usize).checked_sub(1);
        let record = at.and_then(|i| p.rows.get(i)).copied();
        let id = record.and_then(|r| Some(host.db().table_of(pto)?.records.get(r)?.id));
        // The creation row has no record yet.
        let id = id.or((p.creates && at == Some(p.rows.len())).then_some(0));
        let w = host.window();
        // A master-detail row's record becomes the current one.
        let own = record.filter(|_| pto == to);
        if let Some(i) = own.and_then(|r| w.found.iter().position(|x| *x == r)) {
            w.current = i;
        }
        w.portal_row = id.map_or(0, |_| row as usize);
        w.portal_record = id
            .zip(own.or(rec))
            .map(|(record, parent)| crate::PortalRecord {
                to: pto,
                record,
                portal,
                layout: w.layout,
                parent,
            });
    }

    /// Go to Related Record: `[128]` key 17 = the related occurrence;
    /// the inline layout (bytes 22–23 = 5) or the current one (1).
    fn go_to_related(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
    ) -> Result<Flow, u32> {
        let p = &s.raw_params;
        let target = p
            .get(&[128], 17)
            .and_then(|b| fmp12::graph::to_ref(&b))
            .ok_or(err::TABLE_MISSING)?;
        let layout = match s.inline_id().filter(|_| s.arg == 5) {
            Some(l) => l,
            None => host.window().layout,
        };
        // SCR-11 v1.2 §2.5: a layout of another table is 414.
        let db = host.db();
        let tt = db.table_of(target).ok_or(err::TABLE_MISSING)?.id;
        let lt = layout_table(db, layout).map(|(_, t)| t.id);
        let fits = navsteps::related_layout(lt, Some(tt)).map_err(u32::from);
        self.commit(host)?;
        let (_, to, rec) = Self::context(host);
        let w = host.window().clone();
        let db = host.db();
        let match_all = s.options & bit::MATCH_ALL != 0;
        let from: Vec<usize> = if match_all {
            w.found.to_vec()
        } else {
            rec.into_iter().collect()
        };
        let mut related: Vec<usize> = from
            .iter()
            .flat_map(|&r| db.related(to, r, target))
            .collect();
        related.sort_unstable();
        related.dedup();
        // SCR-11 §2.5: from a row of a portal on the related table, that
        // row's record.
        let row = db.windows.portal_row.filter(|_| !match_all);
        let chosen = row.filter(|r| r.0 == target && r.1 != engine::CREATION_ROW);
        let chosen = chosen.map(|r| r.1);
        let Some(chosen) = chosen.or(related.first().copied()) else {
            return Err(error::RECORD_MISSING);
        };
        // FileMaker 26: no related record (101) comes first, and the
        // layout of another table is shown all the same.
        if fits.is_err() {
            self.go_to_layout(host, layout)?;
            fits?;
        }
        if s.options & bit::NEW_WINDOW != 0 {
            self.new_window(host, frame, s, None)?;
        }
        self.go_to_layout(host, layout)?;
        // The layout's own occurrence: only the layout changes.
        if target == to {
            return Ok(Flow::Next);
        }
        let show_only = s.options & bit::ONLY_RELATED != 0;
        // Without « show only », a record outside the found set there
        // shows all records.
        if !show_only && !host.window().found.contains(&chosen) {
            related = engine::show_all(host.db(), tt, &[], 0).0;
        }
        let w = host.window();
        if let Some(set) = navsteps::related_set(&w.found, related, &chosen, show_only) {
            w.found = set.into();
            w.sorted = false;
            w.sort.clear();
        }
        w.current = w.found.iter().position(|&r| r == chosen).unwrap_or(0);
        w.mode = Mode::Browse;
        Ok(Flow::Next)
    }

    /// Cut, Copy, Clear: the step's field or the active one; with
    /// neither, Copy with « select entire contents » copies the record,
    /// otherwise 3 (SCR-12 v1.2 §2.5).
    fn cut_copy_clear(&mut self, host: &mut dyn Host, s: &Step) -> Result<Flow, u32> {
        let f = s.inline_field().or(host.window().field);
        let Some(f) = f else {
            if s.id == sid::COPY && s.options & bit::SELECT != 0 {
                return self.copy_records(host, false);
            }
            return Err(error::UNAVAILABLE);
        };
        let op = match s.id {
            sid::COPY => Edit::Copy,
            sid::CUT => Edit::Cut,
            _ => Edit::Clear,
        };
        self.clip_edit(host, f, s, op)?;
        Ok(Flow::Next)
    }

    /// Cut, Copy, Clear and Paste on field `f` (SCR-12 §2.3) through
    /// [`editsteps::edit`]: all of it with « select entire contents », else
    /// the active field's selection. A field that is not active is
    /// entered first, the insertion point at its end (v1.2 §2.5.1): Copy
    /// and Cut there empty the clipboard, Clear marks the record modified,
    /// Paste inserts at the end.
    pub(crate) fn clip_edit(
        &mut self,
        host: &mut dyn Host,
        f: FieldRef,
        s: &Step,
        op: Edit,
    ) -> Result<(), u32> {
        // Cutting or pasting in a text one does not see would lose it.
        if op != Edit::Copy && !Self::sees(host, f) {
            return Err(engine::FIELD_DENIED);
        }
        let v = self
            .shown_field_value(host, f)
            .ok_or(error::RECORD_MISSING)?;
        let len = u32::try_from(v.chars().count()).unwrap_or(u32::MAX);
        let w = host.window();
        let active = (w.field == Some(f)).then(|| {
            let (at, n) = w.selection;
            (at as u32 + 1, n as u32)
        });
        let all = s.options & bit::SELECT != 0;
        let sel = editsteps::target(all, active, len);
        let e = editsteps::edit(&v, sel, op);
        if let Some(c) = e.copied {
            self.clipboard = Some(c.clone());
            host.set_clipboard(c);
        }
        let zero = |(at, n): (u32, u32)| (at as usize - 1, n as usize);
        let w = host.window();
        if active.is_none() {
            w.object.clear();
        }
        w.field = Some(f);
        w.selection = zero(e.selection);
        let Some(text) = e.text else {
            // v1.2 F05, v1.3 F11: Clear of an empty selection marks the
            // record modified, whether the field was active or not.
            if op == Edit::Clear {
                self.edit_field(host, f, Value::text(v), fmstore::undo::Action::Clear, None)?;
            }
            return Ok(());
        };
        let action = match op {
            Edit::Cut => fmstore::undo::Action::Cut,
            Edit::Clear => fmstore::undo::Action::Clear,
            _ => fmstore::undo::Action::Paste,
        };
        let sels = Some((zero(sel), zero(e.selection)));
        self.edit_field(host, f, Value::text(text), action, sels)
    }

    /// Copy Record (`all` = Copy All Records, the same order, one record
    /// after the other): each record through `editsteps::record_copy`
    /// (SCR-12 v1.3 F10, v1.4–v1.5 §2.8): one value per field object,
    /// the repetitions it shows joined by U+001D (empty ones keep their
    /// separators, v1.6 F18), top to bottom; a portal's field objects
    /// their shown rows, left to right, one per related record (F20),
    /// each row's repetitions joined (F19); a related field outside a
    /// portal and each merge field of a text object its first related
    /// record's value, empty with no relationship (F21); hidden tab
    /// panels included.
    fn copy_records(&mut self, host: &mut dyn Host, all: bool) -> Result<Flow, u32> {
        let (_, to, rec) = Self::context(host);
        let records = if all {
            host.window().found.to_vec()
        } else {
            vec![rec.ok_or(error::RECORD_MISSING)?]
        };
        let layout = host.window().layout;
        let db = host.db();
        let l = db.layouts.iter().find(|l| l.id == layout);
        // Repetition `rep` of field `f` of occurrence `occ` in record `r`
        // (`None`: the first related record's).
        let value = |occ: u32, f: u32, rep: u32, r: Option<usize>| {
            let (Some(t), Some(r)) = (db.table_of(occ), r) else {
                return String::new();
            };
            let v = db.shown_value(t.id, r, f, rep.max(1), None);
            v.map_or(String::new(), |v| v.to_text().replace('\r', "\u{b}"))
        };
        let source = |occ: u32, r: usize| {
            if occ == to {
                Some(r)
            } else {
                db.related(to, r, occ).first().copied()
            }
        };
        let copy = |r: usize| {
            let Some(l) = l else { return String::new() };
            let mut columns = vec![];
            for o in &l.objects {
                let top = l.absolute(o).top;
                if o.kind == 2
                    && let Some(text) = &o.text
                {
                    for (occ, f) in editsteps::merge_fields(text, |s| db.merge_field(s, to)) {
                        columns.push(((top, 0.0), vec![value(occ, f, 1, source(occ, r))]));
                    }
                    continue;
                }
                let Some((t, f, rep)) = o.field.filter(|_| o.kind == 1) else {
                    continue;
                };
                let (occ, f, rep) = ((t & 0xFFF) as u32, f as u32, rep.max(1) as u32);
                let portal = o
                    .parent
                    .and_then(|p| l.objects.iter().find(|x| x.id == p))
                    .and_then(|p| Some((p, p.portal?)));
                if let Some((p, (pto, rows, first))) = portal {
                    let related = db.related(to, r, (pto & 0xFFF) as u32);
                    let (a, b) = navsteps::reachable(first, rows, related.len());
                    let n = o.repetitions.max(1) as u32;
                    let mut vals: Vec<String> = (a..=b)
                        .filter_map(|i| related.get(i as usize - 1))
                        .map(|&rr| {
                            let shown: Vec<String> =
                                (rep..rep + n).map(|i| value(occ, f, i, Some(rr))).collect();
                            editsteps::repetitions_value(&shown)
                        })
                        .collect();
                    if vals.is_empty() {
                        vals.push(String::new());
                    }
                    columns.push(((l.absolute(p).top, l.absolute(o).left), vals));
                } else {
                    let from = source(occ, r);
                    let n = o.repetitions.max(1) as u32;
                    let shown: Vec<String> =
                        (rep..rep + n).map(|i| value(occ, f, i, from)).collect();
                    columns.push(((top, 0.0), vec![editsteps::repetitions_value(&shown)]));
                }
            }
            editsteps::record_copy(columns)
        };
        let text = records
            .iter()
            .map(|&r| copy(r))
            .collect::<Vec<_>>()
            .join("\r");
        self.clipboard = Some(text.clone());
        host.set_clipboard(text);
        Ok(Flow::Next)
    }

    /// The found set becomes `hits` (Browse mode). FND-02 §2.1: a refused
    /// criterion (400) keeps the previous found set; nothing found (401)
    /// leaves the script an empty one.
    pub(crate) fn found(
        &mut self,
        host: &mut dyn Host,
        hits: engine::Found,
        reqs: Vec<Request>,
    ) -> Result<Flow, u32> {
        let w = host.window();
        w.mode = Mode::Browse;
        w.requests.clear();
        if !reqs.is_empty() {
            w.last_find = reqs;
        }
        let hits = match hits {
            Ok(h) => h,
            Err(e) if e.keeps_found_set() => return Err(u32::from(e.code())),
            Err(e) => {
                w.found.clear();
                w.unsort_empty();
                return Err(u32::from(e.code()));
            }
        };
        w.found = hits.into();
        w.current = 0;
        w.sorted = false;
        w.sort.clear();
        Ok(Flow::Next)
    }

    /// Constrain or extend the found set with `reqs`, from occurrence `to`.
    fn combine(
        &mut self,
        host: &mut dyn Host,
        to: u32,
        extend: bool,
        reqs: Vec<Request>,
    ) -> Result<Flow, u32> {
        let found = host.window().found.clone();
        let scope = if extend {
            engine::FindScope::Extend(&found)
        } else {
            engine::FindScope::Constrain(&found)
        };
        let set = engine::find_in(host.db(), to, &reqs, scope);
        self.found(host, set, reqs)
    }

    /// Window chosen by a step: `Some(name)` (bytes 22–23 = 1, name at
    /// `[128]`), `None` for the current window.
    pub(crate) fn window_name(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
    ) -> Result<Option<String>, u32> {
        if s.arg != 1 {
            return Ok(None);
        }
        match s.raw_params.calc(0) {
            Some(c) => Ok(Some(self.eval(host, frame, &c)?.to_text())),
            None => Err(err::WINDOW_MISSING),
        }
    }

    /// The window named `name` ([`windowsteps::target`]): `None` the
    /// front (the host's) one, else back window `i`; 112 when none is.
    fn window_at(&self, host: &mut dyn Host, name: &str) -> Result<Option<usize>, u32> {
        let front = host.window().name.clone();
        let mut names: Vec<&str> = self.windows.iter().map(|w| w.name.as_str()).collect();
        names.push(&front);
        let i = windowsteps::target(&names, Some(name)).map_err(u32::from)?;
        Ok((i < self.windows.len()).then_some(i))
    }

    /// Brings the window named `name` to the front.
    pub(crate) fn select_window(&mut self, host: &mut dyn Host, name: &str) -> Result<(), u32> {
        let Some(i) = self.window_at(host, name)? else {
            return Ok(());
        };
        self.commit(host)?;
        let mut w = self.windows.remove(i);
        w.z = crate::stack_stamp();
        let old = std::mem::replace(host.window(), w);
        self.windows.push(old);
        Ok(())
    }

    /// Runs `f` on the window a step chooses (current or by name).
    fn with_window(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
        f: impl FnOnce(&mut Window),
    ) -> Result<(), u32> {
        let at = match self.window_name(host, frame, s)? {
            Some(n) => self.window_at(host, &n)?,
            None => None,
        };
        match at {
            Some(i) => f(&mut self.windows[i]),
            None => f(host.window()),
        }
        Ok(())
    }

    /// Height, width, top, left at positions 1–4 (`[129]`…`[132]`).
    fn geometry(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
    ) -> Result<[Option<f64>; 4], u32> {
        let mut g = [None; 4];
        for (i, v) in g.iter_mut().enumerate() {
            if let Some(c) = s.raw_params.calc(1 + i as u32) {
                *v = self.eval(host, frame, &c)?.to_text().trim().parse().ok();
            }
        }
        Ok(g)
    }

    /// New Window (and Go to Related Record in a new window): name at
    /// `[128]`, geometry at `[129…132]`, style in `[128]` key 3.
    fn new_window(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
        layout: Option<u32>,
    ) -> Result<Flow, u32> {
        // The record stays open, held by the window left behind (REC-07
        // §2.5, X10).
        let name = match s.raw_params.calc(0) {
            Some(c) => self.eval(host, frame, &c)?.to_text(),
            None => String::new(),
        };
        let geo = self.geometry(host, frame, s)?;
        let base = host.window().name.clone();
        let name = if name.is_empty() {
            // The back windows and the front one are open.
            windowsteps::new_window_name(&base, self.windows.len() + 1)
        } else {
            name
        };
        let mut w = host.window().clone();
        w.id = 1 + self.windows.iter().map(|x| x.id).fold(w.id, u32::max);
        w.name = name;
        w.field = None;
        w.object.clear();
        w.portal_row = 0;
        w.hidden = false;
        w.z = crate::stack_stamp();
        // SCR-16 v1.2 §2.4: its style value, part `0000` key `03`.
        w.style = fmstore::windows::value_of(s.raw_params.get(&[128], 3).as_deref());
        w.parent = Some(host.window().id);
        apply_geometry(&mut w, geo);
        let old = std::mem::replace(host.window(), w);
        self.windows.push(old);
        if let Some(l) = layout {
            self.go_to_layout(host, l)?;
        }
        Ok(Flow::Next)
    }
}

/// Sets the given values of `g` (height, width, top, left), in whole
/// points, sizes at least the minimum ([`windowsteps::place`]).
fn apply_geometry(w: &mut Window, g: [Option<f64>; 4]) {
    let r = |v: f64| v.round() as i32;
    let cur = [w.height, w.width, w.top, w.left].map(r);
    let new = windowsteps::place(cur, g.map(|v| v.map(r)));
    for (i, x) in [&mut w.height, &mut w.width, &mut w.top, &mut w.left]
        .into_iter()
        .enumerate()
    {
        if g[i].is_some() {
            *x = f64::from(new[i]);
        }
    }
}

/// Whether a step stores any parameter node (`[128 + p]`).
pub(crate) fn has_params(p: &fmp12::scripts::RawParams) -> bool {
    p.kv.keys()
        .any(|(path, _)| path.first().is_some_and(|x| *x >= 128))
}

/// Perform JavaScript in Web Viewer's parameter count: `[128]` key 3, a
/// big-endian u32 (FileMaker 26 writes `00 00 00 03` for three
/// parameters, at `[138]`, `[139]`, `[140]`). Capped at 100.
pub(crate) fn js_parameter_count(p: &fmp12::scripts::RawParams) -> u32 {
    p.get(&[128], 3)
        .map_or(0, |b| b.iter().fold(0u32, |n, x| (n << 8) | *x as u32))
        .min(100)
}

/// A step that only the application can do and that goes on when done.
fn ui(r: UiRequest) -> Result<Flow, u32> {
    Ok(Flow::Suspend(Suspend::Ui(r), Pending::Ui(UiPending::Done)))
}

/// Fields of the current layout in object order (FileMaker's default tab
/// order; ponytail: a custom tab order is not decoded).
fn layout_fields(host: &mut dyn Host) -> Vec<FieldRef> {
    let layout = host.window().layout;
    host.db()
        .layouts
        .iter()
        .find(|l| l.id == layout)
        .map(|l| {
            l.objects
                .iter()
                .filter(|o| o.kind == 1)
                .filter_map(|o| o.field)
                .map(|(t, f, r)| FieldRef {
                    to: (t & 0xFFF) as u32,
                    field: f as u32,
                    repetition: r.max(1) as u16,
                })
                .collect()
        })
        .unwrap_or_default()
}

/// Percent-encodes a `mailto:` part.
fn url_escape(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' | b'@' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}
