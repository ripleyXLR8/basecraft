//! Headless tests: a small database built in code, scripts built from
//! steps, and a test host that records dialogs and answers them.

use super::*;
use fmp12::scripts::{DialogButton, DialogInput, FindRequest};
use std::collections::VecDeque;

const T: u32 = 130; // table and occurrence "People"
const NAME: u32 = 1;
const AGE: u32 = 2;
const CITY: u32 = 3;

/// Assembles a calculation token stream from space-separated tokens:
/// `$var`, integers, `"text"`, `Get(Flag)`, `People::Name`, operators.
fn c(src: &str) -> Calc {
    let xor = |s: &str| s.bytes().map(|b| b ^ 0x5A).collect::<Vec<u8>>();
    let mut out = Vec::new();
    // Split on spaces, keeping quoted text whole.
    let mut toks: Vec<String> = Vec::new();
    let mut quoted = false;
    for ch in src.chars() {
        match ch {
            ' ' if !quoted => toks.push(String::new()),
            _ => {
                if toks.is_empty() {
                    toks.push(String::new());
                }
                quoted ^= ch == '"';
                toks.last_mut().unwrap().push(ch);
            }
        }
    }
    for tok in toks.iter().map(String::as_str).filter(|t| !t.is_empty()) {
        if let Some(name) = tok.strip_prefix('"').and_then(|t| t.strip_suffix('"')) {
            out.extend([0x13, name.len() as u8]);
            out.extend(xor(name));
            out.push(0);
        } else if tok.starts_with('$') {
            out.extend([0x1A, tok.len() as u8]);
            out.extend(xor(tok));
        } else if let Ok(n) = tok.parse::<u32>() {
            out.extend([0x10, 2, 0, 1, 0, 0x10]);
            out.extend(n.to_be_bytes());
            out.extend([0; 8]);
            out.extend([0, 0x20]);
        } else if let Some(flag) = tok.strip_prefix("Get(").and_then(|t| t.strip_suffix(')')) {
            let f = match flag {
                "LastError" => 0x03,
                "FoundCount" => 0x07,
                "RecordNumber" => 0x14,
                "LastMessageChoice" => 0x21,
                "ScriptParameter" => 0x3E,
                "ScriptResult" => 0x50,
                _ => panic!("flag {flag}"),
            };
            out.extend([0x9B, 0x04, 0x9C, f, 0x05]);
        } else if let Some(f) = tok.strip_prefix("People::") {
            let id = [("Name", NAME), ("Age", AGE), ("City", CITY)]
                .iter()
                .find(|(n, _)| *n == f)
                .unwrap()
                .1;
            out.extend([
                0x16,
                0x04,
                0x04,
                0x03,
                0xD0,
                0x00,
                (T - 128) as u8,
                0x02,
                0x01,
                id as u8,
                0x00,
                0x01,
            ]);
        } else {
            let op = match tok {
                "+" => 0x25,
                "-" => 0x26,
                "*" => 0x27,
                "<" => 0x41,
                "=" => 0x44,
                "≠" => 0x46,
                ">=" => 0x47,
                ">" => 0x49,
                "&" => 0x50,
                "and" => 0x1F,
                "or" => 0x20,
                _ => panic!("token {tok}"),
            };
            out.push(op);
        }
    }
    Calc(out)
}

fn step(id: u16, params: StepParams) -> Step {
    Step {
        id,
        enabled: true,
        params,
        ..Default::default()
    }
}

fn var(name: &str, value: &str) -> Step {
    step(
        id::SET_VARIABLE,
        StepParams::SetVariable {
            name: name.into(),
            value: Some(c(value)),
            repetition: None,
        },
    )
}

fn cond(id: u16, src: &str) -> Step {
    step(id, StepParams::Condition(Some(c(src))))
}

fn exit(src: &str) -> Step {
    step(id::EXIT_SCRIPT, StepParams::ExitScript(Some(c(src))))
}

fn plain(id: u16) -> Step {
    step(id, StepParams::None)
}

fn field(f: u32) -> FieldRef {
    FieldRef {
        to: T,
        field: f,
        repetition: 1,
    }
}

fn set_field(f: u32, src: &str) -> Step {
    step(
        id::SET_FIELD,
        StepParams::SetField {
            field: Some(field(f)),
            value: Some(c(src)),
            repetition: None,
        },
    )
}

fn perform(script: u32, param: Option<&str>) -> Step {
    step(
        id::PERFORM_SCRIPT,
        StepParams::PerformScript {
            script: Some(script),
            parameter: param.map(c),
        },
    )
}

fn script(id: u32, steps: Vec<Step>) -> Script {
    Script {
        id,
        name: format!("S{id}"),
        options: 0,
        steps,
    }
}

fn db(people: &[(&str, &str, &str)]) -> Database {
    use fmp12::schema::Field as Def;
    let def = |dt: u8| Def {
        options: vec![1, dt],
        ..Default::default()
    };
    let f = |id: u32, name: &str, dt: u8| engine::Field {
        id,
        name: name.into(),
        kind: def(dt).kind(),
        data_type: def(dt).data_type(),
        calc: None,
        auto_calc: None,
        validation_calc: None,
        range: None,
        context: 0,
        def: Def {
            name: name.into(),
            ..def(dt)
        },
    };
    let mut t = engine::Table::new(
        T,
        "People",
        vec![f(NAME, "Name", 1), f(AGE, "Age", 2), f(CITY, "City", 1)],
    );
    for (n, a, ci) in people {
        let r = t.new_record();
        t.records[r].values = [(NAME, n), (AGE, a), (CITY, ci)]
            .into_iter()
            .map(|(k, v)| (k, v.to_string()))
            .collect();
    }
    let layout = |id: u32, name: &str| fmp12::layouts::Layout {
        id,
        name: name.into(),
        table_occurrence: 0x104000 | T as u64,
        ..Default::default()
    };
    Database {
        tables: vec![t],
        occurrences: vec![fmp12::graph::TableOccurrence {
            id: T,
            name: "People".into(),
            base_table: T,
            ..Default::default()
        }],
        relationships: vec![],
        custom_functions: Default::default(),
        base_folder: String::new(),
        encrypted_at_rest: false,
        pictures: Default::default(),
        saved: Default::default(),
        recalc: Default::default(),
        windows: Default::default(),
        external_lists: Default::default(),
        external: Default::default(),
        origin: None,
        joins: Default::default(),
        layouts: vec![layout(1, "People"), layout(2, "People List")],
        themes: vec![],
        accounts: vec![],
        data_entry: Default::default(),
        access: Default::default(),
        privilege_sets: vec![],
        value_lists: vec![fmp12::valuelists::ValueList {
            id: 1,
            name: "Cities".into(),
            source: fmp12::valuelists::Source::Custom("Rome\rParis\rOslo".into()),
            raw: Vec::new(),
        }],
        locale: Default::default(),
    }
}

struct TestHost {
    db: Database,
    win: Window,
    answers: VecDeque<DialogAnswer>,
    dialogs: Vec<Dialog>,
    errors: Vec<u32>,
    /// What writing another file gives, and the names it was written with.
    saves: Result<(), u32>,
    saved: Vec<Vec<String>>,
}

impl TestHost {
    fn new(people: &[(&str, &str, &str)]) -> TestHost {
        let db = db(people);
        let win = Window::new(&db, 1);
        TestHost {
            db,
            win,
            answers: VecDeque::new(),
            dialogs: Vec::new(),
            errors: Vec::new(),
            saves: Ok(()),
            saved: Vec::new(),
        }
    }

    /// Names of the found set, in order.
    fn names(&self) -> Vec<String> {
        self.win
            .found
            .iter()
            .map(|&r| self.db.tables[0].records[r].values[&NAME].clone())
            .collect()
    }
}

impl Host for TestHost {
    fn db(&mut self) -> &mut Database {
        &mut self.db
    }
    fn window(&mut self) -> &mut Window {
        &mut self.win
    }
    fn dialog(&mut self, d: &Dialog) -> DialogAnswer {
        self.dialogs.push(d.clone());
        self.answers.pop_front().unwrap_or(DialogAnswer {
            button: 1,
            inputs: d.inputs.iter().map(|i| i.2.clone()).collect(),
        })
    }
    fn error(&mut self, _: &Step, code: u32) -> bool {
        self.errors.push(code);
        true
    }
    fn save_external(&mut self) -> Result<(), (u32, String)> {
        let (r, saved) = (self.saves, &mut self.saved);
        self.db.save_foreign(|_, db| {
            r.map_err(|c| (c, String::new()))?;
            let name = |r: &engine::Record| r.values.get(&NAME).cloned().unwrap_or_default();
            saved.push(db.tables[0].records.iter().map(name).collect());
            Ok(())
        })
    }
}

const PEOPLE: &[(&str, &str, &str)] = &[
    ("Ann", "34", "Paris"),
    ("Bob", "27", "Oslo"),
    ("Cid", "41", "Rome"),
    ("Dee", "27", "Paris"),
];

/// Runs script 1 of `scripts` with a parameter; returns (result text, host).
fn run(scripts: Vec<Script>, param: &str) -> (String, Outcome, TestHost) {
    let mut h = TestHost::new(PEOPLE);
    let mut e = Engine::new(scripts);
    let o = e.perform(&mut h, 1, Some(Value::text(param)));
    (o.result.to_text(), o, h)
}

/// SCR-03 A01: a block step that runs leaves `Get ( LastError )` as the
/// step before set it.
#[test]
fn block_steps_keep_last_error() {
    let steps = vec![
        step(id::SET_ERROR_CAPTURE, StepParams::Switch(true)),
        step(
            id::SET_FIELD,
            StepParams::SetField {
                field: None,
                value: None,
                repetition: None,
            },
        ),
        cond(id::IF, "1"),
        exit("Get(LastError)"),
        plain(id::END_IF),
    ];
    let (got, ..) = run(vec![script(1, steps)], "");
    assert_eq!(got, error::FIELD_MISSING.to_string());
}

/// SCR-03 v1.2 §2.5 (H02, H03): a condition whose result is `?` is true
/// for If, Else If and Exit Loop If, and leaves `Get ( LastError )`;
/// `"abc"` is false.
#[test]
fn failed_conditions_are_true() {
    // `"?"`, and a calculation that does not evaluate.
    for c in [self::c("\"?\""), Calc(vec![0xFE])] {
        let fails = |id| step(id, StepParams::Condition(Some(c.clone())));
        let steps = vec![
            step(id::SET_ERROR_CAPTURE, StepParams::Switch(true)),
            step(
                id::SET_FIELD,
                StepParams::SetField {
                    field: None,
                    value: None,
                    repetition: None,
                },
            ),
            cond(id::IF, "0"),
            plain(id::END_IF),
            cond(id::IF, "\"abc\""),
            exit("\"abc\""),
            fails(id::ELSE_IF),
            plain(id::LOOP),
            fails(id::EXIT_LOOP_IF),
            exit("\"looped\""),
            plain(id::END_LOOP),
            exit("Get(LastError)"),
            plain(id::END_IF),
            exit("\"false\""),
        ];
        let (got, ..) = run(vec![script(1, steps)], "");
        assert_eq!(got, error::FIELD_MISSING.to_string(), "{c:?}");
    }
}

/// An unclosed If whose condition is false ends the script; an Exit Loop
/// If in an unclosed loop leaves it to the end too.
#[test]
fn unclosed_blocks_end_the_script() {
    let steps = vec![cond(id::IF, "0"), exit("1")];
    assert_eq!(run(vec![script(1, steps)], "").0, "");
    let steps = vec![plain(id::LOOP), cond(id::EXIT_LOOP_IF, "1"), exit("2")];
    assert_eq!(run(vec![script(1, steps)], "").0, "");
}

#[test]
fn control_flow_table() {
    let if_chain = vec![
        cond(id::IF, "Get(ScriptParameter) = 1"),
        var("$r", "\"one\""),
        cond(id::ELSE_IF, "Get(ScriptParameter) = 2"),
        var("$r", "\"two\""),
        plain(id::ELSE),
        var("$r", "\"other\""),
        plain(id::END_IF),
        exit("$r"),
    ];
    let nested = vec![
        var("$n", "0"),
        var("$i", "0"),
        plain(id::LOOP),
        var("$i", "$i + 1"),
        cond(id::EXIT_LOOP_IF, "$i > 4"),
        cond(id::IF, "$i = 2 or $i = 4"),
        var("$n", "$n + 10"),
        plain(id::ELSE),
        var("$n", "$n + 1"),
        plain(id::END_IF),
        plain(id::END_LOOP),
        exit("$n"),
    ];
    let count = vec![
        var("$i", "0"),
        plain(id::LOOP),
        var("$i", "$i + 1"),
        cond(id::EXIT_LOOP_IF, "$i >= Get(ScriptParameter)"),
        plain(id::END_LOOP),
        exit("$i"),
    ];
    let disabled = vec![
        var("$x", "1"),
        Step {
            enabled: false,
            ..var("$x", "2")
        },
        exit("$x"),
    ];
    let cases: &[(&str, &Vec<Step>, &str, &str)] = &[
        ("if branch", &if_chain, "1", "one"),
        ("else if branch", &if_chain, "2", "two"),
        ("else branch", &if_chain, "7", "other"),
        ("loop with nested if", &nested, "", "22"),
        ("loop count", &count, "5", "5"),
        ("loop runs at least once", &count, "0", "1"),
        ("disabled step skipped", &disabled, "", "1"),
    ];
    for (name, steps, param, want) in cases {
        let (got, o, _) = run(vec![script(1, steps.to_vec())], param);
        assert_eq!(got, *want, "{name}");
        assert!(!o.halted, "{name}");
    }
}

#[test]
fn variables_scope_and_repetitions() {
    let main = vec![
        var("$local", "\"main\""),
        var("$$global", "\"set by main\""),
        perform(2, None),
        exit("Get(ScriptResult) & \"|\" & $local & \"|\" & $$GLOBAL & \"|\" & $x"),
    ];
    let sub = vec![
        // $local of the caller is not visible here; $$global is.
        var("$$global", "$$global & \"+sub\""),
        step(
            id::SET_VARIABLE,
            StepParams::SetVariable {
                name: "$x".into(),
                value: Some(c("\"rep2\"")),
                repetition: Some(c("2")),
            },
        ),
        exit("\"[\" & $local & \"]\""),
    ];
    let (got, _, _) = run(vec![script(1, main), script(2, sub)], "");
    assert_eq!(got, "[]|main|set by main+sub|");
}

#[test]
fn perform_script_parameter_and_result() {
    let main = vec![
        perform(2, Some("Get(ScriptParameter) * 2")),
        perform(2, Some("Get(ScriptResult) + 1")),
        exit("Get(ScriptResult)"),
    ];
    let double = vec![exit("Get(ScriptParameter) * 3")];
    let (got, o, _) = run(vec![script(1, main), script(2, double)], "5");
    // (5 * 2) * 3 = 30, then (30 + 1) * 3 = 93
    assert_eq!(got, "93");
    assert_eq!(o.last_error, 0);
    // Missing script: error 104.
    let (_, o, h) = run(vec![script(1, vec![perform(9, None)])], "");
    assert_eq!((o.last_error, h.errors.as_slice()), (104, &[104][..]));
}

/// SCR-02 v1.1.2 §2.7: `SB` (no *Fin de script*) leaves the result empty,
/// `SC` sets `c`, `SB` again keeps `c`.
#[test]
fn script_result_kept_without_exit() {
    let main = vec![
        perform(2, None),
        var("$$r1", "Get(ScriptResult)"),
        perform(3, None),
        var("$$r2", "Get(ScriptResult)"),
        perform(2, None),
        exit("$$r1 & \"|\" & $$r2 & \"|\" & Get(ScriptResult)"),
    ];
    let sb = vec![var("$$b", "1")];
    let sc = vec![exit("\"c\"")];
    let (got, _, _) = run(vec![script(1, main), script(2, sb), script(3, sc)], "");
    assert_eq!(got, "|c|c");
}

#[test]
fn halt_stops_every_level() {
    let main = vec![perform(2, None), var("$$after", "1"), exit("\"no\"")];
    let sub = vec![plain(id::HALT_SCRIPT), exit("\"sub\"")];
    let mut h = TestHost::new(PEOPLE);
    let mut e = Engine::new(vec![script(1, main), script(2, sub)]);
    let o = e.perform(&mut h, 1, None);
    assert!(o.halted);
    assert!(e.session.globals.is_empty());
}

#[test]
fn set_field_commit_and_revert() {
    let add = vec![
        plain(id::NEW_RECORD),
        set_field(NAME, "\"Eve\""),
        set_field(AGE, "Get(ScriptParameter) + 1"),
        plain(id::COMMIT),
        exit("Get(FoundCount) & \"/\" & Get(RecordNumber) & \"/\" & People::Name"),
    ];
    let (got, _, h) = run(vec![script(1, add)], "29");
    assert_eq!(got, "5/5/Eve");
    let r = &h.db.tables[0].records[4];
    assert_eq!(
        (r.values[&NAME].as_str(), r.values[&AGE].as_str()),
        ("Eve", "30")
    );

    // Revert a new record: it goes away. Revert an edit: old value back.
    let revert = vec![
        plain(id::NEW_RECORD),
        set_field(NAME, "\"Tmp\""),
        plain(id::REVERT_RECORD),
        step(
            id::GO_TO_RECORD,
            StepParams::GoToRecord {
                dest: RecordDest::First,
                exit_after_last: false,
                dialog: false,
            },
        ),
        set_field(NAME, "\"Changed\""),
        plain(id::REVERT_RECORD),
        exit("Get(FoundCount) & \"/\" & People::Name"),
    ];
    let (got, _, h) = run(vec![script(1, revert)], "");
    assert_eq!(got, "4/Ann");
    assert_eq!(h.db.tables[0].records.len(), 4);
}

fn find_step(id: u16, requests: Vec<FindRequest>) -> Step {
    step(
        id,
        StepParams::Find {
            pause: false,
            restore: true,
            requests,
        },
    )
}

fn request(omit: bool, criteria: &[(u32, &str)]) -> FindRequest {
    FindRequest {
        omit,
        criteria: criteria
            .iter()
            .map(|(f, t)| (field(*f), t.to_string()))
            .collect(),
    }
}

#[test]
fn perform_find_table() {
    let cases: &[(&str, Vec<FindRequest>, &[&str], u32)] = &[
        (
            "one criterion",
            vec![request(false, &[(CITY, "Paris")])],
            &["Ann", "Dee"],
            0,
        ),
        (
            "and within a request",
            vec![request(false, &[(CITY, "Paris"), (AGE, "27")])],
            &["Dee"],
            0,
        ),
        (
            "or across requests",
            vec![
                request(false, &[(NAME, "a*")]),
                request(false, &[(AGE, ">40")]),
            ],
            &["Ann", "Cid"],
            0,
        ),
        (
            "omit request",
            vec![
                request(false, &[(AGE, "27")]),
                request(true, &[(CITY, "Oslo")]),
            ],
            &["Dee"],
            0,
        ),
        (
            "omit only: all records but the omitted",
            vec![request(true, &[(CITY, "Paris")])],
            &["Bob", "Cid"],
            0,
        ),
        (
            "omit first, then find adds back",
            vec![
                request(true, &[(AGE, "27")]),
                request(false, &[(NAME, "Dee")]),
            ],
            &["Ann", "Cid", "Dee"],
            0,
        ),
        (
            "find, omit, find again: in order",
            vec![
                request(false, &[(CITY, "Paris")]),
                request(true, &[(AGE, "27")]),
                request(false, &[(CITY, "Oslo")]),
            ],
            &["Ann", "Bob"],
            0,
        ),
        (
            "empty requests are skipped",
            vec![request(false, &[]), request(true, &[(CITY, "Paris")])],
            &["Bob", "Cid"],
            0,
        ),
        (
            "omit everything",
            vec![request(true, &[(NAME, "*")])],
            &[],
            401,
        ),
        ("no match", vec![request(false, &[(NAME, "Zed")])], &[], 401),
        (
            "no criteria",
            vec![request(false, &[])],
            &["Ann", "Bob", "Cid", "Dee"],
            400,
        ),
    ];
    for (name, reqs, want, err) in cases {
        let steps = vec![
            step(id::SET_ERROR_CAPTURE, StepParams::Switch(true)),
            find_step(id::PERFORM_FIND, reqs.clone()),
            exit("Get(LastError)"),
        ];
        let (got, _, h) = run(vec![script(1, steps)], "");
        assert_eq!(h.names(), *want, "{name}");
        assert_eq!(got, err.to_string(), "{name}");
        assert!(h.errors.is_empty(), "{name}: error capture is on");
    }
}

#[test]
fn find_mode_requests_from_set_field() {
    let steps = vec![
        find_step(id::ENTER_FIND_MODE, vec![]),
        set_field(CITY, "\"Paris\""),
        plain(id::NEW_RECORD),
        set_field(NAME, "\"Bob\""),
        find_step(id::PERFORM_FIND, vec![]),
    ];
    let mut h = TestHost::new(PEOPLE);
    let mut e = Engine::new(vec![script(
        1,
        steps
            .into_iter()
            .map(|mut s| {
                // Perform Find without stored requests uses the window's.
                if let StepParams::Find { restore, .. } = &mut s.params {
                    *restore = s.id == id::ENTER_FIND_MODE;
                }
                s
            })
            .collect(),
    )]);
    e.perform(&mut h, 1, None);
    assert_eq!(h.win.mode, Mode::Browse);
    assert_eq!(h.names(), ["Ann", "Bob", "Dee"]);
}

#[test]
fn sort_omit_and_show_all() {
    let sort = |keys: Vec<(u32, SortOrder)>| {
        step(
            id::SORT,
            StepParams::Sort {
                dialog: false,
                restore: true,
                keys: keys.into_iter().map(|(f, o)| (field(f), o)).collect(),
            },
        )
    };
    let cases: &[(&str, Vec<Step>, &[&str])] = &[
        (
            "by name descending",
            vec![sort(vec![(NAME, SortOrder::Descending)])],
            &["Dee", "Cid", "Bob", "Ann"],
        ),
        (
            "age ascending then name descending",
            vec![sort(vec![
                (AGE, SortOrder::Ascending),
                (NAME, SortOrder::Descending),
            ])],
            &["Dee", "Bob", "Ann", "Cid"],
        ),
        (
            "custom order by value list",
            vec![sort(vec![
                (CITY, SortOrder::Custom(1)),
                (NAME, SortOrder::Ascending),
            ])],
            &["Cid", "Ann", "Dee", "Bob"],
        ),
        (
            "unsort",
            vec![sort(vec![(NAME, SortOrder::Descending)]), plain(id::UNSORT)],
            &["Ann", "Bob", "Cid", "Dee"],
        ),
        (
            "omit current",
            vec![plain(id::OMIT_RECORD)],
            &["Bob", "Cid", "Dee"],
        ),
        (
            "show omitted only",
            vec![plain(id::OMIT_RECORD), plain(id::SHOW_OMITTED)],
            &["Ann"],
        ),
        (
            "show all",
            vec![plain(id::OMIT_RECORD), plain(id::SHOW_ALL)],
            &["Ann", "Bob", "Cid", "Dee"],
        ),
    ];
    for (name, steps, want) in cases {
        let (_, _, h) = run(vec![script(1, steps.clone())], "");
        assert_eq!(h.names(), *want, "{name}");
    }
}

/// Calculations in a script see the window's found set and sort order
/// (GetNthRecord, `Get ( SortState )`), which a Sort step records.
#[test]
fn calculations_see_the_found_set() {
    struct Names;
    impl fmp12::calc::Resolve for Names {
        fn occurrences(&self) -> Vec<(u32, String)> {
            vec![(T, "People".into())]
        }
        fn fields(&self, _: u32) -> Vec<(u32, String)> {
            vec![(NAME, "Name".into()), (AGE, "Age".into())]
        }
    }
    let calc = |s: &str| Calc(fmp12::calc::compile(s, 0, &Names).unwrap().tokens);
    let sort = step(
        id::SORT,
        StepParams::Sort {
            dialog: false,
            restore: true,
            keys: vec![(field(NAME), SortOrder::Descending)],
        },
    );
    let report = step(
        id::EXIT_SCRIPT,
        StepParams::ExitScript(Some(calc(
            "GetNthRecord ( People::Name ; 1 ) & \"|\" & Get(FoundCount) & \"|\" & Get ( SortState )",
        ))),
    );
    let (r, _, h) = run(
        vec![script(1, vec![plain(id::OMIT_RECORD), sort, report])],
        "",
    );
    assert_eq!(r, "Dee|3|1");
    assert_eq!(h.win.sort, [NAME]);
}

#[test]
fn go_to_record_loop_over_found_set() {
    let next = step(
        id::GO_TO_RECORD,
        StepParams::GoToRecord {
            dest: RecordDest::Next,
            exit_after_last: true,
            dialog: false,
        },
    );
    let steps = vec![
        var("$names", "\"\""),
        plain(id::LOOP),
        var("$names", "$names & People::Name"),
        next,
        plain(id::END_LOOP),
        exit("$names & Get(RecordNumber)"),
    ];
    let (got, o, _) = run(vec![script(1, steps)], "");
    assert_eq!(got, "AnnBobCidDee4");
    assert_eq!(o.last_error, 0);
}

#[test]
fn error_capture() {
    let steps = |capture: bool| {
        vec![
            step(id::SET_ERROR_CAPTURE, StepParams::Switch(capture)),
            step(
                id::GO_TO_LAYOUT,
                StepParams::GoToLayout {
                    dest: LayoutDest::Layout(99),
                    animation: 0,
                },
            ),
            var("$e", "Get(LastError)"),
            var("$after", "Get(LastError)"),
            exit("$e & \"/\" & $after"),
        ]
    };
    let (got, _, h) = run(vec![script(1, steps(true))], "");
    assert_eq!(got, "105/0");
    assert!(h.errors.is_empty());
    let (got, _, h) = run(vec![script(1, steps(false))], "");
    assert_eq!(got, "105/0");
    assert_eq!(h.errors, [105]);
}

#[test]
fn custom_dialog_buttons_and_input() {
    let dialog = step(
        id::SHOW_CUSTOM_DIALOG,
        StepParams::ShowCustomDialog {
            title: Some(c("\"Rename\"")),
            message: Some(c("\"New name for \" & People::Name")),
            buttons: vec![
                DialogButton {
                    label: Some(c("\"OK\"")),
                    commit: true,
                },
                DialogButton {
                    label: Some(c("\"Cancel\"")),
                    commit: false,
                },
                DialogButton {
                    label: None,
                    commit: false,
                },
            ],
            inputs: [
                DialogInput {
                    target: Target::Field(field(NAME)),
                    label: Some(c("\"Name\"")),
                    password: false,
                },
                DialogInput::default(),
                DialogInput::default(),
            ],
        },
    );
    for (button, want) in [(1, "1/Zoe"), (2, "2/Ann")] {
        let mut h = TestHost::new(PEOPLE);
        h.answers.push_back(DialogAnswer {
            button,
            inputs: vec!["Zoe".into()],
        });
        let mut e = Engine::new(vec![script(
            1,
            vec![
                dialog.clone(),
                exit("Get(LastMessageChoice) & \"/\" & People::Name"),
            ],
        )]);
        let o = e.perform(&mut h, 1, None);
        assert_eq!(o.result.to_text(), want);
        let d = &h.dialogs[0];
        assert_eq!(
            (d.title.as_str(), d.message.as_str()),
            ("Rename", "New name for Ann")
        );
        assert_eq!(d.buttons, ["OK", "Cancel"]);
        assert_eq!(d.inputs[0].1, "Name");
    }
}

/// SCR-21 v1.2 §2.3.2 (D07, D08): three inputs `$v1` (password), a field
/// standing for `sC`, `$$g3`. Each shows its target's value; « OK »
/// (commit) sets every target, the password in clear; « Annuler » sets
/// none, and `$v1` stays unset.
#[test]
fn custom_dialog_variables_and_password() {
    let input = |target, label: &str, password| DialogInput {
        target,
        label: Some(c(label)),
        password,
    };
    let dialog = step(
        id::SHOW_CUSTOM_DIALOG,
        StepParams::ShowCustomDialog {
            title: None,
            message: None,
            buttons: vec![
                DialogButton {
                    label: Some(c("\"OK\"")),
                    commit: true,
                },
                DialogButton {
                    label: Some(c("\"Annuler\"")),
                    commit: false,
                },
                DialogButton {
                    label: None,
                    commit: false,
                },
            ],
            inputs: [
                input(Target::Variable("$v1".into()), "\"p\"", true),
                input(Target::Field(field(CITY)), "\"c\"", false),
                input(Target::Variable("$$g3".into()), "\"g\"", false),
            ],
        },
    );
    let d07 = (1, ["pw1", "c1", "g1"], "1|pw1|c1|g1|0");
    let d08 = (2, ["pw2", "c2", "g2"], "2||sC-before|g3-before|0");
    for (button, typed, want) in [d07, d08] {
        let mut h = TestHost::new(PEOPLE);
        h.answers.push_back(DialogAnswer {
            button,
            inputs: typed.map(String::from).to_vec(),
        });
        let mut e = Engine::new(vec![script(
            1,
            vec![
                var("$$g3", "\"g3-before\""),
                set_field(CITY, "\"sC-before\""),
                dialog.clone(),
                exit(
                    "Get(LastMessageChoice) & \"|\" & $v1 & \"|\" & People::City & \"|\"                      & $$g3 & \"|\" & Get(LastError)",
                ),
            ],
        )]);
        let o = e.perform(&mut h, 1, None);
        assert_eq!(o.result.to_text(), want);
        let d = &h.dialogs[0];
        let shown: Vec<&str> = d.inputs.iter().map(|i| i.2.as_str()).collect();
        assert_eq!(shown, ["", "sC-before", "g3-before"]);
        assert_eq!(d.password, [true, false, false]);
        assert_eq!(
            d.buttons,
            ["OK", "Annuler"],
            "an empty button 3 is not shown"
        );
    }
}

#[test]
fn delete_and_layouts() {
    let steps = vec![
        step(
            id::GO_TO_LAYOUT,
            StepParams::GoToLayout {
                dest: LayoutDest::Layout(2),
                animation: 0,
            },
        ),
        step(
            id::GO_TO_RECORD,
            StepParams::GoToRecord {
                dest: RecordDest::ByCalc(c("2")),
                exit_after_last: false,
                dialog: false,
            },
        ),
        step(
            id::DELETE_RECORD,
            StepParams::Records {
                dialog: false,
                count: None,
            },
        ),
        step(
            id::GO_TO_LAYOUT,
            StepParams::GoToLayout {
                dest: LayoutDest::Original,
                animation: 0,
            },
        ),
        exit("Get(FoundCount) & People::Name"),
    ];
    let (got, _, h) = run(vec![script(1, steps)], "");
    assert_eq!(got, "3Cid");
    assert_eq!(h.names(), ["Ann", "Cid", "Dee"]);
    assert_eq!(h.win.layout, 1);
}

#[test]
fn button_runs_one_step() {
    let mut h = TestHost::new(PEOPLE);
    let mut e = Engine::new(vec![script(
        1,
        vec![set_field(NAME, "Get(ScriptParameter)")],
    )]);
    let o = e.run_step(&mut h, &perform(1, Some("\"Button\"")));
    assert_eq!(o.last_error, 0);
    assert_eq!(h.names()[0], "Button");
}

/// Resumable runs: a dialog inside a sub-script suspends the whole stack;
/// the answer resumes it where it stopped.
#[test]
fn resumable_dialog_in_sub_script() {
    let dialog = step(
        id::SHOW_CUSTOM_DIALOG,
        StepParams::ShowCustomDialog {
            title: Some(c("\"Q\"")),
            message: Some(c("Get(ScriptParameter)")),
            buttons: vec![
                DialogButton {
                    label: Some(c("\"Yes\"")),
                    commit: true,
                },
                DialogButton {
                    label: Some(c("\"No\"")),
                    commit: false,
                },
            ],
            inputs: [
                DialogInput {
                    target: Target::Field(field(CITY)),
                    label: Some(c("\"City\"")),
                    password: false,
                },
                DialogInput::default(),
                DialogInput::default(),
            ],
        },
    );
    let scripts = vec![
        script(
            1,
            vec![
                perform(2, Some("\"Sure?\"")),
                exit("Get(ScriptResult) & \"/\" & People::City"),
            ],
        ),
        script(2, vec![dialog, exit("Get(LastMessageChoice)")]),
    ];
    let mut h = TestHost::new(PEOPLE);
    let mut e = Engine::new(scripts);
    let mut run = e.start(&mut h, 1, None);
    let Status::Suspended(Suspend::Dialog(d)) = run.resume(&mut e, &mut h, Answer::Start) else {
        panic!("no dialog")
    };
    assert_eq!(
        (d.message.as_str(), d.inputs[0].2.as_str()),
        ("Sure?", "Paris")
    );
    assert!(run.is_suspended());
    let answer = Answer::Dialog(DialogAnswer {
        button: 1,
        inputs: vec!["Lyon".into()],
    });
    let Status::Finished(o) = run.resume(&mut e, &mut h, answer) else {
        panic!("not finished")
    };
    assert_eq!(o.result.to_text(), "1/Lyon");
    assert!(h.dialogs.is_empty(), "the host's own dialog is not used");
}

#[test]
fn pause_continue_and_cancel() {
    let pause = step(id::PAUSE_RESUME, StepParams::Pause(None));
    let steps = vec![var("$a", "1"), pause, var("$a", "2"), exit("$a")];
    for (answer, result, halted) in [(Answer::Continue, "2", false), (Answer::Cancel, "", true)] {
        let mut h = TestHost::new(PEOPLE);
        let mut e = Engine::new(vec![script(1, steps.clone())]);
        let mut run = e.start(&mut h, 1, None);
        assert_eq!(
            run.resume(&mut e, &mut h, Answer::Start),
            Status::Suspended(Suspend::Pause(None))
        );
        let Status::Finished(o) = run.resume(&mut e, &mut h, answer) else {
            panic!()
        };
        assert_eq!((o.result.to_text().as_str(), o.halted), (result, halted));
    }
    // perform() runs through pauses.
    let (got, _, _) = run(vec![script(1, steps)], "");
    assert_eq!(got, "2");
}

/// LAY-02 v1.14 §2.5 « Quitter le script actif »: the paused script
/// ends as by Exit Script; its caller goes on after its Perform Script.
#[test]
fn exit_paused_script_returns_to_its_caller() {
    let pause = step(id::PAUSE_RESUME, StepParams::Pause(None));
    let sub = vec![var("$$a", "1"), pause, var("$$a", "2")];
    let main = vec![perform(2, None), var("$$b", "$$a & \"/after\"")];
    let mut h = TestHost::new(PEOPLE);
    let mut e = Engine::new(vec![script(1, main), script(2, sub)]);
    let mut run = e.start(&mut h, 1, None);
    assert_eq!(
        run.resume(&mut e, &mut h, Answer::Start),
        Status::Suspended(Suspend::Pause(None))
    );
    assert!(run.exit_paused(&mut e, &mut h));
    assert!(!run.exit_paused(&mut e, &mut h), "no longer paused");
    let Status::Finished(o) = run.resume(&mut e, &mut h, Answer::Continue) else {
        panic!()
    };
    assert!(!o.halted);
    let g = |n: &str| e.session.globals.get(&(n.into(), 1)).map(|v| v.to_text());
    assert_eq!(g("$$a").as_deref(), Some("1"));
    assert_eq!(g("$$b").as_deref(), Some("1/after"));
}

/// Book A9: a long loop stops now and then ([`Suspend::Busy`]) so the
/// application can halt it (Esc); Continue goes on where it was.
#[test]
fn long_loop_lets_the_app_halt_it() {
    let steps = vec![
        plain(id::LOOP),
        var("$i", "$i + 1"),
        cond(id::EXIT_LOOP_IF, "$i >= 10000"),
        plain(id::END_LOOP),
        exit("$i"),
    ];
    for (answer, result, halted) in [
        (Answer::Continue, "10000", false),
        (Answer::Cancel, "", true),
    ] {
        let mut h = TestHost::new(PEOPLE);
        let mut e = Engine::new(vec![script(1, steps.clone())]);
        let mut run = e.start(&mut h, 1, None);
        assert_eq!(
            run.resume(&mut e, &mut h, Answer::Start),
            Status::Suspended(Suspend::Busy)
        );
        let mut st = run.resume(&mut e, &mut h, answer.clone());
        while st == Status::Suspended(Suspend::Busy) {
            st = run.resume(&mut e, &mut h, Answer::Continue);
        }
        let Status::Finished(o) = st else { panic!() };
        assert_eq!((o.result.to_text().as_str(), o.halted), (result, halted));
        if halted {
            assert_eq!(o.last_error, error::USER_CANCELED);
        }
    }
    // perform() runs through.
    let (got, _, _) = run(vec![script(1, steps)], "");
    assert_eq!(got, "10000");
}

#[test]
fn delete_confirmation_cancel_keeps_record() {
    let del = step(
        id::DELETE_RECORD,
        StepParams::Records {
            dialog: true,
            count: None,
        },
    );
    let mut h = TestHost::new(PEOPLE);
    let mut e = Engine::new(vec![script(1, vec![del, exit("Get(LastError)")])]);
    let mut run = e.start(&mut h, 1, None);
    let Status::Suspended(Suspend::Dialog(d)) = run.resume(&mut e, &mut h, Answer::Start) else {
        panic!()
    };
    assert_eq!(d.buttons, ["Delete", "Cancel"]);
    let cancel = Answer::Dialog(DialogAnswer {
        button: 2,
        inputs: Vec::new(),
    });
    let Status::Finished(o) = run.resume(&mut e, &mut h, cancel) else {
        panic!()
    };
    assert_eq!(o.result.to_text(), "1");
    assert_eq!(h.names().len(), 4);
}

#[test]
fn missing_script_and_sub_script_error() {
    let mut h = TestHost::new(PEOPLE);
    let mut e = Engine::new(vec![script(
        1,
        vec![
            step(id::SET_ERROR_CAPTURE, StepParams::Switch(true)),
            perform(9, None),
            exit("Get(LastError)"),
        ],
    )]);
    assert_eq!(e.perform(&mut h, 7, None).last_error, error::SCRIPT_MISSING);
    let o = e.perform(&mut h, 1, None);
    assert_eq!(o.result.to_text(), "104");
}

/// A step whose parameters the decoder leaves raw (Relookup, Replace…):
/// inline field `f` of occurrence `to`, calculations at positions 0, 1….
fn raw_step(id: u16, to: u32, f: u32, calcs: &[Calc], options: u32) -> Step {
    let mut raw = vec![0u8; 28];
    let lo = (to - 128) as u16;
    raw[6..11].copy_from_slice(&[4, 3, 0xD0, (lo >> 8) as u8, lo as u8]);
    raw[12..15].copy_from_slice(&[2, 1, f as u8]);
    raw[18..20].copy_from_slice(&[0, 1]);
    let mut p = fmp12::scripts::RawParams::default();
    for (i, c) in calcs.iter().enumerate() {
        p.kv.insert((vec![128 + i as u32, 5], 5), c.0.clone());
    }
    Step {
        id,
        enabled: true,
        options,
        raw,
        raw_params: p,
        params: StepParams::Other,
        ..Default::default()
    }
}

/// Sets key 3 of parameter node `[128 + p]` (a u32, as FileMaker writes it).
fn set_byte(s: &mut Step, p: u32, v: u8) {
    s.raw_params.kv.insert((vec![128 + p], 3), vec![0, 0, 0, v]);
}

/// Clients (Id, Name) and Invoices (ClientId, Amount, ClientName looked
/// up from Clients::Name), built with the schema editor; a host on the
/// Invoices layout. Returns the host and (invoices, invoices TO, ClientId,
/// ClientName, Clients::Name) ids.
fn lookup_host() -> (TestHost, [u32; 5]) {
    use fmp12::schema::{DataType, Lookup, NoMatch};
    use fmp12::schema_edit::{FieldSpec, RelationshipSpec};
    let mut file =
        fmp12::File::from_bytes(fmp12::schema_edit::new_file("Clients").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let c = db.tables[0].id;
    let id = db
        .add_field(&mut file, c, &FieldSpec::new("Id", DataType::Number))
        .unwrap();
    let name = db
        .add_field(&mut file, c, &FieldSpec::new("Name", DataType::Text))
        .unwrap();
    let i = db.add_table(&mut file, "Invoices").unwrap();
    let cid = db
        .add_field(&mut file, i, &FieldSpec::new("ClientId", DataType::Number))
        .unwrap();
    let to = |db: &Database, n: &str| db.occurrences.iter().find(|o| o.name == n).unwrap().id;
    let (cto, ito) = (to(&db, "Clients"), to(&db, "Invoices"));
    let rel = RelationshipSpec::equal(cto, id, ito, cid);
    db.add_relationship(&mut file, &rel).unwrap();
    let mut l = FieldSpec::new("ClientName", DataType::Text);
    l.auto_enter.lookup = Some(Lookup {
        context: ito,
        from: cto,
        field: name,
        no_match: NoMatch::DontCopy,
        copy_empty: false,
    });
    let cname = db.add_field(&mut file, i, &l).unwrap();
    for (k, n) in [("1", "Ada"), ("2", "Bob")] {
        let r = db.new_record(c).unwrap();
        db.set_values(c, r, &[(id, k.into()), (name, n.into())]);
    }
    for _ in 0..2 {
        let r = db.new_record(i).unwrap();
        db.set_values(i, r, &[(cid, "1".into())]);
    }
    let layout = db.layouts.iter().find(|l| l.name == "Invoices").unwrap().id;
    let win = Window::new(&db, layout);
    let h = TestHost {
        db,
        win,
        answers: VecDeque::new(),
        dialogs: Vec::new(),
        errors: Vec::new(),
        saves: Ok(()),
        saved: vec![],
    };
    (h, [i, ito, cid, cname, name])
}

#[test]
fn script_steps_run_lookups() {
    let (mut h, [inv, ito, cid, cname, name]) = lookup_host();
    let names = |h: &TestHost| -> Vec<String> {
        (0..2)
            .map(|r| h.db.value(inv, r, cname).to_text())
            .collect()
    };
    assert_eq!(names(&h), ["Ada", "Ada"]);
    let f = FieldRef {
        to: ito,
        field: cid,
        repetition: 1,
    };
    let mut e = Engine::new(vec![]);
    // Set Field on the match field looks up again.
    let set = step(
        id::SET_FIELD,
        StepParams::SetField {
            field: Some(f),
            value: Some(c("2")),
            repetition: None,
        },
    );
    assert_eq!(e.run_step(&mut h, &set).last_error, 0);
    assert_eq!(names(&h), ["Bob", "Ada"]);
    // Set Field By Name, Insert Calculated Result (replacing the contents).
    let by_name = raw_step(
        id::SET_FIELD_BY_NAME,
        ito,
        0,
        &[c("\"Invoices::ClientId\""), c("1")],
        0,
    );
    assert_eq!(e.run_step(&mut h, &by_name).last_error, 0);
    assert_eq!(names(&h), ["Ada", "Ada"]);
    let select = fmp12::scripts::opt::SELECT;
    // SCR-13 v1.2 V13: the field must be on the layout.
    let layout = h.win.layout;
    let l = h.db.layouts.iter_mut().find(|l| l.id == layout).unwrap();
    l.objects.push(fmp12::layouts::LayoutObject {
        kind: 1,
        field: Some((ito as u64, cid as u64, 1)),
        ..Default::default()
    });
    let insert = raw_step(id::INSERT_CALCULATED_RESULT, ito, cid, &[c("2")], select);
    assert_eq!(e.run_step(&mut h, &insert).last_error, 0);
    assert_eq!(names(&h), ["Bob", "Ada"]);
    // Replace Field Contents: every record of the found set.
    // ([129] = 3: with a calculation, as FileMaker stores it.)
    let mut replace = raw_step(id::REPLACE_FIELD_CONTENTS, ito, cid, &[c("2")], 0);
    set_byte(&mut replace, 1, 3);
    assert_eq!(e.run_step(&mut h, &replace).last_error, 0);
    assert_eq!(names(&h), ["Bob", "Bob"]);
    assert_eq!(h.win.current, 0);
    // Serial numbers 10, 15 ([129] = 2, [130] increment, [131] initial).
    let mut serial = raw_step(id::REPLACE_FIELD_CONTENTS, ito, cid, &[], 0);
    set_byte(&mut serial, 1, 2);
    set_byte(&mut serial, 2, 5);
    serial.raw_params.kv.insert(
        (vec![131], 1),
        "10".bytes().map(|b| b ^ fmp12::XOR).collect(),
    );
    assert_eq!(e.run_step(&mut h, &serial).last_error, 0);
    let ids: Vec<String> = h
        .win
        .found
        .iter()
        .map(|&r| h.db.value(inv, r, cid).to_text())
        .collect();
    assert_eq!(ids, ["10", "15"]);
    // Perform Find/Replace, Replace All of "1" by "2" ([128] = 3), whole
    // word ([133]): "10" and "15" do not match, "1" would.
    let mut fr = raw_step(
        id::PERFORM_FIND_REPLACE,
        ito,
        0,
        &[c("\"1\""), c("\"2\"")],
        0,
    );
    set_byte(&mut fr, 0, 3);
    set_byte(&mut fr, 5, 1);
    assert_eq!(e.run_step(&mut h, &fr).last_error, 0);
    let ids: Vec<String> = h
        .win
        .found
        .iter()
        .map(|&r| h.db.value(inv, r, cid).to_text())
        .collect();
    assert_eq!(ids, ["10", "15"]);
    set_byte(&mut fr, 5, 0);
    assert_eq!(e.run_step(&mut h, &fr).last_error, 0);
    let ids: Vec<String> = h
        .win
        .found
        .iter()
        .map(|&r| h.db.value(inv, r, cid).to_text())
        .collect();
    assert_eq!(ids, ["20", "25"]);
    // Find Next ([128] = 0) of "25" goes to the second record.
    let mut next = raw_step(id::PERFORM_FIND_REPLACE, ito, 0, &[c("\"25\"")], 0);
    set_byte(&mut next, 0, 0);
    assert_eq!(e.run_step(&mut h, &next).last_error, 0);
    assert_eq!(h.win.current, 1);
    h.win.current = 0;
    // Back to client 2 for Relookup.
    assert_eq!(e.run_step(&mut h, &replace).last_error, 0);
    // Relookup Field Contents after Bob's name changed.
    let clients = h.db.tables.iter().position(|t| t.id != inv).unwrap();
    h.db.tables[clients].records[1]
        .values
        .insert(name, "Bobby".into());
    assert_eq!(names(&h), ["Bob", "Bob"]);
    let relookup = raw_step(id::RELOOKUP, ito, cid, &[], 0);
    assert_eq!(e.run_step(&mut h, &relookup).last_error, 0);
    assert_eq!(names(&h), ["Bobby", "Bobby"]);
    // Paste without a clipboard: unavailable.
    let paste = raw_step(id::PASTE, ito, cid, &[], 0);
    assert_eq!(e.run_step(&mut h, &paste).last_error, error::UNAVAILABLE);
}

#[test]
fn commit_enforces_validation() {
    // People::Name not empty (15.3), City in value list "Cities" (14.0,
    // key 7) with a custom message (14.7), Age at most 2 characters (14.1).
    let mut h = TestHost::new(PEOPLE);
    for f in h.db.tables[0].fields.iter_mut() {
        f.def.options.resize(26, 0);
        match f.id {
            NAME => f.def.options[15] |= 1 << 3,
            CITY => {
                f.def.options[14] |= 1 | 1 << 7;
                f.def.value_list_raw = vec![2, 1, 1];
                f.def.message = "\"Pick a city\"".into();
            }
            _ => {
                f.def.options[14] |= 1 << 1;
                f.def.options[23] = 2;
            }
        }
    }
    let mut e = Engine::new(vec![script(
        1,
        vec![
            step(id::SET_ERROR_CAPTURE, StepParams::Switch(true)),
            plain(id::NEW_RECORD),
            plain(id::COMMIT),
            var("$a", "Get(LastError)"),
            set_field(NAME, "\"Eve\""),
            set_field(CITY, "\"Lima\""),
            plain(id::COMMIT),
            var("$b", "Get(LastError)"),
            set_field(CITY, "\"rome\""),
            set_field(AGE, "123"),
            plain(id::COMMIT),
            var("$c", "Get(LastError)"),
            set_field(AGE, "12"),
            plain(id::COMMIT),
            exit("$a & \"/\" & $b & \"/\" & $c & \"/\" & Get(LastError)"),
        ],
    )]);
    let o = e.perform(&mut h, 1, None);
    // A script's commit does not check value lists or maximum characters
    // (FileMaker 26, tools/oracle/validation_check.ps1): only not empty.
    assert_eq!(o.result.to_text(), "509/0/0/0");
    assert_eq!(
        h.db.validation_message(T, 4, CITY).as_deref(),
        Some("Pick a city")
    );
    // Without error capture the error goes to the host.
    let mut e = Engine::new(vec![script(
        1,
        vec![plain(id::NEW_RECORD), plain(id::COMMIT)],
    )]);
    e.perform(&mut h, 1, None);
    assert_eq!(h.errors, [509]);
}

/// Script loop timing: 100 000 Set Variable steps in a Loop, then
/// 10 000 nested Perform Script calls.
/// `cargo test -p script --release perf_script_loop -- --ignored --nocapture`
#[test]
#[ignore]
fn perf_script_loop() {
    let looped = script(
        1,
        vec![
            plain(id::LOOP),
            var("$i", "$i + 1"),
            cond(id::EXIT_LOOP_IF, "$i >= 100000"),
            plain(id::END_LOOP),
            exit("$i"),
        ],
    );
    let t = std::time::Instant::now();
    let (r, o, _) = run(vec![looped], "");
    let loop_time = t.elapsed();
    assert_eq!((r.as_str(), o.last_error), ("100000", 0));
    let nested = script(
        1,
        vec![
            var("$$n", "$$n + 1"),
            cond(id::IF, "$$n < 10000"),
            perform(1, None),
            plain(id::END_IF),
            exit("$$n"),
        ],
    );
    let t = std::time::Instant::now();
    let (r, _, _) = run(vec![nested], "");
    let nested_time = t.elapsed();
    assert_eq!(r, "10000");
    println!("loop of 100000 Set Variable: {loop_time:?}; 10000 nested calls: {nested_time:?}");
    let records = script(
        1,
        vec![
            plain(id::LOOP),
            plain(id::NEW_RECORD),
            set_field(NAME, "\"N\" & Get(FoundCount)"),
            cond(id::EXIT_LOOP_IF, "Get(FoundCount) >= 10004"),
            plain(id::END_LOOP),
            plain(id::COMMIT),
            exit("Get(FoundCount)"),
        ],
    );
    let t = std::time::Instant::now();
    let (r, _, _) = run(vec![records], "");
    let records_time = t.elapsed();
    assert_eq!(r, "10004");
    println!("loop of 10000 New Record + Set Field: {records_time:?}");
}

mod datafiles;
mod foundsets;
mod front;
mod large;
#[cfg(not(target_arch = "wasm32"))]
mod net;
mod portals;
mod privileges;
mod rec07;
mod steps;
mod triggers;

/// SCR-13 v1.1 §2.3 (V06–V08): Insert Text without « select » writes at
/// the active field's selection; into a field that is not active it goes
/// at the end, and that field becomes active. The record stays open.
#[test]
fn insert_text_where() {
    let ins = |text: &str, select: bool| {
        step(
            id::INSERT_TEXT,
            StepParams::InsertText {
                target: fmp12::scripts::Target::Field(field(NAME)),
                text: text.into(),
                select,
            },
        )
    };
    let mut h = TestHost::new(PEOPLE);
    // SCR-13 v1.2 V13: the field must be on the layout.
    h.db.layouts[0].objects = vec![fmp12::layouts::LayoutObject {
        kind: 1,
        field: Some((T as u64, NAME as u64, 1)),
        ..Default::default()
    }];
    let mut e = Engine::new(vec![]);
    assert_eq!(e.run_step(&mut h, &ins("XX", false)).last_error, 0);
    assert_eq!(h.db.value(T, 0, NAME).to_text(), "AnnXX");
    assert_eq!((h.win.field, h.win.selection), (Some(field(NAME)), (5, 0)));
    // Active, the insertion point after "A".
    h.win.selection = (1, 0);
    e.run_step(&mut h, &ins("y", false));
    assert_eq!(h.db.value(T, 0, NAME).to_text(), "AynnXX");
    // A selection is replaced; « select » replaces the whole field.
    h.win.selection = (0, 2);
    e.run_step(&mut h, &ins("Z", false));
    assert_eq!(h.db.value(T, 0, NAME).to_text(), "ZnnXX");
    e.run_step(&mut h, &ins("W", true));
    assert_eq!(h.db.value(T, 0, NAME).to_text(), "W");
    assert!(!e.open.is_empty(), "not committed");
}

/// SCR-12 v1.2 §2.5, §2.5.1 (F01–F05): with no field, Copy is 3 unless
/// « select entire contents » is on (then it copies the record); a named
/// field that is not active is entered, the insertion point at its end,
/// and Copy there empties the clipboard.
#[test]
fn editing_with_no_or_another_field() {
    use crate::steps::{bit, sid};
    let mut h = TestHost::new(PEOPLE);
    let mut e = Engine::new(vec![]);
    let mut none = raw_step(sid::COPY, T, NAME, &[], 0);
    none.raw[6..20].fill(0);
    assert_eq!(e.run_step(&mut h, &none).last_error, error::UNAVAILABLE);
    assert_eq!(e.clipboard, None);
    none.options = bit::SELECT;
    assert_eq!(e.run_step(&mut h, &none).last_error, 0);
    assert!(e.clipboard.is_some(), "the record was copied");
    let named = raw_step(sid::COPY, T, NAME, &[], 0);
    assert_eq!(e.run_step(&mut h, &named).last_error, 0);
    assert_eq!(e.clipboard.as_deref(), Some(""));
    assert_eq!((h.win.field, h.win.selection), (Some(field(NAME)), (3, 0)));
}

/// On a layout showing `Age`, `City`, `Name` from top to bottom (objects
/// stored Name, Age, City), each one repetition: SCR-11 v1.3 N22 (a
/// repetition no object shows is 102, no field active), SCR-13 v1.2 V13
/// (an insert into a field not on the layout is 102, nothing written),
/// SCR-12 v1.3 F11 (Clear of an empty selection in the active field opens
/// the record) and F10 (Copy of the record, top to bottom).
#[test]
fn v13_layout_cases() {
    use crate::steps::{bit, sid};
    let mut h = TestHost::new(PEOPLE);
    let obj = |id: u64, f: u32, top: f64| fmp12::layouts::LayoutObject {
        id,
        kind: 1,
        field: Some((T as u64, f as u64, 1)),
        bounds: fmp12::layouts::Bounds {
            top,
            ..Default::default()
        },
        ..Default::default()
    };
    h.db.layouts[0].objects = vec![obj(1, NAME, 90.0), obj(2, AGE, 10.0), obj(3, CITY, 50.0)];
    let mut e = Engine::new(vec![]);
    // N22: Name[2].
    let gtf = |f: FieldRef| {
        step(
            id::GO_TO_FIELD,
            StepParams::GoToField {
                field: Some(f),
                select: false,
            },
        )
    };
    let name2 = FieldRef {
        repetition: 2,
        ..field(NAME)
    };
    assert_eq!(e.run_step(&mut h, &gtf(field(NAME))).last_error, 0);
    assert_eq!(e.run_step(&mut h, &gtf(name2)).last_error, 102);
    assert_eq!(h.win.field, None);
    // F10: Age, City, Name.
    let mut none = raw_step(sid::COPY, T, NAME, &[], bit::SELECT);
    none.raw[6..20].fill(0);
    assert_eq!(e.run_step(&mut h, &none).last_error, 0);
    assert_eq!(e.clipboard.as_deref(), Some("34\tParis\tAnn"));
    // F11: Clear in the active field, insertion point at the end.
    assert_eq!(e.run_step(&mut h, &gtf(field(NAME))).last_error, 0);
    assert!(e.open.is_empty());
    let mut clear = raw_step(sid::CLEAR, T, NAME, &[], 0);
    clear.raw[6..20].fill(0);
    assert_eq!(e.run_step(&mut h, &clear).last_error, 0);
    assert_eq!(h.db.value(T, 0, NAME).to_text(), "Ann");
    assert!(!e.open.is_empty(), "the record is modified");
    // V13: City no longer on the layout.
    h.db.layouts[0].objects.pop();
    let ins = step(
        id::INSERT_TEXT,
        StepParams::InsertText {
            target: fmp12::scripts::Target::Field(field(CITY)),
            text: "ZZ".into(),
            select: false,
        },
    );
    assert_eq!(e.run_step(&mut h, &ins).last_error, 102);
    assert_eq!(h.db.value(T, 0, CITY).to_text(), "Paris");
}

/// Go to Portal Row on a portal of the layout's own occurrence (a
/// master-detail list): its rows are the found set, and the row reached
/// is the current record.
#[test]
fn go_to_portal_row_master_detail() {
    use fmp12::layouts::LayoutObject;
    use fmp12::schema::DataType;
    use fmp12::schema_edit::FieldSpec;
    let mut file =
        fmp12::File::from_bytes(fmp12::schema_edit::new_file("Clients").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let t = db.tables[0].id;
    let name = db
        .add_field(&mut file, t, &FieldSpec::new("Name", DataType::Text))
        .unwrap();
    for n in ["Ada", "Bob", "Cy"] {
        let r = db.new_record(t).unwrap();
        db.set_values(t, r, &[(name, n.into())]);
    }
    let cto = db
        .occurrences
        .iter()
        .find(|o| o.name == "Clients")
        .unwrap()
        .id;
    let layout = db.layouts.iter().find(|l| l.name == "Clients").unwrap().id;
    let l = db.layouts.iter_mut().find(|l| l.id == layout).unwrap();
    l.objects = vec![LayoutObject {
        id: 1,
        portal: Some((cto as u64, 3, 1)),
        ..Default::default()
    }];
    let win = Window::new(&db, layout);
    let mut h = TestHost {
        db,
        win,
        answers: VecDeque::new(),
        dialogs: Vec::new(),
        errors: Vec::new(),
        saves: Ok(()),
        saved: vec![],
    };
    let mut e = Engine::new(vec![]);
    let last = Step {
        arg: 2,
        ..step(id::GO_TO_PORTAL_ROW, StepParams::default())
    };
    assert_eq!(e.run_step(&mut h, &last).last_error, 0);
    assert_eq!((h.win.portal_row, h.win.current), (3, 2));
    let first = Step { arg: 1, ..last };
    assert_eq!(e.run_step(&mut h, &first).last_error, 0);
    assert_eq!((h.win.portal_row, h.win.current), (1, 0));
}

/// Clients (Id, Name, Rp with 3 repetitions) and Invoices (ClientId,
/// Note); the Clients layout shows Name at the top and the bottom, `rpB`
/// (Rp's repetition 2 only) and, on a tab panel, a portal of Invoices
/// showing Note in 3 rows. SCR-11 v1.4 N23, N24; SCR-12 v1.4 F11–F14;
/// SCR-13 v1.3 V14.
#[test]
fn v14_layout_cases() {
    use crate::steps::{bit, sid};
    use fmp12::layouts::{Bounds, LayoutObject};
    use fmp12::schema::DataType;
    use fmp12::schema_edit::{FieldSpec, RelationshipSpec};
    let mut file =
        fmp12::File::from_bytes(fmp12::schema_edit::new_file("Clients").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let c_t = db.tables[0].id;
    let id = db
        .add_field(&mut file, c_t, &FieldSpec::new("Id", DataType::Number))
        .unwrap();
    let name = db
        .add_field(&mut file, c_t, &FieldSpec::new("Name", DataType::Text))
        .unwrap();
    let mut rp = FieldSpec::new("Rp", DataType::Text);
    rp.storage.repetitions = 3;
    let rp = db.add_field(&mut file, c_t, &rp).unwrap();
    let i = db.add_table(&mut file, "Invoices").unwrap();
    let cid = db
        .add_field(&mut file, i, &FieldSpec::new("ClientId", DataType::Number))
        .unwrap();
    let note = db
        .add_field(&mut file, i, &FieldSpec::new("Note", DataType::Text))
        .unwrap();
    let amt = db
        .add_field(&mut file, i, &FieldSpec::new("Amt", DataType::Text))
        .unwrap();
    let to = |db: &Database, n: &str| db.occurrences.iter().find(|o| o.name == n).unwrap().id;
    let (cto, ito) = (to(&db, "Clients"), to(&db, "Invoices"));
    let rel = RelationshipSpec::equal(cto, id, ito, cid);
    db.add_relationship(&mut file, &rel).unwrap();
    // SCR-13 v1.4 V16: `C2`, another occurrence of Clients (a self-join).
    let c2 = db.add_occurrence(&mut file, c_t, "C2").unwrap();
    let rel = RelationshipSpec::equal(cto, id, c2, id);
    db.add_relationship(&mut file, &rel).unwrap();
    for (k, n) in [("1", "TT"), ("2", "T2")] {
        let r = db.new_record(c_t).unwrap();
        db.set_values(c_t, r, &[(id, k.into()), (name, n.into())]);
    }
    for (k, v) in [(1, "R1"), (2, "R2"), (3, "R3")] {
        db.set_values(c_t, 0, &[(engine::rep_key(rp, k), v.into())]);
    }
    for (n, a) in [("c", "12,5"), ("", ""), ("x", "20"), ("y", "7")] {
        let r = db.new_record(i).unwrap();
        db.set_values(
            i,
            r,
            &[(cid, "1".into()), (note, n.into()), (amt, a.into())],
        );
    }
    let layout = db.layouts.iter().find(|l| l.name == "Clients").unwrap().id;
    let obj = |id: u64, top: f64, parent: Option<u64>| LayoutObject {
        id,
        parent,
        bounds: Bounds {
            top,
            ..Default::default()
        },
        ..Default::default()
    };
    let field = |id, top, parent, to: u32, f: u32, rep| LayoutObject {
        kind: 1,
        field: Some((to as u64, f as u64, rep)),
        ..obj(id, top, parent)
    };
    let l = db.layouts.iter_mut().find(|l| l.id == layout).unwrap();
    l.objects = vec![
        field(1, 10.0, None, cto, name, 1),
        LayoutObject {
            name: "rpB".into(),
            ..field(2, 100.0, None, cto, rp, 2)
        },
        field(3, 300.0, None, cto, name, 1),
        // A tab panel (front or hidden, copied the same: F13), its portal
        // at 40 + 10, and the portal's field.
        obj(4, 40.0, None),
        LayoutObject {
            portal: Some((ito as u64, 3, 1)),
            ..obj(5, 10.0, Some(4))
        },
        field(6, 0.0, Some(5), ito, note, 1),
    ];
    let win = Window::new(&db, layout);
    let mut h = TestHost {
        db,
        win,
        answers: VecDeque::new(),
        dialogs: Vec::new(),
        errors: Vec::new(),
        saves: Ok(()),
        saved: vec![],
    };
    let mut e = Engine::new(vec![]);
    let gtf = |rep: u16| {
        let f = FieldRef {
            to: cto,
            field: rp,
            repetition: rep,
        };
        let params = StepParams::GoToField {
            field: Some(f),
            select: false,
        };
        step(id::GO_TO_FIELD, params)
    };
    let gto = |rep: Option<&str>| {
        let params = StepParams::GoToObject {
            name: Some(c("\"rpB\"")),
            repetition: rep.map(c),
        };
        step(id::GO_TO_OBJECT, params)
    };
    // N23: Go to Field takes repetition 1, Go to Object the object's first.
    for (s, err, rep) in [
        (gtf(0), 102, None),
        (gtf(2), 0, Some(2)),
        (gtf(1), 102, None),
        (gto(None), 0, Some(2)),
        (gto(Some("1")), 102, None),
        (gto(Some("2")), 0, Some(2)),
    ] {
        assert_eq!(e.run_step(&mut h, &s).last_error, err, "{s:?}");
        assert_eq!(h.win.field.map(|f| f.repetition), rep, "{s:?}");
    }
    // N24: after 102, no field, no object, portal row 0.
    h.win.portal_row = 2;
    assert_eq!(e.run_step(&mut h, &gto(Some("1"))).last_error, 102);
    let w = &h.win;
    assert_eq!((w.field, w.object.as_str(), w.portal_row), (None, "", 0));
    // V14: Insert from URL and Insert from Last Visited naming a field not
    // on the layout are 102, nothing written; Insert from Device is 3.
    let url = raw_step(160, cto, id, &[c("\"file:///nowhere\"")], 0);
    let last = raw_step(sid::INSERT_FROM_LAST_VISITED, cto, id, &[], 0);
    let device = raw_step(161, cto, name, &[], 0);
    for (s, err) in [(&url, 102), (&last, 102), (&device, 3)] {
        assert_eq!(e.run_step(&mut h, s).last_error, err, "{}", s.id);
        assert_eq!(h.db.value(c_t, 0, id).to_text(), "1");
        assert_eq!(h.win.field, None);
    }
    // F11, F12, F13: one value per field object; the portal's 3 shown
    // rows, the first in its place, each further one a line.
    let mut copy = raw_step(sid::COPY, cto, name, &[], bit::SELECT);
    copy.raw[6..20].fill(0);
    assert_eq!(e.run_step(&mut h, &copy).last_error, 0);
    let one = "TT\tc\tR2\tTT\r\t\t\t\r\tx\t\t";
    assert_eq!(e.clipboard.as_deref(), Some(one));
    // F14: Copy All Records, the same order, one record after the other.
    let mut all = raw_step(sid::COPY_ALL_RECORDS, cto, name, &[], 0);
    all.raw[6..20].fill(0);
    assert_eq!(e.run_step(&mut h, &all).last_error, 0);
    let both = format!("{one}\rT2\t\t\tT2");
    assert_eq!(e.clipboard.as_deref(), Some(both.as_str()));
    // SCR-12 v1.5 F15–F17 (layout `CQ`): `Rp` showing 1 to 3, `Note`
    // on the layout, a portal holding `Note` right of `Amt`, texts
    // `MM <<Id>>` and `MR <<Invoices::Note>>`.
    let text = |id, top, to, f| LayoutObject {
        kind: 2,
        text: Some(format!(
            "M <<{}>>",
            fmp12::layouts::merge_ref_text(to, f, true)
        )),
        ..obj(id, top, None)
    };
    let left = |o: LayoutObject, left| LayoutObject {
        bounds: Bounds { left, ..o.bounds },
        ..o
    };
    h.db.layouts
        .iter_mut()
        .find(|l| l.id == layout)
        .unwrap()
        .objects = vec![
        field(1, 10.0, None, cto, name, 1),
        LayoutObject {
            repetitions: 3,
            ..field(2, 40.0, None, cto, rp, 1)
        },
        field(3, 70.0, None, ito, note, 1),
        LayoutObject {
            portal: Some((ito as u64, 3, 1)),
            ..obj(4, 100.0, None)
        },
        left(field(5, 0.0, Some(4), ito, note, 1), 80.0),
        left(field(6, 0.0, Some(4), ito, amt, 1), 10.0),
        text(7, 200.0, cto, id),
        text(8, 230.0, ito, note),
        // V16's `C2::Name`.
        field(9, 400.0, None, c2, name, 1),
    ];
    assert_eq!(e.run_step(&mut h, &all).last_error, 0);
    let f15 = "TT\tR1\u{1d}R2\u{1d}R3\tc\t12,5\tc\t1\tc\tTT\r\t\t\t\t\t\t\t\r\t\t\t20\tx\t\t\t";
    // v1.6 F18: record 2's empty repetitions keep their separators.
    let f17 = "T2\t\u{1d}\u{1d}\t\t\t\t2\t\tT2";
    let want = format!("{f15}\r{f17}");
    assert_eq!(e.clipboard.as_deref(), Some(want.as_str()));
    // SCR-13 v1.4 V16: after record 2, Insert from Last Visited takes
    // `T2` for `Name`, the current record's `TT` for `C2::Name`.
    e.last_visited = Some((c_t, 1));
    let last = |to| raw_step(sid::INSERT_FROM_LAST_VISITED, to, name, &[], bit::SELECT);
    assert_eq!(e.run_step(&mut h, &last(c2)).last_error, 0);
    assert_eq!(h.db.value(c_t, 0, name).to_text(), "TT");
    assert_eq!(e.run_step(&mut h, &last(cto)).last_error, 0);
    assert_eq!(h.db.value(c_t, 0, name).to_text(), "T2");
    // v1.6 F19–F21 and §2.8: `U::Name` of an unrelated occurrence of
    // Clients is empty (F21); a 10-row portal of `Note` showing 2
    // repetitions gives one line per related record (4, F20), each
    // row's repetitions joined (F19); a text `M2 <<Name>> mid <<Id>>`
    // one value per merge field, in text order.
    let u = h.db.add_occurrence(&mut file, c_t, "U").unwrap();
    let two = format!(
        "M2 <<{}>> mid <<{}>>",
        fmp12::layouts::merge_ref_text(cto, name, true),
        fmp12::layouts::merge_ref_text(cto, id, true)
    );
    h.db.layouts
        .iter_mut()
        .find(|l| l.id == layout)
        .unwrap()
        .objects = vec![
        field(1, 10.0, None, u, name, 1),
        field(2, 20.0, None, cto, name, 1),
        LayoutObject {
            portal: Some((ito as u64, 10, 1)),
            ..obj(3, 100.0, None)
        },
        LayoutObject {
            repetitions: 2,
            ..field(4, 0.0, Some(3), ito, note, 1)
        },
        LayoutObject {
            kind: 2,
            text: Some(two),
            ..obj(5, 200.0, None)
        },
    ];
    let mut rec = raw_step(sid::COPY_RECORD, cto, name, &[], 0);
    rec.raw[6..20].fill(0);
    assert_eq!(e.run_step(&mut h, &rec).last_error, 0);
    let v16 = "\tT2\tc\u{1d}\tT2\t1\r\t\t\u{1d}\t\t\r\t\tx\u{1d}\t\t\r\t\ty\u{1d}\t\t";
    assert_eq!(e.clipboard.as_deref(), Some(v16));
}

/// A layout on another file's table (SCH-04 §2.5): every step that writes
/// is refused with its error and the found set stays; while that file is
/// closed (login refused), Set Field gives that error.
#[test]
fn another_files_records_are_read_only() {
    let mut h = TestHost::new(PEOPLE);
    let ext = fmp12::graph::external_id(5, T);
    let other = std::sync::Arc::new(db(PEOPLE).into_external(5, &h.db.locale));
    h.db.tables.clear();
    h.db.occurrences[0].base_table = ext;
    h.db.external = [(5, Ok(other.clone()))].into();
    h.win = Window::new(&h.db, 1);
    let before = format!("{:?}", other.tables);
    let mut e = Engine::new(vec![]);
    let records = |id, dialog| {
        step(
            id,
            StepParams::Records {
                dialog,
                count: None,
            },
        )
    };
    let mut last = |h: &mut TestHost, s: Step| e.run_step(h, &s).last_error;
    assert_eq!(h.win.found.len(), 4);
    assert_eq!(last(&mut h, set_field(NAME, "\"x\"")), 201);
    assert_eq!(last(&mut h, plain(id::NEW_RECORD)), 200);
    assert_eq!(last(&mut h, plain(id::DUPLICATE_RECORD)), 200);
    assert_eq!(last(&mut h, records(id::DELETE_RECORD, false)), 200);
    assert_eq!(last(&mut h, records(id::DELETE_ALL_RECORDS, false)), 200);
    let replace = raw_step(id::REPLACE_FIELD_CONTENTS, T, NAME, &[c("2")], 0);
    assert_eq!(last(&mut h, replace), 201);
    assert_eq!(last(&mut h, raw_step(id::RELOOKUP, T, NAME, &[], 0)), 201);
    let serial = raw_step(crate::steps::sid::SET_NEXT_SERIAL, T, AGE, &[c("9")], 0);
    assert_eq!(last(&mut h, serial), 201);
    assert_eq!(h.win.found.len(), 4);
    assert!(h.db.tables.is_empty());
    assert_eq!(format!("{:?}", other.tables), before);

    h.db.external = [(5, Err(212))].into();
    assert_eq!(last(&mut h, set_field(NAME, "\"x\"")), 212);
}

/// A layout on another file's table that can be written.
fn writable() -> (TestHost, Engine) {
    let mut h = TestHost::new(PEOPLE);
    let ext = fmp12::graph::external_id(5, T);
    let other = db(PEOPLE).into_writable_external(5, &h.db.locale);
    h.db.tables.clear();
    h.db.occurrences[0].base_table = ext;
    h.db.external = [(5, Ok(std::sync::Arc::new(other)))].into();
    h.win = Window::new(&h.db, 1);
    (h, Engine::new(vec![]))
}

fn delete_step() -> Step {
    let p = StepParams::Records {
        dialog: false,
        count: None,
    };
    step(id::DELETE_RECORD, p)
}

/// The names in the view of the other file.
fn shown(h: &TestHost) -> Vec<String> {
    let t = h.db.table(fmp12::graph::external_id(5, T)).unwrap();
    let name = |r: &engine::Record| r.values.get(&NAME).cloned().unwrap_or_default();
    t.records.iter().map(name).collect()
}

/// Record steps on another file's table: each commit writes that file
/// once, a revert writes nothing, a file that cannot be written gives its
/// error and leaves the record open.
#[test]
fn record_steps_write_another_file() {
    let (mut h, mut e) = writable();
    let mut last = |h: &mut TestHost, s: Step| e.run_step(h, &s).last_error;
    assert_eq!(last(&mut h, set_field(NAME, "\"x\"")), 0);
    assert_eq!(shown(&h), ["x", "Bob", "Cid", "Dee"]);
    assert!(h.saved.is_empty(), "written before the commit");
    assert_eq!(last(&mut h, plain(id::COMMIT)), 0);
    assert_eq!(h.saved, [["x", "Bob", "Cid", "Dee"]]);

    assert_eq!(last(&mut h, set_field(NAME, "\"y\"")), 0);
    assert_eq!(last(&mut h, plain(id::REVERT_RECORD)), 0);
    assert_eq!(shown(&h), ["x", "Bob", "Cid", "Dee"]);
    assert_eq!(last(&mut h, plain(id::NEW_RECORD)), 0);
    assert_eq!(h.win.found.len(), 5);
    assert_eq!(last(&mut h, plain(id::REVERT_RECORD)), 0);
    assert_eq!(*h.win.found, [0, 1, 2, 3]);
    assert_eq!((shown(&h).len(), h.saved.len()), (4, 1));

    h.win.current = 1;
    h.saves = Err(300);
    assert_eq!(last(&mut h, delete_step()), 300);
    assert_eq!((shown(&h).len(), h.win.found.len()), (4, 4));
    assert_eq!(last(&mut h, set_field(NAME, "\"z\"")), 0);
    assert_eq!(last(&mut h, plain(id::COMMIT)), 300);
    assert!(h.db.foreign_pending());
    assert_eq!(last(&mut h, plain(id::REVERT_RECORD)), 0);
    h.saves = Ok(());
    assert_eq!(last(&mut h, delete_step()), 0);
    assert_eq!(h.saved.last().unwrap(), &["x", "Cid", "Dee"]);
    assert_eq!(*h.win.found, [0, 1, 2]);
    assert!(h.db.tables.is_empty());
}

/// A transaction writes the other file at its end only; reverted, or when
/// that file cannot be written, nothing of it is.
#[test]
fn a_transaction_writes_another_file_at_its_end() {
    use crate::steps::sid;
    let block = |end: Step| {
        vec![
            plain(sid::OPEN_TRANSACTION),
            set_field(NAME, "\"a\""),
            plain(id::COMMIT),
            set_field(NAME, "\"b\""),
            plain(id::REVERT_RECORD),
            plain(id::NEW_RECORD),
            set_field(NAME, "\"new\""),
            end,
        ]
    };
    let run = |saves: Result<(), u32>, end: u16| {
        let (mut h, _) = writable();
        h.saves = saves;
        let mut steps = block(plain(end));
        if end == sid::REVERT_TRANSACTION {
            steps.push(plain(sid::COMMIT_TRANSACTION));
        }
        let o = Engine::new(vec![script(1, steps)]).perform(&mut h, 1, None);
        (h, o.last_error)
    };
    let all = ["a", "Bob", "Cid", "Dee", "new"];
    let (h, err) = run(Ok(()), sid::COMMIT_TRANSACTION);
    assert_eq!((h.saved.len(), err), (1, 0));
    assert_eq!(h.saved[0], all);
    let was = ["Ann", "Bob", "Cid", "Dee"];
    let (h, _) = run(Ok(()), sid::REVERT_TRANSACTION);
    assert!(h.saved.is_empty() && !h.db.foreign_pending());
    assert_eq!(shown(&h), was);
    let (h, err) = run(Err(300), sid::COMMIT_TRANSACTION);
    assert_eq!((h.saved.len(), err), (0, 300));
    assert_eq!(
        (shown(&h), h.win.found.len()),
        (was.map(String::from).to_vec(), 4)
    );
}

/// Staff (Id, Boss, Name) with Manager, a second occurrence of it (Boss =
/// Manager::Id), and Tasks (Who, Title), shown on Staff's layout in a
/// portal without filter or sort. Bob's boss is Ann; Ann has tasks a, b, c.
/// Returns the host, Manager's and Tasks' occurrences, Staff's (table,
/// occurrence, Name), and Tasks' (table, Title).
fn staff_host() -> (TestHost, u32, u32, [u32; 3], [u32; 2]) {
    use fmp12::layouts::LayoutObject;
    use fmp12::schema::DataType;
    use fmp12::schema_edit::{FieldSpec, RelationshipSpec};
    let mut file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("Staff").unwrap()).unwrap();
    let mut db = Database::load(&file).unwrap();
    let s = db.tables[0].id;
    let mut add = |db: &mut Database, t: u32, n: &str, k| {
        db.add_field(&mut file, t, &FieldSpec::new(n, k)).unwrap()
    };
    let id = add(&mut db, s, "Id", DataType::Number);
    let boss = add(&mut db, s, "Boss", DataType::Number);
    let name = add(&mut db, s, "Name", DataType::Text);
    let t = db.add_table(&mut file, "Tasks").unwrap();
    let mut add = |db: &mut Database, t: u32, n: &str, k| {
        db.add_field(&mut file, t, &FieldSpec::new(n, k)).unwrap()
    };
    let who = add(&mut db, t, "Who", DataType::Number);
    let title = add(&mut db, t, "Title", DataType::Text);
    let to = |db: &Database, n: &str| db.occurrences.iter().find(|o| o.name == n).unwrap().id;
    let (sto, tto) = (to(&db, "Staff"), to(&db, "Tasks"));
    let mto = db.add_occurrence(&mut file, s, "Manager").unwrap();
    for rel in [
        RelationshipSpec::equal(sto, boss, mto, id),
        RelationshipSpec::equal(sto, id, tto, who),
    ] {
        db.add_relationship(&mut file, &rel).unwrap();
    }
    for (i, b, n) in [("1", "", "Ann"), ("2", "1", "Bob")] {
        let r = db.new_record(s).unwrap();
        db.set_values(s, r, &[(id, i.into()), (boss, b.into()), (name, n.into())]);
    }
    for n in ["a", "b", "c"] {
        let r = db.new_record(t).unwrap();
        db.set_values(t, r, &[(who, "1".into()), (title, n.into())]);
    }
    let layout = db.layouts.iter().find(|l| l.name == "Staff").unwrap().id;
    let l = db.layouts.iter_mut().find(|l| l.id == layout).unwrap();
    l.objects = vec![
        LayoutObject {
            id: 1,
            name: "po".into(),
            portal: Some((tto as u64, 3, 1)),
            ..Default::default()
        },
        LayoutObject {
            id: 2,
            kind: 1,
            parent: Some(1),
            field: Some((tto as u64, title as u64, 1)),
            ..Default::default()
        },
        LayoutObject {
            id: 3,
            kind: 1,
            field: Some((sto as u64, name as u64, 1)),
            ..Default::default()
        },
    ];
    let win = Window::new(&db, layout);
    let h = TestHost {
        db,
        win,
        answers: VecDeque::new(),
        dialogs: Vec::new(),
        errors: Vec::new(),
        saves: Ok(()),
        saved: Vec::new(),
    };
    (h, mto, tto, [s, sto, name], [t, title])
}

fn set_to(to: u32, field: u32, value: &str) -> Step {
    let params = StepParams::SetField {
        field: Some(FieldRef {
            to,
            field,
            repetition: 1,
        }),
        value: Some(c(value)),
        repetition: None,
    };
    step(id::SET_FIELD, params)
}

/// Set Field on a second occurrence of the layout's table writes the
/// related record; in Find mode it is a criterion on the related field.
#[test]
fn set_field_through_a_self_join() {
    let (mut h, mto, _, [s, _, name], _) = staff_host();
    let names = |h: &TestHost| [0, 1].map(|r| h.db.value(s, r, name).to_text());
    let mut e = Engine::new(vec![]);
    h.win.current = 1; // Bob
    let set = set_to(mto, name, "\"Zoe\"");
    assert_eq!(e.run_step(&mut h, &set).last_error, 0);
    assert_eq!(names(&h), ["Zoe", "Bob"]);
    // Ann has no manager: 101, nothing written.
    h.win.current = 0;
    assert_eq!(e.run_step(&mut h, &set).last_error, 101);
    assert_eq!(names(&h), ["Zoe", "Bob"]);
    h.win.mode = Mode::Find;
    h.win.requests = vec![Request::default()];
    assert_eq!(e.run_step(&mut h, &set).last_error, 0);
    let want = (engine::related_key(mto, name), "Zoe".to_string());
    assert_eq!(h.win.requests[0].criteria, [want]);
}

/// SCR-11 §2.3, §2.4, CAL-34 §2.1, §2.2: Go to Portal Row enters the row's
/// first field; related fields are read and written there until a field
/// outside the portal, no field, or another record is active.
#[test]
fn go_to_portal_row_moves_the_related_record() {
    let (mut h, _, tto, [_, sto, name], [t, title]) = staff_host();
    let titles = |h: &TestHost| [0, 1, 2].map(|r| h.db.value(t, r, title).to_text());
    let mut e = Engine::new(vec![]);
    let row = |arg| Step {
        arg,
        ..step(id::GO_TO_PORTAL_ROW, StepParams::default())
    };
    for (arg, n) in [(1, 1), (4, 2), (4, 3)] {
        assert_eq!(e.run_step(&mut h, &row(arg)).last_error, 0);
        assert_eq!(h.win.portal_row, n);
        let f = h.win.field.unwrap();
        assert_eq!((f.to, f.field), (tto, title));
        let set = set_to(tto, title, &format!("\"t{n}\""));
        assert_eq!(e.run_step(&mut h, &set).last_error, 0);
    }
    assert_eq!(titles(&h), ["t1", "t2", "t3"]);
    let go = |to, field| {
        let params = StepParams::GoToField {
            field: Some(FieldRef {
                to,
                field,
                repetition: 1,
            }),
            select: false,
        };
        step(id::GO_TO_FIELD, params)
    };
    // The portal's own field: the row stays; the layout's: none.
    assert_eq!(e.run_step(&mut h, &go(tto, title)).last_error, 0);
    assert_eq!(h.win.portal_row, 3);
    assert_eq!(e.run_step(&mut h, &go(sto, name)).last_error, 0);
    assert_eq!(h.win.portal_row, 0);
    // Go to Object on the portal: its first row, no field.
    let po = StepParams::GoToObject {
        name: Some(c("\"po\"")),
        repetition: None,
    };
    let po = step(id::GO_TO_OBJECT, po);
    assert_eq!(e.run_step(&mut h, &po).last_error, 0);
    assert_eq!((h.win.portal_row, h.win.field), (1, None));
    // Another record: the row is no longer active.
    h.win.current = 1;
    let set = set_to(tto, title, "\"no\"");
    assert_eq!(e.run_step(&mut h, &set).last_error, 101);
    assert_eq!(h.win.portal_row, 0);
}

/// The rows of a sorted portal are counted as it shows them: Delete Portal
/// Row deletes the row the user sees.
#[test]
fn delete_portal_row_of_a_sorted_portal() {
    let (mut h, _, tto, _, [t, title]) = staff_host();
    let layout = h.win.layout;
    let l = h.db.layouts.iter_mut().find(|l| l.id == layout).unwrap();
    l.objects[0].portal_sort = vec![fmp12::graph::SortKey {
        to: tto,
        field: title,
        descending: true,
    }];
    let mut e = Engine::new(vec![]);
    let first = Step {
        arg: 1,
        ..step(id::GO_TO_PORTAL_ROW, StepParams::default())
    };
    assert_eq!(e.run_step(&mut h, &first).last_error, 0);
    let mut del = plain(crate::steps::sid::DELETE_PORTAL_ROW);
    del.options = fmp12::scripts::opt::NO_DIALOG;
    assert_eq!(e.run_step(&mut h, &del).last_error, 0);
    let left: Vec<String> = (0..h.db.table(t).unwrap().records.len())
        .map(|r| h.db.value(t, r, title).to_text())
        .collect();
    assert_eq!(left, ["a", "b"]);
}

/// Go to Portal Row: 1 first, 2 last, 3 previous, 4 next.
fn go_row(arg: u16) -> Step {
    Step {
        arg,
        ..step(id::GO_TO_PORTAL_ROW, StepParams::default())
    }
}

/// Delete Portal Row, without dialog.
fn delete_row() -> Step {
    let mut del = plain(crate::steps::sid::DELETE_PORTAL_ROW);
    del.options = fmp12::scripts::opt::NO_DIALOG;
    del
}

/// The values of field `f` in table `t`, in record order.
fn column(h: &TestHost, [t, f]: [u32; 2]) -> Vec<String> {
    let n = h.db.table(t).unwrap().records.len();
    (0..n).map(|r| h.db.value(t, r, f).to_text()).collect()
}

/// Delete Portal Row of the record a Set Field opened: Revert Record brings
/// it back as it was before (FileMaker 26), and the row after it stays.
#[test]
fn delete_portal_row_of_an_open_record() {
    let (mut h, _, tto, _, tasks) = staff_host();
    let mut e = Engine::new(vec![]);
    let set = set_to(tto, tasks[1], "\"x\"");
    for s in [go_row(1), set, delete_row(), plain(id::REVERT_RECORD)] {
        assert_eq!(e.run_step(&mut h, &s).last_error, 0, "{s:?}");
    }
    assert_eq!(column(&h, tasks), ["a", "b", "c"]);
}

/// The active row is a record, not a place in the table: a deletion from
/// another window does not move it.
#[test]
fn portal_row_survives_a_deletion_in_another_window() {
    use crate::steps::sid;
    let (mut h, _, tto, _, tasks) = staff_host();
    let mut e = Engine::new(vec![]);
    for s in [
        go_row(1),
        go_row(4),
        plain(sid::NEW_WINDOW),
        go_row(1),
        delete_row(),
        plain(sid::CLOSE_WINDOW),
        set_to(tto, tasks[1], "\"x\""),
    ] {
        assert_eq!(e.run_step(&mut h, &s).last_error, 0, "{s:?}");
    }
    assert_eq!(column(&h, tasks), ["x", "c"]);
}

/// Delete Portal Row on another file's table writes that file; one that
/// cannot be written keeps the record and the row.
#[test]
fn delete_portal_row_of_another_file() {
    let (mut h, mut e) = writable();
    let to = h.db.occurrences[0].id;
    let layout = h.win.layout;
    let l = h.db.layouts.iter_mut().find(|l| l.id == layout).unwrap();
    l.objects = vec![fmp12::layouts::LayoutObject {
        id: 1,
        portal: Some((to as u64, 3, 1)),
        ..Default::default()
    }];
    assert_eq!(e.run_step(&mut h, &go_row(1)).last_error, 0);
    assert_eq!(e.run_step(&mut h, &go_row(4)).last_error, 0);
    h.saves = Err(300);
    assert_eq!(e.run_step(&mut h, &delete_row()).last_error, 300);
    assert_eq!((shown(&h).len(), h.win.portal_row), (4, 2));
    h.saves = Ok(());
    assert_eq!(e.run_step(&mut h, &delete_row()).last_error, 0);
    assert_eq!(h.saved, [["Ann", "Cid", "Dee"]]);
    assert_eq!((h.win.found.len(), h.win.portal_row), (3, 0));
}

/// The row hangs on the layout's record, whose index moves too: deleted in
/// another window, its row is not active on the record in its place; when an
/// earlier one is deleted, it stays.
#[test]
fn portal_row_follows_the_layouts_record() {
    use crate::steps::sid;
    for (current, err, left) in [(0, 101, vec!["a", "b", "c"]), (1, 0, vec!["a", "b"])] {
        let (mut h, _, _, _, tasks) = staff_host();
        let fields = &h.db.table(tasks[0]).unwrap().fields;
        let who = fields.iter().find(|f| f.name == "Who").unwrap().id;
        h.db.set_values(tasks[0], 2, &[(who, "2".into())]);
        let mut e = Engine::new(vec![]);
        h.win.current = current;
        assert_eq!(e.run_step(&mut h, &go_row(1)).last_error, 0);
        assert_eq!(e.run_step(&mut h, &plain(sid::NEW_WINDOW)).last_error, 0);
        h.win.current = 0;
        for s in [delete_step(), plain(sid::CLOSE_WINDOW)] {
            assert_eq!(e.run_step(&mut h, &s).last_error, 0, "{s:?}");
        }
        assert_eq!(h.win.record(), Some(0));
        assert_eq!(e.run_step(&mut h, &delete_row()).last_error, err);
        assert_eq!(column(&h, tasks), left);
    }
}

/// Delete Portal Row leaves a record another window holds (301) or the
/// account may not delete (200).
#[test]
fn delete_portal_row_checks_lock_and_privileges() {
    use crate::steps::sid;
    let (mut h, _, tto, _, tasks) = staff_host();
    let mut e = Engine::new(vec![]);
    let mut run = |h: &mut TestHost, s: Step| e.run_step(h, &s).last_error;
    assert_eq!(run(&mut h, go_row(1)), 0);
    assert_eq!(run(&mut h, set_to(tto, tasks[1], "\"x\"")), 0);
    assert_eq!(run(&mut h, plain(sid::NEW_WINDOW)), 0);
    assert_eq!(run(&mut h, go_row(1)), 0);
    assert_eq!(run(&mut h, delete_row()), 301);
    assert_eq!(column(&h, tasks), ["x", "b", "c"]);
    assert_eq!(run(&mut h, plain(sid::CLOSE_WINDOW)), 0);
    // Set 3: [Read-Only Access].
    let k = fmp12::security::Account::new("k", "test123", 3);
    h.db.access.security.as_mut().unwrap().add_account(k);
    h.db.relogin("k", "test123").unwrap();
    assert_eq!(run(&mut h, delete_row()), 200);
    assert_eq!(column(&h, tasks), ["x", "b", "c"]);
}

/// A portal filter on a `$$` variable sees the script's value, not the
/// one of the last frame drawn.
#[test]
fn portal_filter_sees_the_scripts_globals() {
    let (mut h, _, _, _, tasks) = staff_host();
    let names = crate::text::Names {
        db: &h.db,
        scripts: &[],
    };
    let filter = names.compile("Tasks::Title = $$kind").unwrap().0;
    let layout = h.win.layout;
    let l = h.db.layouts.iter_mut().find(|l| l.id == layout).unwrap();
    l.objects[0].portal_flags = fmp12::layouts::portal_flags::FILTER;
    l.objects[0].portal_filter = Some(filter);
    let drawn = (("$$kind".to_string(), 1), Value::text("a"));
    h.db.windows.globals = [drawn].into();
    let mut e = Engine::new(vec![]);
    for s in [var("$$kind", "\"b\""), go_row(1), delete_row()] {
        assert_eq!(e.run_step(&mut h, &s).last_error, 0, "{s:?}");
    }
    assert_eq!(column(&h, tasks), ["a", "c"]);
}

/// A field in a group in the portal is one of the portal's fields.
#[test]
fn grouped_portal_field_keeps_the_row() {
    let (mut h, _, tto, _, tasks) = staff_host();
    let layout = h.win.layout;
    let l = h.db.layouts.iter_mut().find(|l| l.id == layout).unwrap();
    l.objects[1].parent = Some(4);
    l.objects.push(fmp12::layouts::LayoutObject {
        id: 4,
        parent: Some(1),
        ..Default::default()
    });
    let mut e = Engine::new(vec![]);
    for s in [go_row(1), go_row(4)] {
        assert_eq!(e.run_step(&mut h, &s).last_error, 0);
    }
    let f = h.win.field;
    assert_eq!(f.map(|f| (f.to, f.field)), Some((tto, tasks[1])));
    let params = StepParams::GoToField {
        field: f,
        select: false,
    };
    let set = set_to(tto, tasks[1], "\"x\"");
    for s in [step(id::GO_TO_FIELD, params), set] {
        assert_eq!(e.run_step(&mut h, &s).last_error, 0);
    }
    assert_eq!(column(&h, tasks), ["a", "x", "c"]);
}
