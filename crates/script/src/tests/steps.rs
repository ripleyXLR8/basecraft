//! Tests of the M5 step groups (`steps.rs`) and of the debugger's
//! stepping, on the People database of `tests.rs`. Parameters are laid out
//! as FileMaker 26 stores them (FORMAT.md §8).

use super::*;

/// LAY-07 §2.3–2.4 (V09, V10): Cycle skips views that are not allowed;
/// in Preview, Go to Record moves by page and keeps the record.
#[test]
fn view_as_cycle_and_preview_pages() {
    let mut h = TestHost::new(PEOPLE);
    h.db.layouts[0].options |= fmp12::layouts::setup::NO_FORM;
    let to = |dest| {
        step(
            id::GO_TO_RECORD,
            StepParams::GoToRecord {
                dest,
                exit_after_last: false,
                dialog: false,
            },
        )
    };
    let steps = vec![
        rawp(sid::VIEW_AS, &[], 2, 2),
        rawp(sid::VIEW_AS, &[], 2, 4),
        var_c(&h, "$a", "Get ( LayoutViewState )"),
        rawp(sid::VIEW_AS, &[], 2, 4),
        var_c(&h, "$b", "Get ( LayoutViewState )"),
        rawp(sid::VIEW_AS, &[], 2, 1),
        var_c(&h, "$c", "Get ( LayoutViewState ) & Get ( LastError )"),
        to(RecordDest::Next),
        step(id::ENTER_PREVIEW_MODE, StepParams::Mode { pause: false }),
        to(RecordDest::Last),
        exit_c(
            &h,
            "$a & $b & $c & \"|\" & Get ( WindowMode ) & Get ( PageNumber ) & Get ( RecordNumber )",
        ),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "2100|212");
}
use crate::steps::sid;

/// Compiles a calculation in script context.
pub(super) fn calc(h: &TestHost, src: &str) -> Calc {
    text::Names {
        db: &h.db,
        scripts: &[],
    }
    .compile(src)
    .unwrap()
}

/// A raw step without inline reference: calculations at `[128 + i]`,
/// option bits, bytes 22–23.
pub(super) fn rawp(id: u16, calcs: &[Calc], options: u32, arg: u16) -> Step {
    let mut s = raw_step(id, T, NAME, calcs, options);
    s.raw[6..20].fill(0);
    s.arg = arg;
    s
}

/// Perform JavaScript in Web Viewer as FileMaker 26 writes it: object and
/// function names at `[128]`, `[129]`, the parameter count in `[128]` key 3
/// (u32) and the parameters at `[138 + i]`.
fn js_step(names: &[Calc], params: &[Calc]) -> Step {
    let mut s = rawp(sid::PERFORM_JAVASCRIPT, names, 0x4000, 0);
    for (i, c) in params.iter().enumerate() {
        s.raw_params.set_calc(10 + i as u32, Some(c));
    }
    let n = params.len() as u32;
    s.raw_params.put(&[128], 3, n.to_be_bytes().to_vec());
    s
}

/// A raw step on field `f` (inline reference).
fn rawf(id: u16, f: u32, calcs: &[Calc], options: u32) -> Step {
    raw_step(id, T, f, calcs, options)
}

/// Puts the three fields on layout 1, named after them.
pub(super) fn with_fields(h: &mut TestHost) {
    h.db.layouts[0].objects = [(NAME, "Name"), (AGE, "Age"), (CITY, "City")]
        .iter()
        .enumerate()
        .map(|(i, (f, n))| fmp12::layouts::LayoutObject {
            id: i as u64 + 1,
            kind: 1,
            field: Some((T as u64, *f as u64, 1)),
            name: n.to_string(),
            ..Default::default()
        })
        .collect();
}

/// Runs `steps` as script 1 with error capture on; the result is the
/// last step's Exit Script value.
pub(super) fn go(h: &mut TestHost, steps: Vec<Step>) -> (Engine, Outcome) {
    let mut all = vec![step(id::SET_ERROR_CAPTURE, StepParams::Switch(true))];
    all.extend(steps);
    let mut e = Engine::new(vec![script(1, all)]);
    let o = e.perform(h, 1, None);
    (e, o)
}

pub(super) fn exit_c(h: &TestHost, src: &str) -> Step {
    step(id::EXIT_SCRIPT, StepParams::ExitScript(Some(calc(h, src))))
}

pub(super) fn var_c(h: &TestHost, name: &str, src: &str) -> Step {
    step(
        id::SET_VARIABLE,
        StepParams::SetVariable {
            name: name.into(),
            value: Some(calc(h, src)),
            repetition: None,
        },
    )
}

/// Every step id of the catalogue: what the engine does with a new step
/// (FileMaker's default parameters). Prints the table of PROGRESS.md
/// with `--nocapture`.
#[test]
fn step_coverage() {
    struct Count(TestHost, Vec<u16>);
    impl Host for Count {
        fn db(&mut self) -> &mut Database {
            &mut self.0.db
        }
        fn window(&mut self) -> &mut Window {
            &mut self.0.win
        }
        fn other(&mut self, s: &Step) -> u32 {
            self.1.push(s.id);
            error::UNAVAILABLE
        }
    }
    let (mut runs, mut stub, mut host) = (Vec::new(), Vec::new(), Vec::new());
    for id in 1..=250u16 {
        let Some(name) = fmp12::scripts::step_name(id) else {
            continue;
        };
        let mut h = Count(TestHost::new(PEOPLE), Vec::new());
        let mut e = Engine::new(vec![script(1, vec![Step::new(id)])]);
        e.perform(&mut h, 1, None);
        let line = format!("{id} {name}");
        if !h.1.is_empty() {
            host.push(line);
        } else if UNSUPPORTED.contains(&id)
            || [sid::SPEAK, sid::DIAL_PHONE, sid::EXECUTE_SQL].contains(&id)
            || [
                sid::RECOVER_FILE,
                sid::SET_ALLOWED_ORIENTATIONS,
                sid::REGION_MONITOR,
                sid::LOCAL_NOTIFICATION,
                sid::CONFIGURE_AI_ACCOUNT,
                crate::datafiles::INSERT_OBJECT,
                sid::EXECUTE_URL,
                sid::VALIDATE_SCRIPTS,
                sid::INSTALL_PLUGIN,
            ]
            .contains(&id)
        {
            stub.push(line);
        } else {
            runs.push(line);
        }
    }
    println!("RUNS {}: {}", runs.len(), runs.join(", "));
    println!("DESKTOP ERROR {}: {}", stub.len(), stub.join(", "));
    println!("NOT RUN {}: {}", host.len(), host.join(", "));
    let partial: Vec<String> = PARTIAL_STEPS
        .iter()
        .map(|(id, why)| {
            let line = format!("{id} {}", fmp12::scripts::step_name(*id).unwrap_or("?"));
            assert!(
                runs.contains(&line),
                "{line} is listed as partial but does not run"
            );
            format!("{line} ({why})")
        })
        .collect();
    println!("PARTIAL {}: {}", partial.len(), partial.join(", "));
    assert_eq!(runs.len() + stub.len() + host.len(), 222);
    // Every step runs; none is left to `Host::other` (PROGRESS.md M5).
    assert_eq!(
        (runs.len(), stub.len(), host.len()),
        (177, 45, 0),
        "{host:?}"
    );
}

/// `Get()` flags a script on a real file answers (docs/COVERAGE.md):
/// each one of docs/reference/get_functions.txt is evaluated by Exit
/// Script; "needs a host" (1225) means no BaseCraft layer answers it.
#[test]
fn get_coverage() {
    let blank =
        fmp12::File::from_bytes(include_bytes!("../../../fmp12/assets/blank.fmp12").to_vec())
            .unwrap();
    let db = Database::load(&blank).unwrap();
    let layout = db.layouts.first().map_or(0, |l| l.id);
    let mut win = Window::new(&db, layout);
    // What the app fills in for every run (`App::script_window`).
    win.host = crate::HostInfo {
        file_name: "blank".into(),
        file_path: "file:/C:/blank.fmp12".into(),
        file_size: Some(1),
        content: Some((800.0, 560.0)),
        screen: Some((1920.0, 1080.0)),
        scale: Some(1.0),
        modifier_keys: Some(0),
        quick_find: String::new(),
        record_open: 0,
        web_pages: Default::default(),
    };
    let mut h = TestHost {
        db,
        win,
        answers: VecDeque::new(),
        dialogs: Vec::new(),
        errors: Vec::new(),
        saves: Ok(()),
        saved: vec![],
    };
    let flags: Vec<&str> = calc::functions::GET_REFERENCE
        .lines()
        .filter_map(|l| l.trim().strip_prefix("Get ( ")?.strip_suffix(" )"))
        .filter(|f| *f != "flag")
        .collect();
    let (mut answered, mut missing, mut uncompiled) = (Vec::new(), Vec::new(), Vec::new());
    for f in &flags {
        let names = text::Names {
            db: &h.db,
            scripts: &[],
        };
        // A flag the script compiler does not know cannot be answered.
        let Ok(c) = names.compile(&format!("Get ( {f} )")) else {
            missing.push(*f);
            uncompiled.push(*f);
            continue;
        };
        let exit = step(id::EXIT_SCRIPT, StepParams::ExitScript(Some(c)));
        let (_, o) = go(&mut h, vec![exit]);
        if o.last_error == calc::error::code::NOT_SUPPORTED {
            missing.push(*f);
        } else {
            answered.push(*f);
        }
    }
    for p in PARTIAL_GET {
        assert!(flags.contains(&p), "{p} is not a Get flag");
    }
    answered.retain(|f| !PARTIAL_GET.contains(f));
    missing.retain(|f| !PARTIAL_GET.contains(f));
    println!("ANSWERED {}: {}", answered.len(), answered.join(", "));
    println!("PARTIAL {}: {}", PARTIAL_GET.len(), PARTIAL_GET.join(", "));
    println!("MISSING {}: {}", missing.len(), missing.join(", "));
    println!(
        "NOT COMPILED {}: {}",
        uncompiled.len(),
        uncompiled.join(", ")
    );
    assert_eq!(flags.len(), 138);
    // Every flag now has a value: a `Get` no host answers is cal01's value
    // outside a script (CAL-33 … CAL-39), not error 3, so the 24 flags no
    // host answers count as answered (empty, cal01's default).
    assert_eq!(
        (answered.len(), PARTIAL_GET.len(), missing.len()),
        (135, 3, 0)
    );
}

/// Flags answered with a fixed or approximate value, or only in some
/// states (docs/COVERAGE.md).
const PARTIAL_GET: [&str; 3] = [
    // Only a record a script opened.
    "ModifiedFields",
    // No Caps Lock (egui does not report it).
    "ActiveModifierKeys",
    // Counted on commits and per record replaced (Relookup and imports
    // do not count: CAL-33 v1.2 §2.4 🔸).
    "RecordModificationCount",
];

/// Steps that run but ignore stored options or do nothing where FileMaker
/// acts (docs/COVERAGE.md), with the reason.
const PARTIAL_STEPS: [(u16, &str); 15] = [
    (
        37,
        "self-contained copy keeps external containers outside; automatic open and email ignored",
    ),
    (56, "a reference keeps the file data too"),
    (63, "mailto: only, no SMTP"),
    (84, "does nothing"),
    (131, "dialog storage and compression options not applied"),
    (132, "automatically open and create email ignored"),
    (175, "JavaScript in a real web viewer not specified"),
    (209, "no dictionaries"),
    (237, "desktop app only"),
    (
        42,
        "stored page setup not restored: the dialog, or the file's setup",
    ),
    (
        43,
        "no print dialog or stored options: system viewer, or default printer",
    ),
    (
        3,
        "schema, layouts, scripts only: no UUIDs, DDR_INFO, step parameters",
    ),
    (160, "http and https only; some cURL options ignored"),
    (203, "portalData not written to a portal of the layout"),
    (225, "the lines written are not specified (SCR-24 §2.6)"),
];

#[test]
fn control_steps() {
    let mut h = TestHost::new(PEOPLE);
    // Perform Script by name ([130]) with a parameter ([128]).
    let mut by_name = rawp(id::PERFORM_SCRIPT, &[calc(&h, "\"p\"")], 0x4800, 0);
    by_name
        .raw_params
        .kv
        .insert((vec![130, 5], 5), calc(&h, "\"S2\"").0);
    by_name.params = StepParams::PerformScript {
        script: None,
        parameter: Some(calc(&h, "\"p\"")),
    };
    let sub = vec![exit_c(&h, "Get ( ScriptParameter ) & Get ( ScriptName )")];
    let mut timer = rawp(sid::INSTALL_ON_TIMER, &[calc(&h, "1"), calc(&h, "5")], 0, 0);
    timer.raw[6..9].copy_from_slice(&[2, 1, 2]);
    let main = vec![
        step(id::SET_ERROR_CAPTURE, StepParams::Switch(true)),
        by_name,
        timer,
        rawp(sid::SET_ERROR_LOGGING, &[calc(&h, "\"ctx\"")], 0x3_4000, 0),
        step(id::ALLOW_USER_ABORT, StepParams::Switch(false)),
        exit_c(&h, "Get ( ScriptResult ) & Get ( AllowAbortState )"),
    ];
    let mut e = Engine::new(vec![script(1, main), script(2, sub)]);
    let o = e.perform(&mut h, 1, None);
    assert_eq!(o.result.to_text(), "pS20");
    assert_eq!(
        e.timer.as_ref().map(|t| (t.script, t.interval)),
        Some((2, 5.0))
    );
    assert!(e.error_logging.is_some());
    // Halt Script stops every level.
    let mut e = Engine::new(vec![
        script(1, vec![perform(2, None), var("$x", "1")]),
        script(2, vec![plain(id::HALT_SCRIPT)]),
    ]);
    assert!(e.perform(&mut h, 1, None).halted);
}

/// Window, focus and open-record flags (docs/COVERAGE.md, `Get()`).
#[test]
fn get_window_and_record_flags() {
    let mut h = TestHost::new(PEOPLE);
    with_fields(&mut h);
    h.win.host.file_name = "People".into();
    h.win.host.quick_find = "ann".into();
    let all = "Get ( ActiveFieldName ) & \"|\" & Get ( ActiveRepetitionNumber ) & \"|\" & \
               Get ( ActiveLayoutObjectName ) & \"|\" & Get ( ModifiedFields )";
    let steps = vec![
        // No active field: empty, not "needs a host".
        var_c(&h, "$none", all),
        step(
            id::GO_TO_OBJECT,
            StepParams::GoToObject {
                name: Some(calc(&h, "\"Age\"")),
                repetition: None,
            },
        ),
        set_field(CITY, "\"Lyon\""),
        set_field(NAME, "\"Ann\""),
        var_c(&h, "$on", all),
        exit_c(
            &h,
            "$none & \"/\" & $on & \"/\" & Get ( FileName ) & Get ( QuickFindText ) & \
             Get ( LastError )",
        ),
    ];
    let (_, o) = go(&mut h, steps);
    // CAL-33 v1.2 §2.3 (M07): setting Name to its own value lists it;
    // the fields come in field-id order.
    assert_eq!(
        (o.result.to_text(), o.last_error),
        ("|0||/Age|1|Age|Name\rCity/Peopleann0".to_string(), 0)
    );
    // CurrentPrivilegeSetName compiles (CAL-42b v1.4: the old flag name
    // PrivilegeSetName is refused).
    assert!(
        text::Names {
            db: &h.db,
            scripts: &[]
        }
        .compile("Get ( CurrentPrivilegeSetName )")
        .is_ok()
    );
}

#[test]
fn navigation_steps() {
    let mut h = TestHost::new(PEOPLE);
    with_fields(&mut h);
    let steps = vec![
        rawp(sid::NEXT_FIELD, &[], 0, 0),
        rawp(sid::NEXT_FIELD, &[], 0, 0),
        var_c(&h, "$a", "Get ( ActiveFieldName )"),
        rawp(sid::PREVIOUS_FIELD, &[], 0, 0),
        rawp(sid::PREVIOUS_FIELD, &[], 0, 0),
        var_c(&h, "$b", "Get ( ActiveFieldName )"),
        step(
            id::GO_TO_OBJECT,
            StepParams::GoToObject {
                name: Some(calc(&h, "\"Age\"")),
                repetition: None,
            },
        ),
        var_c(&h, "$c", "Get ( ActiveFieldName )"),
        step(
            id::GO_TO_OBJECT,
            StepParams::GoToObject {
                name: Some(calc(&h, "\"Nope\"")),
                repetition: None,
            },
        ),
        exit_c(
            &h,
            "$a & \"/\" & $b & \"/\" & $c & \"/\" & Get ( LastError )",
        ),
    ];
    let (_, o) = go(&mut h, steps);
    // Previous from the first field wraps to the last.
    assert_eq!(o.result.to_text(), "Age/City/Age/116");
}

#[test]
fn go_to_related_record() {
    let (mut h, [inv, ito, ..]) = lookup_host();
    let cto =
        h.db.occurrences
            .iter()
            .find(|o| o.name == "Clients")
            .unwrap()
            .id;
    let clients =
        h.db.layouts
            .iter()
            .find(|l| l.name == "Clients")
            .unwrap()
            .id;
    let lo = (cto - 128) as u16;
    let gtrr = |options: u32| {
        let mut s = rawp(sid::GO_TO_RELATED_RECORD, &[], options, 5);
        s.raw[6..9].copy_from_slice(&[2, 1, clients as u8]);
        s.raw_params
            .kv
            .insert((vec![128], 17), vec![3, 0xD0, (lo >> 8) as u8, lo as u8]);
        s
    };
    let (_, o) = go(&mut h, vec![gtrr(0x200_0000)]);
    assert_eq!(o.last_error, 0);
    assert_eq!(h.win.layout, clients);
    // Only the related client (Ada), not Bob.
    assert_eq!(h.win.found.len(), 1);
    // From Clients back to Invoices on the current layout: 414.
    let back = {
        let lo = (ito - 128) as u16;
        let mut s = rawp(sid::GO_TO_RELATED_RECORD, &[], 0x200_0000, 1);
        s.raw_params
            .kv
            .insert((vec![128], 17), vec![3, 0xD0, (lo >> 8) as u8, lo as u8]);
        s
    };
    let (_, o) = go(&mut h, vec![back]);
    assert_eq!(o.last_error, 414);
    // In a new window: the first window stays behind it.
    let invoices =
        h.db.layouts
            .iter()
            .find(|l| l.name == "Invoices")
            .unwrap()
            .id;
    h.win = Window::new(&h.db, invoices);
    let (e, o) = go(&mut h, vec![gtrr(0x202_0000)]);
    assert_eq!(o.last_error, 0);
    assert_eq!(e.windows.len(), 1);
    assert_eq!(e.windows[0].layout, invoices);
    // As FileMaker 26 does (observed): without « show only », a client
    // outside the found set there shows all the clients.
    let clients_window = |h: &mut TestHost| {
        let mut w = Window::new(&h.db, clients);
        w.found = vec![1].into();
        w.current = 0;
        h.win = w;
    };
    clients_window(&mut h);
    go(
        &mut h,
        vec![
            step(
                id::GO_TO_LAYOUT,
                StepParams::GoToLayout {
                    dest: LayoutDest::Layout(invoices),
                    animation: 0,
                },
            ),
            gtrr(0),
        ],
    );
    assert_eq!(h.win.layout, clients);
    assert_eq!(*h.win.found, vec![0, 1]);
    assert_eq!(h.win.current, 0);
    // The layout's own occurrence: found set and record stay.
    let own = {
        let mut s = gtrr(0x200_0000);
        s.arg = 1;
        s
    };
    clients_window(&mut h);
    h.win.found = vec![0, 1].into();
    h.win.current = 1;
    let (_, o) = go(&mut h, vec![own]);
    assert_eq!(o.last_error, 0);
    assert_eq!(*h.win.found, vec![0, 1]);
    assert_eq!(h.win.current, 1);
    // Bob has no invoice: 101, before the layout's 414.
    let mut wrong = gtrr(0x200_0000);
    let lo = (ito - 128) as u16;
    wrong
        .raw_params
        .kv
        .insert((vec![128], 17), vec![3, 0xD0, (lo >> 8) as u8, lo as u8]);
    let (_, o) = go(&mut h, vec![wrong]);
    assert_eq!(o.last_error, 101);
    let _ = inv;
}

/// Perform Find on a related field: clients having a matching invoice.
#[test]
fn perform_find_related_field() {
    let (mut h, [_, ito, cid, ..]) = lookup_host();
    let clients =
        h.db.layouts
            .iter()
            .find(|l| l.name == "Clients")
            .unwrap()
            .id;
    let crit = |omit: bool, t: &str| FindRequest {
        omit,
        criteria: vec![(
            FieldRef {
                to: ito,
                field: cid,
                repetition: 1,
            },
            t.to_string(),
        )],
    };
    for (omit, t, want, err) in [
        (false, "1", vec![0], 0),
        (true, "1", vec![1], 0),
        (false, "3", vec![], 401),
    ] {
        h.win = Window::new(&h.db, clients);
        let find = step(
            id::PERFORM_FIND,
            StepParams::Find {
                pause: false,
                restore: true,
                requests: vec![crit(omit, t)],
            },
        );
        let (_, o) = go(&mut h, vec![find]);
        assert_eq!(o.last_error, err, "{omit} {t}");
        assert_eq!(*h.win.found, want, "{omit} {t}");
    }
}

#[test]
fn editing_steps() {
    let mut h = TestHost::new(PEOPLE);
    with_fields(&mut h);
    // SCR-12 v1.2 §2.5.1: a field that is not active is acted on whole
    // only with « select entire contents » (0x1000).
    let steps = vec![
        rawf(sid::COPY, NAME, &[], 0x1000),
        rawf(id::PASTE, CITY, &[], 0x1000),
        step(
            id::GO_TO_FIELD,
            StepParams::GoToField {
                field: Some(field(CITY)),
                select: false,
            },
        ),
        rawp(sid::SELECT_ALL, &[], 0, 0),
        var_c(
            &h,
            "$a",
            "Get ( ActiveSelectionStart ) & \"/\" & Get ( ActiveSelectionSize )",
        ),
        rawf(sid::SET_SELECTION, CITY, &[calc(&h, "2"), calc(&h, "3")], 0),
        var_c(
            &h,
            "$b",
            "Get ( ActiveSelectionStart ) & \"/\" & Get ( ActiveSelectionSize )",
        ),
        rawf(sid::CLEAR, AGE, &[], 0x1000),
        var_c(&h, "$c", "People::Age"),
        rawp(sid::UNDO_REDO, &[], 0, 1),
        var_c(&h, "$d", "People::Age"),
        rawp(sid::UNDO_REDO, &[], 0, 2),
        var_c(&h, "$g", "People::Age"),
        // APP-04: Toggle after a redo undoes; nothing left to undo is 0.
        rawp(sid::UNDO_REDO, &[], 0, 3),
        var_c(&h, "$e", "People::Age"),
        rawp(sid::UNDO_REDO, &[], 0, 1),
        var_c(&h, "$f", "Get ( LastError )"),
        exit_c(
            &h,
            "People::City & \"|\" & $a & \"|\" & $b & \"|\" & $c & \"|\" & $d & \"|\" & $g & \"|\" & $e & \"|\" & $f",
        ),
    ];
    let (e, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "Ann|1/3|2/2||34||34|0");
    assert_eq!(e.clipboard.as_deref(), Some("Ann"));
}

/// SCR-12 annex A (D, E, L0, L) through fmstore's editsteps: Cut of the
/// selection, Undo with it, Paste at the insertion point Go to Field
/// leaves at the end.
#[test]
fn editing_steps_on_the_selection() {
    let mut h = TestHost::new(PEOPLE);
    with_fields(&mut h);
    let sel = "Get ( ActiveSelectionStart ) & \"/\" & Get ( ActiveSelectionSize )";
    let enter = step(
        id::GO_TO_FIELD,
        StepParams::GoToField {
            field: Some(field(NAME)),
            select: false,
        },
    );
    let steps = vec![
        rawf(sid::SET_SELECTION, NAME, &[calc(&h, "1"), calc(&h, "2")], 0),
        rawp(sid::CUT, &[], 0, 0),
        var_c(&h, "$a", &format!("People::Name & \"@\" & {sel}")),
        rawp(sid::UNDO_REDO, &[], 0, 1),
        var_c(&h, "$b", &format!("People::Name & \"@\" & {sel}")),
        enter,
        var_c(&h, "$c", sel),
        rawp(id::PASTE, &[], 0, 0),
        exit_c(
            &h,
            &format!("$a & \"|\" & $b & \"|\" & $c & \"|\" & People::Name & \"@\" & {sel}"),
        ),
    ];
    let (e, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "n@1/0|Ann@1/2|4/0|AnnAn@6/0");
    assert_eq!(e.clipboard.as_deref(), Some("An"));
}

/// CAL-34 §2.1 and CAL-37 through cal01 (`host_gets.rs`): no active
/// field, no selection; the screen in logical units, its scale a number;
/// the neutral defaults without a host value.
#[test]
fn host_gets_through_cal01() {
    let mut h = TestHost::new(PEOPLE);
    h.win.host.scale = Some(1.25);
    h.win.host.screen = Some((1536.0, 864.0));
    let gets = [
        "ActiveSelectionStart",
        "ActiveSelectionSize",
        "ActiveRepetitionNumber",
        "ScreenScaleFactor",
        "ScreenWidth",
        "ActiveModifierKeys",
        "WindowOrientation",
    ]
    .map(|g| format!("Get ( {g} )"))
    .join(" & \"|\" & ");
    let src = format!("{gets} & \"|\" & ( Get ( ScreenScaleFactor ) > 1.2 )");
    let exit = exit_c(&h, &src);
    let (_, o) = go(&mut h, vec![exit]);
    assert_eq!(o.result.to_text(), "||0|1.25|1536|0|-1|1");
}

/// LOC-01 §2.4.1: a typed formula is read with the active locale, the
/// system's (fr-FR) in Use System Formats state 1, the file's (en-US
/// here) in state 0.
#[test]
fn typed_formula_active_locale() {
    let mut h = TestHost::new(PEOPLE);
    let typed = |h: &TestHost, src: &str| {
        let names = text::Names {
            db: &h.db,
            scripts: &[],
        };
        names.compile_typed(src)
    };
    calc::functions::set_use_system_formats(true);
    let c = typed(&h, "Round ( 1,25 ; 1 ) + ,5").unwrap();
    let (_, o) = go(
        &mut h,
        vec![step(id::EXIT_SCRIPT, StepParams::ExitScript(Some(c)))],
    );
    assert_eq!(o.result.to_text(), "1.8");
    calc::functions::set_use_system_formats(false);
    let c = typed(&h, "Round ( 1.25 ; 1 ) + .5").unwrap();
    calc::functions::set_use_system_formats(true);
    let (_, o) = go(
        &mut h,
        vec![step(id::EXIT_SCRIPT, StepParams::ExitScript(Some(c)))],
    );
    assert_eq!(o.result.to_text(), "1.8");
}

#[test]
fn field_steps() {
    let mut h = TestHost::new(PEOPLE);
    // Set Next Serial Value on a field that is not a serial: 5.
    let serial = vec![rawf(sid::SET_NEXT_SERIAL, AGE, &[calc(&h, "100")], 0x4000)];
    let (_, o) = go(&mut h, serial);
    assert_eq!(o.last_error, 5);
    // Insert from Last Visited: the record committed last, into a field
    // on the layout (SCR-13 v1.3 V14).
    h.db.layouts[0].objects.push(fmp12::layouts::LayoutObject {
        kind: 1,
        field: Some((T as u64, CITY as u64, 1)),
        ..Default::default()
    });
    let steps = vec![
        plain(id::COMMIT),
        step(
            id::GO_TO_RECORD,
            StepParams::GoToRecord {
                dest: RecordDest::Next,
                exit_after_last: false,
                dialog: false,
            },
        ),
        rawf(sid::INSERT_FROM_LAST_VISITED, CITY, &[], 0x1000),
        exit_c(&h, "People::City"),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "Paris");
    // Insert from Index: the user picks a value of the field's index.
    let mut e = Engine::new(vec![script(
        1,
        vec![rawf(sid::INSERT_FROM_INDEX, NAME, &[], 0x1000)],
    )]);
    let mut run = e.start(&mut h, 1, None);
    let Status::Suspended(Suspend::Ui(UiRequest::Index { values })) =
        run.resume(&mut e, &mut h, Answer::Start)
    else {
        panic!("no index")
    };
    assert_eq!(values, ["Ann", "Bob", "Cid", "Dee"]);
    run.resume(&mut e, &mut h, Answer::Text("Zed".into()));
    assert_eq!(h.db.tables[0].records[1].values[&NAME], "Zed");
    // Export Field Contents: the text and the stored path.
    let mut s = rawf(sid::EXPORT_FIELD, NAME, &[], 0);
    // As FileMaker 26 writes it: only the strings are XOR 0x5A.
    let x = |s: &[u8]| s.iter().map(|b| b ^ 0x5A).collect::<Vec<u8>>();
    let path: Vec<u8> = [&[0u8, 0, 0, 1, 4][..], &x(b"file"), &[0, 7], &x(b"out.txt")].concat();
    s.raw_params.kv.insert((vec![128], 130), path);
    let mut e = Engine::new(vec![script(1, vec![s])]);
    let mut run = e.start(&mut h, 1, None);
    assert_eq!(
        run.resume(&mut e, &mut h, Answer::Start),
        Status::Suspended(Suspend::Ui(UiRequest::ExportField {
            path: Some("file:out.txt".into()),
            text: "Zed".into(),
        }))
    );
}

#[test]
fn record_steps() {
    let mut h = TestHost::new(PEOPLE);
    let steps = vec![
        rawp(sid::OPEN_RECORD, &[], 0, 0),
        set_field(NAME, "\"Xavier\""),
        plain(id::REVERT_RECORD),
        rawp(sid::COPY_RECORD, &[], 0, 0),
        exit("People::Name"),
    ];
    with_fields(&mut h);
    let (e, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "Ann");
    assert_eq!(e.clipboard.as_deref(), Some("Ann\t34\tParis"));
    let (e, _) = go(&mut h, vec![rawp(sid::COPY_ALL_RECORDS, &[], 0, 0)]);
    assert_eq!(e.clipboard.unwrap().split('\r').count(), 4);
    // Truncate Table: no table chosen is 106; a table, no dialog, empties it.
    let (_, o) = go(&mut h, vec![rawp(sid::TRUNCATE_TABLE, &[], 0x80, 0)]);
    assert_eq!((o.last_error, h.db.tables[0].records.len()), (106, 4));
    let mut tt = rawp(sid::TRUNCATE_TABLE, &[], 0x80, 1);
    tt.raw[6..10].copy_from_slice(&[3, 2, 0x80, (T - 128) as u8]);
    let (_, o) = go(&mut h, vec![tt]);
    assert_eq!((o.last_error, h.db.tables[0].records.len()), (0, 0));
    assert!(h.win.found.is_empty());
}

#[test]
fn found_set_steps() {
    let mut h = TestHost::new(PEOPLE);
    with_fields(&mut h);
    // Find Matching Records on Age (27): Bob and Dee; constrain by City.
    let steps = vec![
        step(
            id::GO_TO_RECORD,
            StepParams::GoToRecord {
                dest: RecordDest::Next,
                exit_after_last: false,
                dialog: false,
            },
        ),
        rawf(sid::FIND_MATCHING, AGE, &[], 0),
        var_c(&h, "$a", "Get ( FoundCount )"),
        step(
            id::ENTER_FIND_MODE,
            StepParams::Find {
                restore: false,
                requests: Vec::new(),
                pause: false,
            },
        ),
        set_field(CITY, "\"Paris\""),
        rawp(sid::CONSTRAIN, &[], 0, 0),
        var_c(&h, "$b", "Get ( FoundCount ) & People::Name"),
        rawp(sid::MODIFY_LAST_FIND, &[], 0, 0),
        var_c(&h, "$c", "Get ( WindowMode )"),
        step(id::ENTER_BROWSE_MODE, StepParams::Mode { pause: false }),
        rawp(sid::QUICK_FIND, &[calc(&h, "\"oslo\"")], 0x4000, 0),
        var_c(&h, "$d", "Get ( FoundCount ) & People::Name"),
        rawp(sid::QUICK_FIND, &[calc(&h, "\"zzz\"")], 0x4000, 0),
        exit_c(
            &h,
            "$a & \"|\" & $b & \"|\" & $c & \"|\" & $d & \"|\" & Get ( LastError ) & Get ( FoundCount )",
        ),
    ];
    let (_, o) = go(&mut h, steps);
    // FND-07 §2.4: 401 keeps the found set (Bob).
    assert_eq!(o.result.to_text(), "2|1Dee|1|1Bob|4011");
    // Quick Find skips a field whose "Include field for Quick Find" is off.
    for o in h.db.layouts.iter_mut().flat_map(|l| &mut l.objects) {
        if o.field.is_some_and(|f| f.1 == CITY as u64) {
            o.field_flags |= fmp12::layouts::field_flags::NO_QUICK_FIND;
        }
    }
    let quick = rawp(sid::QUICK_FIND, &[calc(&h, "\"oslo\"")], 0x4000, 0);
    let (_, o) = go(&mut h, vec![quick]);
    assert_eq!(o.last_error, 401);
    // Find Matching Records with no field and no active field: 401.
    h.win.field = None;
    let (_, o) = go(&mut h, vec![rawp(sid::FIND_MATCHING, &[], 0, 0)]);
    assert_eq!(o.last_error, 401);
}

#[test]
fn constrain_with_omit_only() {
    let mut h = TestHost::new(PEOPLE);
    let steps = vec![
        step(
            id::PERFORM_FIND,
            StepParams::Find {
                restore: true,
                requests: vec![FindRequest {
                    omit: false,
                    criteria: vec![(field(CITY), "Paris".into())],
                }],
                pause: false,
            },
        ),
        step(
            id::ENTER_FIND_MODE,
            StepParams::Find {
                restore: false,
                requests: Vec::new(),
                pause: false,
            },
        ),
        set_field(AGE, "\"27\""),
        plain(id::OMIT_RECORD),
        rawp(sid::CONSTRAIN, &[], 0, 0),
        exit_c(&h, "Get ( FoundCount ) & People::Name"),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "1Ann");
}

#[test]
fn window_steps() {
    let mut h = TestHost::new(PEOPLE);
    h.win.name = "People".into();
    let geo = |h: &TestHost, v: [&str; 4]| -> Vec<Calc> {
        std::iter::once(calc(h, "\"W2\""))
            .chain(v.iter().map(|s| calc(h, s)))
            .collect()
    };
    let steps = vec![
        rawp(
            sid::NEW_WINDOW,
            &geo(&h, ["300", "400", "30", "40"]),
            0x4002,
            1,
        ),
        var_c(
            &h,
            "$a",
            "Get ( WindowName ) & Get ( WindowWidth ) & Get ( WindowHeight )",
        ),
        rawp(sid::SELECT_WINDOW, &[calc(&h, "\"People\"")], 0x4002, 1),
        var_c(&h, "$b", "Get ( WindowName )"),
        rawp(sid::SELECT_WINDOW, &[calc(&h, "\"Nope\"")], 0x4002, 1),
        var_c(&h, "$c", "Get ( LastError )"),
        rawp(sid::CLOSE_WINDOW, &[calc(&h, "\"W2\"")], 0x4002, 1),
        rawp(
            sid::MOVE_RESIZE_WINDOW,
            &[calc(&h, "\"\""), calc(&h, "500")],
            0x4002,
            0,
        ),
        rawp(sid::VIEW_AS, &[], 2, 3),
        rawp(sid::SET_ZOOM_LEVEL, &[], 2, 5),
        rawp(sid::SET_ZOOM_LEVEL, &[], 2, 9),
        rawp(sid::SHOW_HIDE_TOOLBARS, &[], 2, 2),
        rawp(
            sid::SET_WINDOW_TITLE,
            &[calc(&h, "\"\""), calc(&h, "\"T9\"")],
            0x4002,
            0,
        ),
        exit_c(
            &h,
            "$a & \"|\" & $b & \"|\" & $c & \"|\" & Get ( WindowHeight ) & \"|\" & Get ( LayoutViewState ) & \"|\" & Get ( WindowZoomLevel ) & \"|\" & Get ( StatusAreaState ) & \"|\" & Get ( WindowName )",
        ),
    ];
    let (e, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "W2400300|People|112|500|2|200|0|T9");
    assert!(e.windows.is_empty());
    // Adjust Window is the app's: maximize.
    let mut e = Engine::new(vec![script(1, vec![rawp(sid::ADJUST_WINDOW, &[], 2, 2)])]);
    let mut run = e.start(&mut h, 1, None);
    assert_eq!(
        run.resume(&mut e, &mut h, Answer::Start),
        Status::Suspended(Suspend::Ui(UiRequest::Adjust(Adjust::Maximize)))
    );
    // Resize to Fit: the window's content takes the layout's size.
    h.db.layouts[0].width = 600.0;
    h.db.layouts[0].parts = vec![
        fmp12::layouts::Part {
            kind: fmp12::layouts::part::BODY,
            top: 0.0,
            height: 200.0,
            ..Default::default()
        },
        fmp12::layouts::Part {
            kind: fmp12::layouts::part::FOOTER,
            top: 200.0,
            height: 50.0,
            ..Default::default()
        },
    ];
    let mut e = Engine::new(vec![script(1, vec![rawp(sid::ADJUST_WINDOW, &[], 2, 1)])]);
    let mut run = e.start(&mut h, 1, None);
    assert_eq!(
        run.resume(&mut e, &mut h, Answer::Start),
        Status::Suspended(Suspend::Ui(UiRequest::Adjust(Adjust::ResizeToFit)))
    );
    assert_eq!((h.win.width, h.win.height), (600.0, 250.0));
    // Closing the last window closes the file and stops the script.
    let (_, o) = go(
        &mut h,
        vec![rawp(sid::CLOSE_WINDOW, &[], 2, 0), var("$x", "1")],
    );
    assert!(o.halted);
}

#[test]
fn file_and_misc_steps() {
    let mut h = TestHost::new(PEOPLE);
    let ui = |h: &mut TestHost, s: Step| {
        let mut e = Engine::new(vec![script(1, vec![s])]);
        let mut run = e.start(h, 1, None);
        match run.resume(&mut e, h, Answer::Start) {
            Status::Suspended(Suspend::Ui(r)) => Some(r),
            _ => None,
        }
    };
    let url = rawp(
        sid::OPEN_URL,
        &[calc(&h, "\"https://example.com\"")],
        0x4080,
        0,
    );
    assert_eq!(
        ui(&mut h, url),
        Some(UiRequest::OpenUrl {
            url: "https://example.com".into(),
            dialog: false,
        })
    );
    // Send Mail: To [128], CC [129], subject [131], message [132].
    let mut cs = vec![
        calc(&h, "\"a@b.c\""),
        calc(&h, "\"c@d.e\""),
        calc(&h, "\"\""),
    ];
    cs.push(calc(&h, "\"Hi there\""));
    cs.push(calc(&h, "\"Body\""));
    let mail = rawp(sid::SEND_MAIL, &cs, 0x4080, 0);
    assert_eq!(
        ui(&mut h, mail),
        Some(UiRequest::OpenUrl {
            url: "mailto:a@b.c?cc=c%40d.e&subject=Hi%20there&body=Body".replace("c%40d.e", "c@d.e"),
            dialog: false,
        })
    );
    assert_eq!(
        ui(&mut h, rawp(sid::NEW_FILE, &[], 0, 0)),
        Some(UiRequest::NewFile)
    );
    // Get Folder Path: the answer goes into the variable.
    let mut gf = rawp(sid::GET_FOLDER_PATH, &[], 0x4104, 0);
    let name: Vec<u8> = b"$folder".iter().map(|b| b ^ 0x5A).collect();
    gf.raw_params.kv.insert((vec![128], 1), name);
    let mut e = Engine::new(vec![script(1, vec![gf, exit("$folder")])]);
    let mut run = e.start(&mut h, 1, None);
    run.resume(&mut e, &mut h, Answer::Start);
    let Status::Finished(o) = run.resume(&mut e, &mut h, Answer::Text("/C:/x/".into())) else {
        panic!()
    };
    assert_eq!(o.result.to_text(), "/C:/x/");
    // Stubs and refused steps return FileMaker's desktop errors.
    for (id, code) in [
        (sid::SPEAK, 3),
        (sid::DIAL_PHONE, 3),
        (sid::EXECUTE_SQL, 5),
        (sid::RECOVER_FILE, 3),
        (sid::SET_ALLOWED_ORIENTATIONS, 4),
        (164, 3), // Perform Script on Server
        (212, 5), // Configure AI Account, no parameters
    ] {
        let (_, o) = go(&mut h, vec![rawp(id, &[], 0x80, 0)]);
        assert_eq!(o.last_error, code, "step {id}");
    }
    let (_, o) = go(&mut h, vec![rawp(sid::SET_MULTI_USER, &[], 2, 3)]);
    assert_eq!(o.last_error, 0);
}

/// The debugger: stop at the first step, step over a sub-script, step
/// into one, step out, run to a breakpoint, halt.
#[test]
fn debugger_stepping() {
    let mut h = TestHost::new(PEOPLE);
    let main = vec![
        var("$a", "1"),
        perform(2, None),
        var("$b", "2"),
        perform(2, None),
        var("$c", "3"),
    ];
    let sub = vec![var("$s", "1"), var("$t", "2")];
    let mut e = Engine::new(vec![script(1, main), script(2, sub)]);
    let mut run = e.start(&mut h, 1, None);
    run.set_debug(true);
    let go = |run: &mut Run, e: &mut Engine, h: &mut TestHost, s: Stepping| {
        run.set_stepping(s);
        let st = run.resume(e, h, Answer::Continue);
        (st, run.current())
    };
    assert_eq!(
        run.resume(&mut e, &mut h, Answer::Start),
        Status::Suspended(Suspend::Breakpoint)
    );
    assert_eq!(run.current(), Some((1, 0)));
    // Step: $a, then over Perform Script.
    assert_eq!(go(&mut run, &mut e, &mut h, Stepping::Over).1, Some((1, 1)));
    assert_eq!(go(&mut run, &mut e, &mut h, Stepping::Over).1, Some((1, 2)));
    assert_eq!(run.locals()[0].0, "$a");
    // Into the second call, then out of it.
    assert_eq!(go(&mut run, &mut e, &mut h, Stepping::Over).1, Some((1, 3)));
    assert_eq!(go(&mut run, &mut e, &mut h, Stepping::Into).1, Some((2, 0)));
    assert_eq!(run.stack().len(), 2);
    assert_eq!(go(&mut run, &mut e, &mut h, Stepping::Out).1, Some((1, 4)));
    // A breakpoint, then halt there.
    let mut run = e.start(&mut h, 1, None);
    run.set_debug(true);
    run.breakpoints.insert((2, 1));
    run.resume(&mut e, &mut h, Answer::Start);
    assert_eq!(go(&mut run, &mut e, &mut h, Stepping::Run).1, Some((2, 1)));
    let Status::Finished(o) = run.resume(&mut e, &mut h, Answer::Cancel) else {
        panic!()
    };
    assert!(o.halted);
    // Debugger off: breakpoints are ignored.
    let mut run = e.start(&mut h, 1, None);
    run.breakpoints.insert((1, 2));
    assert!(matches!(
        run.resume(&mut e, &mut h, Answer::Start),
        Status::Finished(_)
    ));
}

#[test]
fn transactions() {
    let mut h = TestHost::new(PEOPLE);
    let open = || rawp(sid::OPEN_TRANSACTION, &[], 0, 0);
    let commit = || rawp(sid::COMMIT_TRANSACTION, &[], 0, 0);
    let steps = vec![
        open(),
        set_field(NAME, "\"Xavier\""),
        plain(id::NEW_RECORD),
        // Not reverted: the condition (option 0x100) is false.
        rawp(sid::REVERT_TRANSACTION, &[calc(&h, "0")], 0x100, 0),
        var_c(&h, "$open", "Get(TransactionOpenState)"),
        // Reverted: a condition without option 0x100 does not count
        // (FileMaker 26 shows none), nor an error code without 0x200.
        rawp(
            sid::REVERT_TRANSACTION,
            &[calc(&h, "0"), calc(&h, "5003")],
            0,
            0,
        ),
        // Skipped: Revert goes on after Commit Transaction.
        var_c(&h, "$skipped", "1"),
        commit(),
        var_c(
            &h,
            "$a",
            "People::Name & Get(FoundCount) & $open & Get(TransactionOpenState) & $skipped",
        ),
        open(),
        set_field(NAME, "\"Yves\""),
        commit(),
        // No transaction open: nothing, 3.
        rawp(sid::REVERT_TRANSACTION, &[], 0, 0),
        var_c(&h, "$b", "Get(LastError)"),
        open(),
        set_field(NAME, "\"Zoe\""),
        rawp(
            sid::REVERT_TRANSACTION,
            &[calc(&h, "1"), calc(&h, "5001"), calc(&h, "\"Nope\"")],
            0x300,
            0,
        ),
        commit(),
        exit_c(
            &h,
            "$a & People::Name & $b & Get(LastError) & Get(LastErrorDetail)",
        ),
    ];
    let (_, o) = go(&mut h, steps);
    // The new record reverted, the last one is current (FileMaker 26).
    // Revert outside a block: 3 (REC-07 v1.3 §2.8); the detail is
    // script ¶ step ¶ line ¶ message (§2.9).
    assert_eq!(
        o.result.to_text(),
        "Dee410Yves35001S1\rRevert Transaction\r18\rNope"
    );
    assert_eq!(h.db.tables[0].records.len(), 4);
    // Halt Script reverts.
    let steps = vec![
        open(),
        set_field(NAME, "\"Xavier\""),
        plain(id::HALT_SCRIPT),
    ];
    go(&mut h, steps);
    assert_eq!(h.db.tables[0].records[0].values[&NAME], "Ann");
    assert_eq!(h.db.tables[0].records[3].values[&NAME], "Yves");
}

/// Get ( RecordModificationCount ) counts commits that changed the
/// record; a new record's first commit leaves it at 0.
#[test]
fn record_modification_count() {
    let mut h = TestHost::new(PEOPLE);
    let count = "Get(RecordModificationCount)";
    let steps = vec![
        set_field(NAME, "\"x\""),
        plain(id::COMMIT),
        var_c(&h, "$a", count),
        set_field(NAME, "\"y\""),
        var_c(&h, "$b", count),
        plain(id::COMMIT),
        // Nothing changed: not counted.
        plain(id::COMMIT),
        var_c(&h, "$c", count),
        plain(id::NEW_RECORD),
        set_field(NAME, "\"n\""),
        plain(id::COMMIT),
        exit_c(&h, &format!("$a & $b & $c & {count}")),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "1120");
}

/// A validation error reverts the transaction unless Set Revert
/// Transaction on Error is off.
#[test]
fn transaction_revert_on_error() {
    let mut h = TestHost::new(PEOPLE);
    for f in h.db.tables[0].fields.iter_mut().filter(|f| f.id == NAME) {
        f.def.options.resize(26, 0);
        f.def.options[15] |= 1 << 3;
    }
    let on = 0x2_0000;
    let body = |h: &TestHost, revert: u32| {
        vec![
            rawp(sid::REVERT_ON_ERROR, &[], revert, 0),
            var_c(h, "$state", "Get(RevertTransactionOnErrorState)"),
            rawp(sid::OPEN_TRANSACTION, &[], 0, 0),
            set_field(NAME, "\"Xavier\""),
            plain(id::NEW_RECORD),
            // Name empty: 509.
            plain(id::COMMIT),
            set_field(NAME, "\"Zed\""),
            rawp(sid::COMMIT_TRANSACTION, &[], 0, 0),
            exit_c(
                h,
                "$state & Get(LastError) & Get(FoundCount) & \"|\" & Get(LastErrorDetail)",
            ),
        ]
    };
    let (_, o) = {
        let s = body(&h, on);
        go(&mut h, s)
    };
    // Reverted on the error: on after Commit Transaction. The detail is
    // the failing step (FileMaker: script, step, line).
    let r = o.result.to_text();
    let (codes, detail) = r.split_once('|').unwrap();
    assert_eq!(codes, "15094");
    // (`go` puts Set Error Capture first.)
    assert_eq!(detail, "S1\rCommit Records/Requests\r7");
    assert_eq!(h.db.tables[0].records.len(), 4);
    assert_eq!(h.db.tables[0].records[0].values[&NAME], "Ann");
    let (_, o) = {
        let s = body(&h, 0);
        go(&mut h, s)
    };
    assert_eq!(o.result.to_text(), "005|");
    assert_eq!(h.db.tables[0].records.len(), 5);
    // The last record was current after the revert of a new one.
    assert_eq!(h.db.tables[0].records[3].values[&NAME], "Xavier");
}

/// Open Transaction [Skip auto-enter options (`0x1000`); Skip data entry
/// validation (`0x100`)], as FileMaker 26 writes them: a new record gets
/// no serial and commits with an empty Name that must not be empty.
#[test]
fn transaction_skips_auto_enter_and_validation() {
    let setup = |bit: (u32, usize, u8)| {
        let mut h = TestHost::new(PEOPLE);
        for f in h.db.tables[0].fields.iter_mut().filter(|f| f.id == bit.0) {
            f.def.options.resize(26, 0);
            f.def.options[bit.1] |= bit.2;
            // A serial field has a next value (REC-06 §2.2, `0C`).
            f.def.serial_next = "1".into();
        }
        h
    };
    let body = |h: &TestHost, o: u32| {
        vec![
            rawp(sid::OPEN_TRANSACTION, &[], o, 0),
            plain(id::NEW_RECORD),
            var_c(h, "$age", "People::Age"),
            rawp(sid::COMMIT_TRANSACTION, &[], 0, 0),
            exit_c(h, "Get(LastError) & \"|\" & $age"),
        ]
    };
    let run = |h: &mut TestHost, o: u32| {
        let s = body(h, o);
        go(h, s).1.result.to_text()
    };
    // Age a serial number on creation (W5 `0002`).
    let mut h = setup((AGE, 11, 1 << 1));
    assert_ne!(run(&mut h, 0), "0|");
    assert_eq!(run(&mut h, 0x1000), "0|");
    // Name not empty: validation fails, unless skipped.
    let mut h = setup((NAME, 15, 1 << 3));
    assert_ne!(run(&mut h, 0), "0|");
    assert_eq!(h.db.tables[0].records.len(), 4);
    assert_eq!(run(&mut h, 0x100), "0|");
    assert_eq!(h.db.tables[0].records.len(), 5);
}

/// SCR-20 §2.1, SCR-12 §2.6: the Open Menu Item and Spelling steps open
/// the app's dialog of the same name (the Script Workspace stops the
/// script); the design dialogs need full access (9); Open Help and Open
/// Sharing, which BaseCraft lacks, return 3.
#[test]
fn dialog_steps() {
    let mut h = TestHost::new(PEOPLE);
    let first = |h: &mut TestHost, s: Step| {
        let mut e = Engine::new(vec![script(1, vec![s])]);
        let mut run = e.start(h, 1, None);
        run.resume(&mut e, h, Answer::Start)
    };
    let dialog = |d| Status::Suspended(Suspend::Ui(UiRequest::Dialog(d)));
    let st = first(&mut h, rawp(sid::OPEN_SCRIPT_WORKSPACE, &[], 0, 0));
    assert_eq!(st, dialog(AppDialog::ScriptWorkspace));
    let (_, o) = go(
        &mut h,
        vec![rawp(sid::OPEN_SCRIPT_WORKSPACE, &[], 0, 0), var("$x", "1")],
    );
    assert!(o.halted);
    let err = |h: &mut TestHost, id: u16| {
        let steps = vec![rawp(id, &[], 0, 0), exit_c(h, "Get ( LastError )")];
        go(h, steps).1.result.to_text()
    };
    for (id, d) in [
        (sid::OPEN_SETTINGS, AppDialog::Preferences),
        (sid::OPEN_FIND_REPLACE, AppDialog::FindReplace),
        (sid::OPEN_EDIT_SAVED_FINDS, AppDialog::EditSavedFinds),
        // SCR-20 §2.1 (M01: 38).
        (38, AppDialog::ManageDatabase),
        (112, AppDialog::ManageValueLists),
        (114, AppDialog::FileOptions),
        (140, AppDialog::ManageDataSources),
        (151, AppDialog::ManageLayouts),
        (156, AppDialog::ManageContainers),
        (165, AppDialog::ManageThemes),
        (183, AppDialog::Favorites),
        // M03: 184, Open Starter Solution.
        (184, AppDialog::StarterSolution),
        // SCR-12 §2.1.
        (106, AppDialog::CorrectWord),
        (107, AppDialog::SpellingOptions),
        (108, AppDialog::SelectDictionaries),
        (109, AppDialog::UserDictionary),
        (19, AppDialog::CheckRecord),
        (20, AppDialog::CheckFoundSet),
    ] {
        assert_eq!(first(&mut h, rawp(id, &[], 0, 0)), dialog(d), "{id}");
        assert_eq!(err(&mut h, id), "0", "{id}");
    }
    // Open Sharing: no dialog in BaseCraft.
    assert_eq!(err(&mut h, 113), "3");
    // [Read-Only Access] has no full access.
    let f = fmp12::File::from_bytes(include_bytes!("../../../fmp12/assets/blank.fmp12").to_vec())
        .unwrap();
    let sec = fmp12::security::Security::load(&f).unwrap();
    let admin = sec.login("Admin", "").unwrap();
    let mut new = sec.clone();
    new.add_account(fmp12::security::Account::new("ro", "test123", 3));
    let f = fmp12::File::from_bytes(fmp12::security::save(&f, &admin, &new).unwrap()).unwrap();
    h.db = Database::load_as(&f, "ro", "test123").unwrap();
    assert!(!h.db.full_access());
    h.win = Window::new(&h.db, h.db.layouts.first().map_or(0, |l| l.id));
    for id in [
        38,
        112,
        113,
        114,
        140,
        151,
        156,
        165,
        sid::OPEN_SCRIPT_WORKSPACE,
    ] {
        assert_eq!(err(&mut h, id), "9", "{id}");
    }
    // The Spelling and Launch Center steps ask for no privilege.
    assert_eq!(err(&mut h, 108), "0");
    assert_eq!(err(&mut h, 183), "0");
    // Open Help has no privilege rule: 3.
    assert_eq!(err(&mut h, 32), "3");
    assert_eq!(err(&mut h, sid::OPEN_SETTINGS), "0");
}

/// GetLayoutObjectAttribute for named objects of the current layout
/// (Claris help): type, bounds, source, content, focus, nesting.
#[test]
fn layout_object_attributes() {
    let mut h = TestHost::new(PEOPLE);
    with_fields(&mut h);
    let objects = &mut h.db.layouts[0].objects;
    objects[0].bounds = fmp12::layouts::Bounds {
        top: 10.0,
        left: 20.0,
        bottom: 30.0,
        right: 120.0,
    };
    objects[0].parent = Some(9);
    objects.push(fmp12::layouts::LayoutObject {
        id: 9,
        kind: 8,
        name: "box".into(),
        bounds: fmp12::layouts::Bounds {
            top: 100.0,
            left: 50.0,
            bottom: 200.0,
            right: 300.0,
        },
        ..Default::default()
    });
    h.win.left = 5.0;
    h.win.top = 7.0;
    let a = |h: &mut TestHost, name: &str, at: &str| {
        let c = calc(
            h,
            &format!("GetLayoutObjectAttribute ( \"{name}\" ; \"{at}\" )"),
        );
        Engine::new(Vec::new()).evaluate(h, &c).unwrap().to_text()
    };
    assert_eq!(a(&mut h, "Name", "objectType"), "field");
    assert_eq!(a(&mut h, "box", "objectType"), "group");
    // The window's origin, plus the group's, plus the field's.
    assert_eq!(a(&mut h, "Name", "bounds"), "75 117 175 137 0");
    assert_eq!(a(&mut h, "Name", "width"), "100");
    assert_eq!(a(&mut h, "Name", "source"), "People::Name");
    let first = h.db.tables[0].records[h.win.found[0]].values[&NAME].clone();
    assert_eq!(a(&mut h, "Name", "content"), first);
    assert_eq!(a(&mut h, "Name", "enclosingObject"), "box");
    assert_eq!(a(&mut h, "box", "containedObjects"), "Name");
    assert_eq!(a(&mut h, "Name", "hasFocus"), "0");
    h.win.field = Some(FieldRef {
        to: T,
        field: NAME,
        repetition: 1,
    });
    assert_eq!(a(&mut h, "Name", "hasFocus"), "1");
    assert_eq!(a(&mut h, "box", "containsFocus"), "1");
    assert_eq!(a(&mut h, "Age", "isObjectHidden"), "0");
    assert_eq!(a(&mut h, "nope", "content"), "");
    // LAY-06 v1.7 (V25): style entry 613 = 2700 gives 270 degrees, also
    // the fifth value of `bounds` (the stored, rotated rectangle).
    let style = fmstore::themes::ObjectStyle::default_for(70)
        .encode()
        .encode();
    h.db.layouts[0].objects[1].style_raw = fmstore::themes::with_rotation(&style, 2700);
    assert_eq!(a(&mut h, "Age", "rotation"), "270");
    assert!(a(&mut h, "Age", "bounds").ends_with(" 270"));
    assert_eq!(a(&mut h, "Name", "rotation"), "0");
}

/// Get ( RecordOpenState ) and Get ( RecordOpenCount ): a record a
/// script changes or creates, and the app's open record handed to a
/// script (an OnRecordCommit script runs while it is open).
#[test]
fn record_open_state() {
    let mut h = TestHost::new(PEOPLE);
    let flags = "Get ( RecordOpenState ) & Get ( RecordOpenCount )";
    let steps = vec![
        var_c(&h, "$a", flags),
        set_field(NAME, "\"Zoe\""),
        var_c(&h, "$b", flags),
        plain(id::COMMIT),
        var_c(&h, "$c", flags),
        plain(id::NEW_RECORD),
        exit_c(&h, &format!("$a & $b & $c & {flags}")),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "00210011");
    // The app's modified record, then a new one, then none.
    let mut e = Engine::new(Vec::new());
    let c = calc(&h, flags);
    for (open, want) in [(2, "21"), (1, "11"), (0, "00")] {
        h.win.host.record_open = open;
        let st = step(id::EXIT_SCRIPT, StepParams::ExitScript(Some(c.clone())));
        assert_eq!(e.run_step(&mut h, &st).result.to_text(), want);
    }
}

/// Set Web Viewer, Perform JavaScript in Web Viewer and Flush Web Viewer
/// Cookies hand the web viewer's name and the action to the host.
#[test]
fn web_viewer_steps_reach_the_host() {
    struct Web(TestHost, Vec<(String, WebAction)>);
    impl Host for Web {
        fn db(&mut self) -> &mut Database {
            &mut self.0.db
        }
        fn window(&mut self) -> &mut Window {
            &mut self.0.win
        }
        fn web_viewer(&mut self, name: &str, action: WebAction) -> u32 {
            self.1.push((name.into(), action));
            0
        }
    }
    let mut h = Web(TestHost::new(PEOPLE), Vec::new());
    let l = h.0.win.layout;
    if let Some(l) = h.0.db.layouts.iter_mut().find(|x| x.id == l) {
        l.objects.push(fmp12::layouts::LayoutObject {
            id: 77,
            name: "Web".into(),
            ..Default::default()
        });
    }
    let c = |s: &str| calc(&h.0, s);
    let name = c("\"Web\"");
    let steps = vec![
        rawp(
            sid::SET_WEB_VIEWER,
            &[name.clone(), c("\"about:blank\"")],
            0x80,
            5,
        ),
        rawp(sid::SET_WEB_VIEWER, std::slice::from_ref(&name), 0x80, 2),
        js_step(&[name.clone(), c("\"show\"")], &[c("1 + 1"), c("\"x\"")]),
        rawp(sid::FLUSH_WEB_COOKIES, &[], 0, 0),
        rawp(sid::PERFORM_JAVASCRIPT, &[c("\"nope\""), c("\"f\"")], 0, 0),
    ];
    let mut e = Engine::new(vec![script(1, steps)]);
    let o = e.perform(&mut h, 1, None);
    assert_eq!(o.last_error, error::OBJECT_MISSING);
    let js = WebAction::Js {
        function: "show".into(),
        parameters: vec!["2".into(), "x".into()],
    };
    assert_eq!(
        h.1,
        vec![
            ("Web".into(), WebAction::Go("about:blank".into())),
            ("Web".into(), WebAction::Reload),
            ("Web".into(), js),
            (String::new(), WebAction::FlushCookies),
        ]
    );
}

/// SCR-16 v1.2 §2.4 (W17): New Window keeps the style value of part
/// `0000` key `03` and the window it opened from; `Get ( WindowStyle )`
/// gives 0–3.
#[test]
fn new_window_styles() {
    use fmstore::windows::DEFAULTS;
    for (k, v) in DEFAULTS.iter().enumerate() {
        let mut h = TestHost::new(PEOPLE);
        h.win.name = "People".into();
        let mut nw = rawp(sid::NEW_WINDOW, &[calc(&h, "\"W\"")], 0x4002, 1);
        nw.raw_params.put(&[128], 3, v.to_be_bytes().to_vec());
        let steps = vec![nw, exit_c(&h, "Get ( WindowStyle )")];
        let (e, o) = go(&mut h, steps);
        assert_eq!(o.result.to_text(), k.to_string());
        assert_eq!(h.win.style, *v);
        assert_eq!(h.win.parent, Some(e.windows[0].id));
        assert_eq!(h.win.modal(), k >= 2);
    }
    // The first window, and a step without a value: Document.
    let mut h = TestHost::new(PEOPLE);
    let steps = vec![exit_c(&h, "Get ( WindowStyle )")];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "0");
    let steps = vec![
        rawp(sid::NEW_WINDOW, &[], 2, 1),
        exit_c(&h, "Get ( WindowStyle )"),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "0");
}

/// PRN-02 v1.4 §2.1a: Save Records as PDF hands bytes 22–23 (the source
/// and appearance, 1–6) to the app with its request.
#[test]
fn save_as_pdf_passes_its_source() {
    let mut h = TestHost::new(PEOPLE);
    for v in [1, 2, 4, 6] {
        let mut e = Engine::new(vec![script(1, vec![rawp(sid::SAVE_AS_PDF, &[], 0x80, v)])]);
        let mut run = e.start(&mut h, 1, None);
        assert_eq!(
            run.resume(&mut e, &mut h, Answer::Start),
            Status::Suspended(Suspend::Ui(UiRequest::SavePdf {
                path: None,
                dialog: false,
                append: false,
                source: v,
                first_page: 1,
                pages: None,
            }))
        );
    }
}

/// PRN-02 v1.5 §2.1b (F25, F26): Save Records as PDF evaluates
/// *NumberFrom* (part `0004`) and, with part `0001` key `03` = `00`, the
/// *From* / *To* range (parts `0005`, `0006`) for the app.
#[test]
fn save_as_pdf_passes_its_page_numbering() {
    let mut h = TestHost::new(PEOPLE);
    let run = |h: &mut TestHost, s: Step| {
        let mut e = Engine::new(vec![script(1, vec![s])]);
        let mut run = e.start(h, 1, None);
        match run.resume(&mut e, h, Answer::Start) {
            Status::Suspended(Suspend::Ui(UiRequest::SavePdf {
                first_page, pages, ..
            })) => (first_page, pages),
            o => panic!("{o:?}"),
        }
    };
    // F25: 7; a formula; absent.
    let mut s = rawp(sid::SAVE_AS_PDF, &[], 0x40A0, 1);
    s.raw_params.set_calc(4, Some(&calc(&h, "7")));
    set_byte(&mut s, 1, 1);
    assert_eq!(run(&mut h, s), (7, None));
    let mut s = rawp(sid::SAVE_AS_PDF, &[], 0x40A0, 1);
    s.raw_params
        .set_calc(4, Some(&calc(&h, "Get ( FoundCount ) + 2")));
    let n = h.db.tables[0].records.len();
    assert_eq!(run(&mut h, s), (n + 2, None));
    assert_eq!(run(&mut h, rawp(sid::SAVE_AS_PDF, &[], 0xA0, 1)), (1, None));
    // F26: 9, pages 2 to 3.
    let mut s = rawp(sid::SAVE_AS_PDF, &[], 0x40A0, 1);
    for (i, v) in [(4, "9"), (5, "2"), (6, "3")] {
        s.raw_params.set_calc(i, Some(&calc(&h, v)));
    }
    set_byte(&mut s, 1, 0);
    assert_eq!(run(&mut h, s), (9, Some((2, 3))));
}

/// PRN-02 v1.5 §2.1b (F27–F29): Print reads the `Comm` block of value
/// `88`: the offset + 1 numbers the first page; *From* / *To* unless all
/// pages. No options: page 1, all pages. Nothing is printed here.
#[test]
fn print_passes_its_stored_page_numbering() {
    use fmstore::scripts::{PRINT_JOB, PrintJob, encode_print_blocks};
    let mut h = TestHost::new(PEOPLE);
    let run = |h: &mut TestHost, comm: Option<&[u8]>| {
        let mut s = rawp(sid::PRINT, &[], 0x8080, 1);
        if let Some(c) = comm {
            let v = encode_print_blocks(&[(PrintJob::TAG, c.to_vec())]);
            s.raw_params.kv.insert((vec![], u32::from(PRINT_JOB)), v);
        }
        let mut e = Engine::new(vec![script(1, vec![s])]);
        let mut run = e.start(h, 1, None);
        run.resume(&mut e, h, Answer::Start)
    };
    let print = |first_page, pages| {
        Status::Suspended(Suspend::Ui(UiRequest::Print {
            dialog: false,
            first_page,
            pages,
            setup: None,
        }))
    };
    assert_eq!(run(&mut h, None), print(1, None));
    let f28 = [0, 6, 0, 1, 0x7F, 0xFF, 0, 1, 1, 0, 0];
    assert_eq!(run(&mut h, Some(&f28)), print(7, None));
    let f29 = [0, 8, 0, 2, 0, 3, 0, 1, 0, 0, 0];
    assert_eq!(run(&mut h, Some(&f29)), print(9, Some((2, 3))));
}

/// Print Setup (42) asks for BaseCraft's own dialog unless « Sans boîte
/// de dialogue » (`0x80`) is set.
#[test]
fn print_setup_asks_for_its_dialog() {
    let mut h = TestHost::new(PEOPLE);
    for (options, dialog) in [(0, true), (0x80, false)] {
        let mut e = Engine::new(vec![script(
            1,
            vec![rawp(sid::PRINT_SETUP, &[], options, 0)],
        )]);
        let mut run = e.start(&mut h, 1, None);
        assert_eq!(
            run.resume(&mut e, &mut h, Answer::Start),
            Status::Suspended(Suspend::Ui(UiRequest::PrintSetup {
                dialog,
                setup: None
            }))
        );
    }
}

/// The first status of a run of `s` alone.
fn first_status(h: &mut TestHost, s: Step) -> Status {
    let mut e = Engine::new(vec![script(1, vec![s])]);
    let mut run = e.start(h, 1, None);
    run.resume(&mut e, h, Answer::Start)
}

/// SCR-12 §2.6–2.7, LOC-03: Check Selection opens the spelling dialog on
/// the selection; `0x1000` (select entire contents) on the whole field; a
/// field named that is not active goes active with its insertion point at
/// the end (§2.5.1), so with the option off there is nothing to check.
#[test]
fn check_selection_steps() {
    let mut h = TestHost::new(PEOPLE);
    with_fields(&mut h);
    let table = h.db.table_of(T).unwrap().id;
    let want = |start, len| {
        Status::Suspended(Suspend::Ui(UiRequest::Dialog(AppDialog::CheckSelection {
            table,
            record: 0,
            field: NAME,
            start,
            len,
        })))
    };
    // [Select; People::Name]: all of « Ann ».
    let whole = rawf(sid::CHECK_SELECTION, NAME, &[], 0x1000);
    assert_eq!(first_status(&mut h, whole), want(0, 3));
    // [People::Name], not active: active, insertion point at 4, nothing.
    h.win.field = None;
    let named = rawf(sid::CHECK_SELECTION, NAME, &[], 0);
    let (_, o) = go(&mut h, vec![named]);
    assert_eq!(o.last_error, 0);
    assert_eq!((h.win.field, h.win.selection), (Some(field(NAME)), (3, 0)));
    // Set Selection 2–3, then Check Selection with no field: « nn ».
    let set = rawf(sid::SET_SELECTION, NAME, &[calc(&h, "2"), calc(&h, "3")], 0);
    let mut e = Engine::new(vec![script(
        1,
        vec![set, rawp(sid::CHECK_SELECTION, &[], 0, 0)],
    )]);
    let mut run = e.start(&mut h, 1, None);
    assert_eq!(run.resume(&mut e, &mut h, Answer::Start), want(1, 2));
    // No active field and none named: nothing, 0.
    h.win.field = None;
    let (_, o) = go(&mut h, vec![rawp(sid::CHECK_SELECTION, &[], 0, 0)]);
    assert_eq!(o.last_error, 0);
}

/// SCR-21 §2.4: Allow Formatting Bar « Oui » stores 3 in bytes 24–25.
#[test]
fn allow_formatting_bar() {
    let mut h = TestHost::new(PEOPLE);
    let (e, o) = go(
        &mut h,
        vec![rawp(sid::ALLOW_FORMATTING_BAR, &[], 0x1_0000, 0)],
    );
    assert_eq!((o.last_error, e.allow_formatting_bar), (0, false));
    let (e, _) = go(
        &mut h,
        vec![rawp(sid::ALLOW_FORMATTING_BAR, &[], 0x3_0000, 0)],
    );
    assert!(e.allow_formatting_bar);
}

/// SCR-12 §2.7: Perform Find/Replace's part `0003` = 1 searches the
/// active field only; 0 every field of the layout.
#[test]
fn find_replace_within_current_field() {
    let mut h = TestHost::new(PEOPLE);
    with_fields(&mut h);
    let fr = |h: &TestHost, within: u8| {
        let mut s = rawp(
            id::PERFORM_FIND_REPLACE,
            &[calc(h, "\"Paris\""), calc(h, "\"Lyon\"")],
            0x80,
            0,
        );
        for (part, v) in [(0u32, 3u8), (3, within)] {
            s.raw_params.put(&[128 + part], 3, vec![v]);
        }
        s
    };
    // Name active, within the current field: no « Paris » in Name.
    h.win.field = Some(field(NAME));
    let s = fr(&h, 1);
    let (_, o) = go(&mut h, vec![s]);
    assert_eq!(o.last_error, 0);
    let city = |h: &TestHost| -> Vec<String> {
        h.db.tables[0]
            .records
            .iter()
            .map(|r| r.values[&CITY].clone())
            .collect()
    };
    assert_eq!(city(&h), ["Paris", "Oslo", "Rome", "Paris"]);
    // City active: replaced.
    h.win.field = Some(field(CITY));
    let s = fr(&h, 1);
    go(&mut h, vec![s]);
    assert_eq!(city(&h), ["Lyon", "Oslo", "Rome", "Lyon"]);
}

/// NET-05 v1.1 §2.3: Set Web Viewer with an action value outside 1–5 is
/// Reset.
#[test]
fn set_web_viewer_unknown_action_resets() {
    struct Web(TestHost, Vec<WebAction>);
    impl Host for Web {
        fn db(&mut self) -> &mut Database {
            &mut self.0.db
        }
        fn window(&mut self) -> &mut Window {
            &mut self.0.win
        }
        fn web_viewer(&mut self, _: &str, action: WebAction) -> u32 {
            self.1.push(action);
            0
        }
    }
    let mut h = Web(TestHost::new(PEOPLE), Vec::new());
    h.0.db.layouts[0]
        .objects
        .push(fmp12::layouts::LayoutObject {
            id: 77,
            name: "n1".into(),
            ..Default::default()
        });
    let name = calc(&h.0, "\"n1\"");
    // W14: Reset is 1, flags 4002.
    let steps = [1, 0, 7]
        .map(|a| rawp(sid::SET_WEB_VIEWER, std::slice::from_ref(&name), 0x4002, a))
        .to_vec();
    let mut e = Engine::new(vec![script(1, steps)]);
    let o = e.perform(&mut h, 1, None);
    assert_eq!(o.last_error, 0);
    assert_eq!(h.1, [WebAction::Reset, WebAction::Reset, WebAction::Reset]);
}

/// LOC-01 §2.3: Set Use System Formats [On|Off] sets the state 1 / 0.
#[test]
fn set_use_system_formats() {
    let mut h = TestHost::new(PEOPLE);
    let steps = vec![
        rawp(sid::SET_USE_SYSTEM_FORMATS, &[], 0x1_0000, 0),
        var_c(&h, "$off", "Get ( UseSystemFormatsState )"),
        rawp(sid::SET_USE_SYSTEM_FORMATS, &[], 0x3_0000, 0),
        exit_c(&h, "$off & Get ( UseSystemFormatsState )"),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "01");
}

/// CAL-33 v1.2 §2.3 (M02–M07) and §2.4: Get ( ModifiedFields ) lists the
/// fields set, in field-id order, with the stored calculations depending
/// on them and without globals; a field set to its own value counts; a
/// commit counts one modification.
#[test]
fn modified_fields_and_modification_count() {
    let mut h = TestHost::new(PEOPLE);
    let base = h.db.tables[0].fields[0].clone();
    let mut tu = base.clone();
    tu.id = 10;
    tu.name = "tU".into();
    tu.kind = fmp12::schema::FieldKind::Calculated;
    tu.calc = Some("City & \"U\"".into());
    let mut g = base.clone();
    g.id = 11;
    g.name = "gT".into();
    let mut o = g.def.store_options().with_global(true).bytes().to_vec();
    o.splice(0..0, g.def.options[..2].iter().copied());
    g.def.options = o;
    h.db.tables[0].fields.extend([tu, g]);
    let list = "Substitute ( Get ( ModifiedFields ) ; Char ( 13 ) ; \",\" )";
    let steps = vec![
        set_field(CITY, "\"Paris\""),
        var_c(&h, "$a", list),
        set_field(NAME, "\"Ann\""),
        set_field(11, "\"g\""),
        var_c(&h, "$b", list),
        plain(id::COMMIT),
        exit_c(
            &h,
            "$a & \"/\" & $b & \"/\" & Get ( ModifiedFields ) & \"/\" & Get ( RecordModificationCount )",
        ),
    ];
    let (_, o) = go(&mut h, steps);
    assert_eq!(o.result.to_text(), "City,tU/Name,City,tU//1");
}
