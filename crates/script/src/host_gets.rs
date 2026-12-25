//! The window's and the machine's `Get` values for cal01 (CAL-32 window
//! geometry, CAL-34 active field and object, CAL-37 screen, keys and
//! network): cal01 gives each its result type and its value without a
//! host; [`Seen`] gives the window's and the machine's values.

use crate::hostfns::Seen;
use crate::{Mode, View};
use cal01::Value as V;

/// The parameters cal01 answers with the window as its host.
const ROUTED: &[&str] = &[
    // CAL-32.
    "WindowTop",
    "WindowLeft",
    "WindowWidth",
    "WindowHeight",
    "WindowContentWidth",
    "WindowContentHeight",
    "WindowVisible",
    "WindowZoomLevel",
    "WindowStyle",
    "WindowOrientation",
    "WindowUUID",
    "WindowDesktopHeight",
    "WindowDesktopWidth",
    "AllowFormattingBarState",
    "LayoutViewState",
    "StatusAreaState",
    "MenubarState",
    // CAL-34.
    "ActiveFieldName",
    "ActiveFieldTableName",
    "ActiveFieldContents",
    "ActiveRepetitionNumber",
    "ActiveLayoutObjectName",
    "ActivePortalRowNumber",
    "ActiveSelectionStart",
    "ActiveSelectionSize",
    "ActiveRecordNumber",
    // CAL-37.
    "ScreenWidth",
    "ScreenHeight",
    "ScreenScaleFactor",
    "ScreenDepth",
    "ActiveModifierKeys",
    "SystemNICAddress",
    "GuidedAccessState",
    "HighContrastState",
    "RegionMonitorEvents",
    "TouchKeyboardState",
];

/// `Get ( param )` through cal01 when it is one of [`ROUTED`].
pub(crate) fn get(seen: &mut Seen, param: &str) -> Option<calc::Value> {
    let p = ROUTED.iter().find(|p| p.eq_ignore_ascii_case(param))?;
    calc::functions::cal01_get(p, seen)
}

fn int(n: impl Into<i64>) -> V {
    V::Text(n.into().to_string())
}

/// Points, rounded.
fn pts(x: f64) -> V {
    int(x.round() as i64)
}

/// CAL-32 `Get ( WindowUUID )`: 32 upper-case hexadecimal digits, the
/// same for a window on every call. ponytail: made from the file, the
/// window's id and a random key of the session, so a window opened in the
/// place of a closed one (same id) gets the closed one's.
fn window_uuid(file: &str, id: u32) -> String {
    use std::hash::{BuildHasher, Hasher};
    static KEY: std::sync::OnceLock<std::collections::hash_map::RandomState> =
        std::sync::OnceLock::new();
    let key = KEY.get_or_init(Default::default);
    let half = |salt: u8| {
        let mut h = key.build_hasher();
        h.write(file.as_bytes());
        h.write_u32(id);
        h.write_u8(salt);
        h.finish()
    };
    format!("{:016X}{:016X}", half(0), half(1))
}

impl Seen<'_> {
    /// The active field (Go to Field, Go to Object): its name, its
    /// occurrence's name, its contents (in Find mode the current request's
    /// criterion), else empty.
    fn active_field(&self, what: &str) -> V {
        let (w, db) = (self.window, self.db);
        let Some(f) = w.field else {
            return V::empty();
        };
        let text = match what {
            "ActiveFieldName" => db
                .table_of(f.to)
                .and_then(|t| t.field(f.field))
                .map(|x| x.name.clone()),
            "ActiveFieldTableName" => db
                .occurrences
                .iter()
                .find(|o| o.id == f.to)
                .map(|o| o.name.clone()),
            _ if w.mode == Mode::Find => {
                let key = if f.to == self.to {
                    f.field
                } else {
                    engine::related_key(f.to, f.field)
                };
                w.requests
                    .get(w.current_request)
                    .and_then(|r| r.criteria.iter().find(|c| c.0 == key))
                    .map(|c| c.1.clone())
            }
            _ => {
                let rep = f.repetition.max(1) as u32;
                let (t, r) = (db.table_of(f.to), self.record);
                let at = t
                    .zip(r)
                    .and_then(|(t, r)| db.field_record(self.to, r, f.to).map(|at| (t.id, at)));
                return at.map_or_else(V::empty, |(t, at)| {
                    calc::functions::to_cal01(&db.value_rep(t, at, f.field, rep))
                });
            }
        };
        V::Text(text.unwrap_or_default())
    }

    /// The Go to Object name, else the name of the active field's object.
    fn active_object(&self) -> String {
        let w = self.window;
        if !w.object.is_empty() {
            return w.object.clone();
        }
        let layout = self.db.layouts.iter().find(|l| l.id == w.layout);
        w.field
            .and_then(|f| {
                layout?.objects.iter().find(|o| {
                    o.field
                        .is_some_and(|(t, x, _)| (t & 0xFFF) as u32 == f.to && x as u32 == f.field)
                })
            })
            .map(|o| o.name.clone())
            .unwrap_or_default()
    }
}

impl cal01::Context for Seen<'_> {
    fn field(&self, _table: Option<&str>, _name: &str) -> Result<V, u32> {
        Err(102)
    }
    fn variable(&self, _name: &str, _rep: i64) -> V {
        V::empty()
    }
    fn set_variable(&mut self, _name: &str, _rep: i64, _value: V) {}
    fn current_year(&self) -> i32 {
        2000
    }

    fn get(&self, param: &str) -> V {
        let w = self.window;
        let h = &w.host;
        let field = w.field.is_some();
        match param {
            "WindowTop" => int(w.top.max(0.0) as i64),
            "WindowLeft" => int(w.left.max(0.0) as i64),
            "WindowWidth" => int(w.width.max(0.0) as i64),
            "WindowHeight" => int(w.height.max(0.0) as i64),
            "WindowContentWidth" => h.content.map_or_else(V::empty, |c| pts(c.0)),
            "WindowContentHeight" => h.content.map_or_else(V::empty, |c| pts(c.1)),
            "WindowVisible" => int(!w.hidden),
            "WindowZoomLevel" => int(w.zoom),
            "WindowStyle" => int(w.style()),
            "WindowUUID" => V::Text(window_uuid(&h.file_name, w.id)),
            // 🔸 CAL-32: all monitors in FileMaker; the window's screen here.
            "WindowDesktopHeight" => h.screen.map_or_else(V::empty, |s| pts(s.1)),
            "WindowDesktopWidth" => h.screen.map_or_else(V::empty, |s| pts(s.0)),
            // CAL-32 §2.2: 1 by default. ponytail: Allow Formatting Bar
            // (step 115) is not run, so it stays 1.
            "AllowFormattingBarState" => int(1),
            "LayoutViewState" => int(match w.view {
                View::Form => 0,
                View::List => 1,
                View::Table => 2,
            }),
            // CAL-32: a Card shows neither (3: hidden and locked).
            "StatusAreaState" if w.style() == 3 => int(3),
            "MenubarState" if w.style() == 3 => int(0),
            "StatusAreaState" => int(w.toolbar),
            "MenubarState" => int(w.menubar),
            "ActiveFieldName" | "ActiveFieldTableName" | "ActiveFieldContents" => {
                self.active_field(param)
            }
            // No active field: repetition 0, no selection (CAL-34 §2.1).
            "ActiveRepetitionNumber" => int(w.field.map_or(0, |f| f.repetition.max(1))),
            "ActiveSelectionStart" if field => int(w.selection.0 as i64 + 1),
            "ActiveSelectionSize" if field => int(w.selection.1 as i64),
            "ActiveSelectionStart" | "ActiveSelectionSize" => V::empty(),
            "ActiveLayoutObjectName" => V::Text(self.active_object()),
            "ActivePortalRowNumber" => int(w.portal_row as i64),
            // The current request in Find mode (CAL-34 §2.1).
            "ActiveRecordNumber" => int(match (w.mode, self.record) {
                (Mode::Find, _) => w.current_request as i64 + 1,
                (_, Some(_)) => w.current as i64 + 1,
                _ => 0,
            }),
            // Logical units: egui's points (CAL-37 §2.3).
            "ScreenWidth" => h.screen.map_or_else(V::empty, |s| pts(s.0)),
            "ScreenHeight" => h.screen.map_or_else(V::empty, |s| pts(s.1)),
            "ScreenScaleFactor" => h.scale.map_or_else(V::empty, |s| {
                V::Number(calc::num::from_f64(s).map(|n| n.round(2)))
            }),
            // ponytail: egui does not report the colour depth; every
            // current desktop display is 32-bit.
            "ScreenDepth" => h.screen.map_or_else(V::empty, |_| int(32)),
            "ActiveModifierKeys" => h
                .modifier_keys
                .map_or_else(|| cal01::get_default(param), int),
            "SystemNICAddress" => V::Text(calc::functions::nic_addresses()),
            _ => cal01::get_default(param),
        }
    }
}
