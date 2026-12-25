//! Script triggers fired by script steps, as in FileMaker: a step that
//! changes the mode, the record, the layout, the window or the active
//! object fires the triggers a user doing the same would fire.
//!
//! "Pre" triggers (OnObjectExit, OnRecordCommit, OnRecordRevert,
//! OnLayoutExit, OnModeExit, OnWindowClose, OnLastWindowClose) run their
//! script before the step; an `Exit Script [ False ]` cancels the step,
//! which fails with error 20 (`Get ( LastError )`, shown only without
//! Set Error Capture). "Post" triggers (OnObjectEnter, OnLayoutEnter,
//! OnModeEnter, OnRecordLoad, OnViewChange, OnWindowOpen) run after the
//! step, before the next one: the running script waits for them (it is
//! not interrupted in the middle of a step). For errors a trigger's
//! script is a sub-script of the step (SCR-04 v1.2 §2.7, SCR-03 v1.2
//! §2.2): `Get ( LastError )` is 0 at its start, and nothing is restored
//! after it: the caller reads the trigger script's last error.
//!
//! Not fired by steps, as FileMaker documents ("Actions that don't
//! activate script triggers"): OnObjectModify for Set Field, Set Field By
//! Name and Show Custom Dialog's input fields (they change the data, not
//! a layout object).
//!
//! ponytail: no trigger fires while a triggered script runs (no trigger
//! loops; FileMaker fires them and can loop); the host's [`Host::trigger`]
//! finds the scripts.

use fmp12::scripts::{Calc, Step, StepParams, id};
use fmp12::triggers::event;

use crate::steps::sid;
use crate::{Engine, Frame, Host, Mode, Run, View, Window};

/// FileMaker's "Command was canceled" (a pre trigger returned False).
pub const CANCELED: u32 = 20;

/// What kind of call a run's call is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Kind {
    /// A script (Perform Script, or the run's own).
    #[default]
    Script,
    /// A pre trigger's script: its result lets the step run or cancels it.
    Pre,
    /// A post trigger's script.
    Post,
}

/// What a step may change that fires post triggers.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Seen {
    name: String,
    windows: usize,
    layout: u32,
    mode: Mode,
    record: Option<usize>,
    view: View,
    focus: Option<u64>,
}

/// An event and the layout object it is on (`None`: the layout's or the
/// file's).
type Ev = (u16, Option<u64>);

impl Run {
    /// A triggered script is running.
    fn in_trigger(&self) -> bool {
        self.stack
            .frames
            .iter()
            .any(|c| c.body.kind != Kind::Script)
    }
}

/// The layout object with the focus: Go to Object's, else the first one
/// showing the active field.
fn focus(host: &mut dyn Host) -> Option<u64> {
    let w = host.window().clone();
    let l = host.db().layouts.iter().find(|l| l.id == w.layout)?;
    if !w.object.is_empty() {
        return l.objects.iter().find(|o| o.name == w.object).map(|o| o.id);
    }
    let f = w.field?;
    l.objects
        .iter()
        .find(|o| {
            o.field
                .is_some_and(|(to, fd, _)| (to & 0xFFF) as u32 == f.to && fd as u32 == f.field)
        })
        .map(|o| o.id)
}

fn seen(e: &Engine, host: &mut dyn Host) -> Seen {
    let focus = focus(host);
    let w: &Window = host.window();
    Seen {
        name: w.name.clone(),
        windows: e.windows.len(),
        layout: w.layout,
        mode: w.mode,
        record: w.record().filter(|_| w.mode != Mode::Find),
        view: w.view,
        focus,
    }
}

impl Engine {
    /// Before the top call's current step: runs its next pre trigger.
    /// True when a trigger's script was pushed (the step waits for it).
    pub(crate) fn pre_trigger(&mut self, run: &mut Run, host: &mut dyn Host) -> bool {
        if run.in_trigger() {
            return false;
        }
        let Some(top) = run.stack.top_mut() else {
            return false;
        };
        if top.body.pres.is_none() {
            let s = top.body.code.steps[top.pc].clone();
            let evs = self.pre_events(host, top, &s);
            top.body.pres = Some(evs);
        }
        loop {
            let Some(top) = run.stack.top_mut() else {
                return false;
            };
            let Some(ev) = top
                .body
                .pres
                .as_mut()
                .filter(|v| !v.is_empty())
                .map(|v| v.remove(0))
            else {
                return false;
            };
            if self.push_trigger(run, host, ev, Kind::Pre) {
                return true;
            }
        }
    }

    /// The pre events of step `s`, in FileMaker's order (object, record,
    /// layout, mode, window).
    fn pre_events(&mut self, host: &mut dyn Host, frame: &mut Frame, s: &Step) -> Vec<Ev> {
        let open = !(self.open.is_empty() && self.removed.is_empty());
        let obj = focus(host);
        let mode = host.window().mode;
        let leave = |v: &mut Vec<Ev>| {
            if let Some(o) = obj {
                v.push((event::OBJECT_EXIT, Some(o)));
            }
        };
        let commit = |v: &mut Vec<Ev>| {
            if open {
                v.push((event::RECORD_COMMIT, None));
            }
        };
        let mut v = Vec::new();
        match (&s.params, s.id) {
            (_, id::ENTER_BROWSE_MODE | id::ENTER_FIND_MODE | id::ENTER_PREVIEW_MODE) => {
                let to = match s.id {
                    id::ENTER_BROWSE_MODE => Mode::Browse,
                    id::ENTER_FIND_MODE => Mode::Find,
                    _ => Mode::Preview,
                };
                if to != mode {
                    leave(&mut v);
                    commit(&mut v);
                    v.push((event::MODE_EXIT, None));
                }
            }
            (_, id::COMMIT) => {
                leave(&mut v);
                commit(&mut v);
            }
            (_, id::REVERT_RECORD) if open => v.push((event::RECORD_REVERT, None)),
            (StepParams::GoToRecord { .. }, _) => {
                leave(&mut v);
                commit(&mut v);
            }
            (StepParams::GoToLayout { dest, .. }, _) => {
                let same = matches!(dest, fmp12::scripts::LayoutDest::Layout(l)
                    if *l == host.window().layout);
                if !same {
                    leave(&mut v);
                    commit(&mut v);
                    v.push((event::LAYOUT_EXIT, None));
                }
            }
            (StepParams::GoToField { field, .. }, _) => {
                if *field != host.window().field || !host.window().object.is_empty() {
                    leave(&mut v);
                }
            }
            (StepParams::GoToObject { .. }, _) => leave(&mut v),
            (_, sid::NEXT_FIELD | sid::PREVIOUS_FIELD) => leave(&mut v),
            (_, sid::CLOSE_WINDOW) => {
                let name = self.window_name(host, frame, s).ok().flatten();
                let front = name.is_none_or(|n| host.window().name.eq_ignore_ascii_case(&n));
                if front {
                    leave(&mut v);
                    commit(&mut v);
                }
                v.push((event::WINDOW_CLOSE, None));
                if front && self.windows.is_empty() {
                    v.push((event::LAST_WINDOW_CLOSE, None));
                }
            }
            _ => {}
        }
        v
    }

    /// What the post triggers compare after the step about to run;
    /// `None` while a triggered script runs.
    pub(crate) fn watch(&self, run: &Run, host: &mut dyn Host) -> Option<Seen> {
        (!run.in_trigger()).then(|| seen(self, host))
    }

    /// After a step: pushes the post triggers of what it changed (the
    /// first event's script on top, so it runs first). True if any.
    pub(crate) fn post_triggers(&mut self, run: &mut Run, host: &mut dyn Host, was: Seen) -> bool {
        if run.stack.is_empty() || run.in_trigger() {
            return false;
        }
        let now = seen(self, host);
        let mut evs: Vec<Ev> = Vec::new();
        if now.windows > was.windows {
            evs.push((event::WINDOW_OPEN, None));
        } else if now.name == was.name && now.windows == was.windows {
            let layout = now.layout != was.layout;
            if layout {
                evs.push((event::LAYOUT_ENTER, None));
            }
            if now.mode != was.mode {
                evs.push((event::MODE_ENTER, None));
            }
            if now.record.is_some() && (layout || now.record != was.record) {
                evs.push((event::RECORD_LOAD, None));
            }
            if now.view != was.view {
                evs.push((event::VIEW_CHANGE, None));
            }
            if let Some(o) = now.focus.filter(|_| now.focus != was.focus || layout) {
                evs.push((event::OBJECT_ENTER, Some(o)));
            }
        }
        let mut any = false;
        for ev in evs.into_iter().rev() {
            any |= self.push_trigger(run, host, ev, Kind::Post);
        }
        any
    }

    /// Pushes the script of the trigger set for `ev`, if any.
    fn push_trigger(&mut self, run: &mut Run, host: &mut dyn Host, ev: Ev, kind: Kind) -> bool {
        let Some((script, param)) = host.trigger(ev.0, ev.1) else {
            return false;
        };
        let Some(i) = self.scripts.iter().position(|s| s.id == script) else {
            return false;
        };
        // As a missing script: the event goes on.
        if host.db().script_access(script) == fmp12::security::NO_ACCESS {
            return false;
        }
        let value = param
            .and_then(|c: Calc| {
                let mut frame = crate::bare_frame(host.window().layout);
                self.eval(host, &mut frame, &c).ok()
            })
            .unwrap_or_else(calc::Value::empty);
        self.push(host, run, i, value);
        // A file trigger's script (APP-02, as `fmstore::runtime` runs it)
        // starts as a launch and leaves the error state as it found it.
        let file = ev.0 >= event::FIRST_WINDOW_OPEN;
        let saved = file.then(|| self.session.save());
        if let Some(c) = run.stack.top_mut() {
            c.body.kind = kind;
            c.body.saved = saved;
        }
        if file {
            self.session.launch();
        } else {
            self.session.last_error = 0;
        }
        true
    }

    /// A triggered call returned with `result`: a pre trigger's False
    /// cancels its step (error 20).
    pub(crate) fn trigger_returned(
        &mut self,
        run: &mut Run,
        host: &mut dyn Host,
        kind: Kind,
        result: &calc::Value,
    ) {
        if kind == Kind::Pre && !(result.is_empty() || result.truth()) {
            self.complete(run, host, crate::Flow::Next, CANCELED)
        }
    }
}
