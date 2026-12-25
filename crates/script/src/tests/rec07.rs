//! REC-07 v1.2 (transactions, record locking between windows): the spec's
//! vectors through the engine's script steps, on the People table with
//! the spec's extra fields. Each script logs
//! `label=Get ( LastError )/Get ( TransactionOpenState );` to `$$L`, as
//! the analyst's scripts did.

use super::steps::{calc, exit_c, go, rawp, var_c};
use super::*;
use crate::steps::sid;
use fmstore::options::Options;

/// `sN`: a number, serial on creation, next value 101.
const SN: u32 = 10;
/// `id`: a calculation (Set Field gives 201).
const ID: u32 = 11;
/// `gS`: a global text field.
const GS: u32 = 12;
/// `vR`: a number validated « always » to 1–10, without override.
const VR: u32 = 13;

fn field_def(id: u32, name: &str, kind: u8, dt: u8, o: Options) -> engine::Field {
    let mut options = vec![kind, dt];
    options.extend(o.bytes());
    let def = fmp12::schema::Field {
        name: name.into(),
        options,
        ..Default::default()
    };
    engine::Field {
        id,
        name: name.into(),
        kind: def.kind(),
        data_type: def.data_type(),
        calc: None,
        auto_calc: None,
        validation_calc: None,
        range: None,
        context: 0,
        def,
    }
}

fn host() -> TestHost {
    let mut h = TestHost::new(PEOPLE);
    let o = Options::PLAIN;
    let mut sn = field_def(SN, "sN", 1, 2, o.with_serial_on_create(true));
    sn.def.serial_next = "101".into();
    let mut vr = field_def(
        VR,
        "vR",
        1,
        2,
        o.with_in_range(true)
            .with_validate_always(true)
            .with_no_override(true),
    );
    vr.range = Some(("1".into(), "10".into()));
    let t = &mut h.db.tables[0];
    t.fields.extend([
        sn,
        field_def(ID, "id", 2, 2, o),
        field_def(GS, "gS", 1, 1, o.with_global(true)),
        vr,
    ]);
    h
}

fn log(h: &TestHost, label: &str) -> Step {
    var_c(
        h,
        "$$L",
        &format!("$$L & \"{label}=\" & Get(LastError) & \"/\" & Get(TransactionOpenState) & \";\""),
    )
}

fn open() -> Step {
    rawp(sid::OPEN_TRANSACTION, &[], 0, 0)
}
fn commit() -> Step {
    rawp(sid::COMMIT_TRANSACTION, &[], 0, 0)
}
fn revert() -> Step {
    rawp(sid::REVERT_TRANSACTION, &[], 0, 0)
}
fn revert_on_error(on: bool) -> Step {
    rawp(sid::REVERT_ON_ERROR, &[], if on { 0x2_0000 } else { 0 }, 0)
}
fn goto(h: &TestHost, n: &str) -> Step {
    step(
        id::GO_TO_RECORD,
        StepParams::GoToRecord {
            dest: RecordDest::ByCalc(calc(h, n)),
            exit_after_last: false,
            dialog: false,
        },
    )
}

/// Runs `steps` (after error capture on) and returns `$$L` with the
/// record count and the next serial value.
fn x(h: &mut TestHost, steps: Vec<Step>) -> (String, usize, String) {
    let mut all = vec![var_c(h, "$$L", "\"\"")];
    all.extend(steps);
    let (e, _) = go(h, all);
    let l = e
        .session
        .globals
        .get(&("$$l".into(), 1))
        .map(|v| v.to_text())
        .unwrap_or_default();
    let t = &h.db.tables[0];
    let next = t.fields.iter().find(|f| f.id == SN).unwrap();
    (l, t.records.len(), next.def.serial_next.clone())
}

#[test]
fn rec07_vectors() {
    let mut h = host();
    // X01: two new records kept by the commit.
    let s = vec![
        open(),
        log(&h, "open"),
        plain(id::NEW_RECORD),
        log(&h, "new"),
        set_field(NAME, "\"tx1\""),
        log(&h, "set"),
        plain(id::NEW_RECORD),
        log(&h, "new2"),
        set_field(NAME, "\"tx2\""),
        commit(),
        log(&h, "commit"),
    ];
    assert_eq!(
        x(&mut h, s),
        (
            "open=0/1;new=0/1;set=0/1;new2=0/1;commit=0/0;".into(),
            6,
            "103".into()
        ),
        "X01"
    );
    assert_eq!(h.db.tables[0].records[5].values[&NAME], "tx2");
    assert_eq!(h.db.tables[0].records[5].values[&SN], "102");
    // X02: the new record goes, its serial stays consumed; the step after
    // the revert is skipped.
    let s = vec![
        open(),
        plain(id::NEW_RECORD),
        log(&h, "new"),
        set_field(NAME, "\"rv\""),
        revert(),
        log(&h, "skipped"),
        commit(),
        log(&h, "commitAfter"),
    ];
    assert_eq!(
        x(&mut h, s),
        ("new=0/1;commitAfter=0/0;".into(), 6, "104".into()),
        "X02"
    );
    // X03: 101 does not revert.
    let s = vec![
        revert_on_error(true),
        open(),
        plain(id::NEW_RECORD),
        log(&h, "new"),
        set_field(NAME, "\"e1\""),
        goto(&h, "9999"),
        log(&h, "goto9999"),
        plain(id::NEW_RECORD),
        log(&h, "new2"),
        commit(),
        log(&h, "commit"),
    ];
    assert_eq!(
        x(&mut h, s),
        (
            "new=0/1;goto9999=101/1;new2=0/1;commit=0/0;".into(),
            8,
            "106".into()
        ),
        "X03"
    );
    // X04.
    let s = vec![open(), log(&h, "open1"), commit(), log(&h, "commit1")];
    assert_eq!(x(&mut h, s).0, "open1=0/1;commit1=0/0;", "X04");
    // X05: a changed field gets its old value back.
    let s = vec![
        goto(&h, "1"),
        open(),
        set_field(NAME, "\"edit-in-tx\""),
        log(&h, "set"),
        revert(),
        log(&h, "skipped"),
        commit(),
        log(&h, "commitAfter"),
    ];
    assert_eq!(x(&mut h, s).0, "set=0/1;commitAfter=0/0;", "X05");
    assert_eq!(h.db.tables[0].records[0].values[&NAME], "Ann");
    // X06: a deleted record comes back.
    let s = vec![
        goto(&h, "2"),
        open(),
        step(
            id::DELETE_RECORD,
            StepParams::Records {
                dialog: false,
                count: None,
            },
        ),
        log(&h, "del"),
        revert(),
        commit(),
        log(&h, "commitAfter"),
    ];
    assert_eq!(
        x(&mut h, s),
        ("del=0/1;commitAfter=0/0;".into(), 8, "106".into()),
        "X06"
    );
    assert_eq!(h.db.tables[0].records[1].values[&NAME], "Bob");
    // X07: Commit Records inside the block does not end it.
    let s = vec![
        open(),
        plain(id::NEW_RECORD),
        set_field(NAME, "\"c1\""),
        plain(id::COMMIT),
        log(&h, "commitRec"),
        revert(),
        commit(),
        log(&h, "commitAfter"),
    ];
    assert_eq!(
        x(&mut h, s),
        ("commitRec=0/1;commitAfter=0/0;".into(), 8, "107".into()),
        "X07"
    );
    // X08: revert on error off, 101: kept.
    let s = vec![
        revert_on_error(false),
        open(),
        plain(id::NEW_RECORD),
        set_field(NAME, "\"e2\""),
        goto(&h, "9999"),
        log(&h, "goto9999"),
        commit(),
        log(&h, "commit"),
    ];
    assert_eq!(
        x(&mut h, s),
        ("goto9999=101/1;commit=0/0;".into(), 9, "108".into()),
        "X08"
    );
    // X09: 201 reverts at once; the script goes on after the commit.
    let s = vec![
        revert_on_error(true),
        open(),
        plain(id::NEW_RECORD),
        log(&h, "new"),
        set_field(ID, "1"),
        plain(id::NEW_RECORD),
        commit(),
        log(&h, "commit"),
    ];
    assert_eq!(
        x(&mut h, s),
        ("new=0/1;commit=201/0;".into(), 9, "109".into()),
        "X09"
    );
    // X11: off: logged, the block goes on.
    let s = vec![
        revert_on_error(false),
        open(),
        plain(id::NEW_RECORD),
        log(&h, "new"),
        set_field(ID, "1"),
        log(&h, "setCalc"),
        plain(id::NEW_RECORD),
        log(&h, "new2"),
        commit(),
        log(&h, "commit"),
    ];
    assert_eq!(
        x(&mut h, s),
        (
            "new=0/1;setCalc=201/1;new2=0/1;commit=0/0;".into(),
            11,
            "111".into()
        ),
        "X11"
    );
    // X12: no revert-on-error step: the default is on.
    let s = vec![
        open(),
        plain(id::NEW_RECORD),
        log(&h, "new"),
        set_field(ID, "1"),
        plain(id::NEW_RECORD),
        commit(),
        log(&h, "commit"),
    ];
    assert_eq!(
        x(&mut h, s),
        ("new=0/1;commit=201/0;".into(), 11, "112".into()),
        "X12"
    );
    // X13: a global keeps its value set in a reverted block.
    let s = vec![
        set_field(GS, "\"before\""),
        open(),
        set_field(GS, "\"inTx\""),
        var_c(&h, "$$open", "Get(RecordOpenState)"),
        revert(),
        commit(),
    ];
    x(&mut h, s);
    let gs = engine::rep_key(GS, 1);
    assert_eq!(h.db.tables[0].globals[&gs], "inTx", "X13");
    // X17, X18: a validation error (503) reverts; no record added.
    for (label, with_commit) in [("X17", true), ("X18", false)] {
        let mut s = vec![
            open(),
            plain(id::NEW_RECORD),
            log(&h, "new"),
            set_field(VR, "50"),
        ];
        if with_commit {
            s.extend([plain(id::COMMIT), plain(id::NEW_RECORD)]);
        }
        s.extend([commit(), log(&h, "commit")]);
        let (l, n, _) = x(&mut h, s);
        assert_eq!((l.as_str(), n), ("new=0/1;commit=503/0;", 11), "{label}");
    }
}

/// X10, X16: a record open in one window is locked (301) for the other.
#[test]
fn rec07_locking_between_windows() {
    let mut h = host();
    let new_window = rawp(sid::NEW_WINDOW, &[calc(&h, "\"W2\"")], 0x4002, 1);
    let close = rawp(sid::CLOSE_WINDOW, &[], 0, 0);
    let s = vec![
        goto(&h, "2"),
        rawp(sid::OPEN_RECORD, &[], 0, 0),
        log(&h, "open"),
        new_window.clone(),
        log(&h, "newWin"),
        rawp(sid::OPEN_RECORD, &[], 0, 0),
        log(&h, "open2"),
        set_field(NAME, "\"w2\""),
        log(&h, "set2"),
        close.clone(),
        log(&h, "closeWin"),
        plain(id::COMMIT),
        log(&h, "commit"),
    ];
    assert_eq!(
        x(&mut h, s).0,
        "open=0/0;newWin=0/0;open2=301/0;set2=301/0;closeWin=0/0;commit=0/0;",
        "X10"
    );
    assert_eq!(h.db.tables[0].records[1].values[&NAME], "Bob");
    // X16: the 301 inside a block reverts it.
    let s = vec![
        goto(&h, "2"),
        rawp(sid::OPEN_RECORD, &[], 0, 0),
        new_window,
        rawp(sid::OPEN_RECORD, &[], 0, 0),
        log(&h, "open2"),
        open(),
        set_field(NAME, "\"w3\""),
        plain(id::NEW_RECORD),
        commit(),
        log(&h, "commit"),
        close,
        plain(id::COMMIT),
    ];
    assert_eq!(
        x(&mut h, s),
        ("open2=301/0;commit=301/0;".into(), 4, "101".into()),
        "X16"
    );
    assert_eq!(h.db.tables[0].records[1].values[&NAME], "Bob");
}

/// v1.2 §2.7: sub-scripts see the block and their error reverts it; a
/// block left open by Exit Script or Halt Script is reverted; revert on
/// error is on again in every script (X12).
#[test]
fn rec07_subscripts_and_open_blocks() {
    let mut h = host();
    // X19.
    let main = vec![
        step(id::SET_ERROR_CAPTURE, StepParams::Switch(true)),
        var_c(&h, "$$L", "\"\""),
        open(),
        plain(id::NEW_RECORD),
        log(&h, "new"),
        perform(2, None),
        log(&h, "afterSub"),
        plain(id::NEW_RECORD),
        commit(),
        log(&h, "commit"),
    ];
    let sub = vec![
        var_c(&h, "$$tos", "Get(TransactionOpenState)"),
        set_field(ID, "1"),
        var_c(&h, "$$subAfter", "1"),
    ];
    let mut e = Engine::new(vec![script(1, main), script(2, sub)]);
    e.perform(&mut h, 1, None);
    let g = |e: &Engine, n: &str| {
        e.session
            .globals
            .get(&(n.to_lowercase(), 1))
            .map(|v| v.to_text())
            .unwrap_or_default()
    };
    assert_eq!(g(&e, "$$L"), "new=0/1;commit=201/0;", "X19");
    assert_eq!(
        (g(&e, "$$tos"), g(&e, "$$subAfter")),
        ("1".into(), String::new())
    );
    assert_eq!(h.db.tables[0].records.len(), 4);
    // X20, X21: Exit Script and Halt Script inside a block.
    for (label, end) in [("X20", exit_c(&h, "1")), ("X21", plain(id::HALT_SCRIPT))] {
        let s = vec![
            open(),
            plain(id::NEW_RECORD),
            set_field(NAME, "\"t4val\""),
            end,
            commit(),
        ];
        let (e, _) = go(&mut h, s);
        assert_eq!(h.db.tables[0].records.len(), 4, "{label}");
        let mut probe = Engine::new(vec![script(
            1,
            vec![exit_c(&h, "Get(TransactionOpenState)")],
        )]);
        assert_eq!(
            probe.perform(&mut h, 1, None).result.to_text(),
            "0",
            "{label}"
        );
        drop(e);
    }
    // X12: a caller's « Non » does not carry over into the sub-script.
    let main = vec![
        step(id::SET_ERROR_CAPTURE, StepParams::Switch(true)),
        revert_on_error(false),
        perform(2, None),
        exit_c(&h, "Get(RevertTransactionOnErrorState)"),
    ];
    let sub = vec![
        open(),
        plain(id::NEW_RECORD),
        set_field(ID, "1"),
        plain(id::NEW_RECORD),
        commit(),
    ];
    let mut e = Engine::new(vec![script(1, main), script(2, sub)]);
    let o = e.perform(&mut h, 1, None);
    assert_eq!(h.db.tables[0].records.len(), 4, "X12 in a sub-script");
    assert_eq!(o.result.to_text(), "0", "the caller's « Non » is back");
}

/// X14: the editor refuses unbalanced and nested blocks.
#[test]
fn rec07_editor_check() {
    let ok = vec![open(), revert(), commit()];
    assert_eq!(check_transaction_blocks(&ok), Ok(()));
    let msg = Err(fmstore::transactions::INVALID_STEP);
    assert_eq!(check_transaction_blocks(&[open(), revert()]), msg);
    assert_eq!(
        check_transaction_blocks(&[open(), open(), commit(), commit()]),
        msg
    );
}

/// REC-06 v1.2 D01–D08: Duplicate Record on an open, uncommitted record
/// commits the original first; the copy takes its values, new on-creation
/// serials, and the original's on-commit value until its own commit.
#[test]
fn rec06_duplicate_open_record() {
    const SC: u32 = 20;
    const SK: u32 = 21;
    let mut h = TestHost::new(PEOPLE);
    let o = Options::PLAIN;
    let mut sc = field_def(SC, "sC", 1, 1, o.with_serial_on_commit(true));
    sc.def.serial_next = "C3".into();
    let mut sk = field_def(SK, "sK", 1, 1, o.with_serial_on_create(true));
    sk.def.serial_next = "K3".into();
    let t = &mut h.db.tables[0];
    t.fields.extend([sc, sk]);
    t.records[0].values.insert(SC, "C2".into());
    let probe = |h: &TestHost, name: &str| {
        var_c(
            h,
            name,
            "Get(RecordOpenState) & \"|\" & People::Name & \"|\" & People::sC & \"|\" & People::sK & \"|\" & GetNextSerialValue ( \"\" ; \"sC\" )",
        )
    };
    let s = vec![
        goto(&h, "1"),
        set_field(NAME, "\"unc52\""),
        probe(&h, "$$d01"),
        plain(id::DUPLICATE_RECORD),
        probe(&h, "$$d02"),
        plain(id::COMMIT),
        probe(&h, "$$d03"),
        goto(&h, "1"),
        probe(&h, "$$d04"),
        plain(id::NEW_RECORD),
        set_field(NAME, "\"newunc\""),
        probe(&h, "$$d05"),
        plain(id::DUPLICATE_RECORD),
        probe(&h, "$$d06"),
        plain(id::COMMIT),
        probe(&h, "$$d07"),
        goto(&h, "Get(FoundCount) - 1"),
        probe(&h, "$$d08"),
    ];
    let (e, _) = go(&mut h, s);
    let got: Vec<String> = (1..=8)
        .map(|i| {
            e.session
                .globals
                .get(&(format!("$$d0{i}"), 1))
                .map(|v| v.to_text())
                .unwrap_or_default()
        })
        .collect();
    assert_eq!(
        got,
        [
            "2|unc52|C2||C3",
            "1|unc52|C2|K3|C3",
            "0|unc52|C3|K3|C4",
            "0|unc52|C2||C4",
            "1|newunc||K4|C4",
            "1|newunc|C4|K5|C5",
            "0|newunc|C5|K5|C6",
            "0|newunc|C4|K4|C6",
        ]
    );
}

/// `vD`: a number validated « only during data entry » to 1–10, without
/// override (REC-07 v1.3 §2.10).
const VD: u32 = 14;

/// [`host`] with `vD`, and `vD` and `vR` on the layout (Insert Text needs
/// them there).
fn host13() -> TestHost {
    let mut h = host();
    let o = Options::PLAIN;
    let mut vd = field_def(VD, "vD", 1, 2, o.with_in_range(true).with_no_override(true));
    vd.range = Some(("1".into(), "10".into()));
    h.db.tables[0].fields.push(vd);
    h.db.layouts[0].objects = [VD, VR]
        .map(|f| fmp12::layouts::LayoutObject {
            kind: 1,
            field: Some((T as u64, f as u64, 1)),
            ..Default::default()
        })
        .to_vec();
    h
}

/// `label=error/transaction state/record open state;`, as v1.3 logs;
/// `$$D` gets `Get ( LastErrorDetail )`.
fn lo(h: &TestHost, label: &str) -> Step {
    var_c(
        h,
        "$$L",
        &format!(
            "Let ( $$D = Get(LastErrorDetail) ; $$L & \"{label}=\" & Get(LastError) & \"/\" & Get(TransactionOpenState) & \"/\" & Get(RecordOpenState) & \";\" )"
        ),
    )
}

fn insert(f: u32, text: &str) -> Step {
    step(
        id::INSERT_TEXT,
        StepParams::InsertText {
            target: fmp12::scripts::Target::Field(field(f)),
            text: text.into(),
            select: true,
        },
    )
}

/// Revert Transaction with its options: `o` 0x100 condition, 0x200 code
/// and message (`None` slots left out).
fn revert_opt(h: &TestHost, o: u32, slots: [Option<&str>; 3]) -> Step {
    let mut s = rawp(
        sid::REVERT_TRANSACTION,
        &slots.map(|c| calc(h, c.unwrap_or("0"))),
        o,
        0,
    );
    for (i, c) in slots.iter().enumerate() {
        if c.is_none() {
            s.raw_params.set_calc(i as u32, None);
        }
    }
    s
}

/// Runs `steps` after error capture on and `$$L` cleared: (`$$L`, `Get (
/// LastErrorDetail )` at the last log, record count).
fn x13(h: &mut TestHost, steps: Vec<Step>) -> (String, String, usize) {
    let mut all = vec![var_c(h, "$$L", "\"\""), var_c(h, "$$D", "\"\"")];
    all.extend(steps);
    let (e, _) = go(h, all);
    let g = |n: &str| {
        e.session
            .globals
            .get(&(n.into(), 1))
            .map(|v| v.to_text())
            .unwrap_or_default()
    };
    (g("$$l"), g("$$d"), h.db.tables[0].records.len())
}

/// REC-07 v1.3: a record already open, Revert outside a block and in a
/// sub-script, the options of Revert Transaction and Open Transaction,
/// errors that do or do not revert, errors at commit.
#[test]
fn rec07_v13() {
    let mut h = host13();
    // X22, X23: Open Transaction commits the open record first.
    let s = vec![
        goto(&h, "1"),
        set_field(NAME, "\"pre\""),
        lo(&h, "set"),
        open(),
        lo(&h, "open"),
        revert(),
        commit(),
        lo(&h, "after"),
    ];
    assert_eq!(x13(&mut h, s).0, "set=0/0/2;open=0/1/0;after=0/0/0;", "X22");
    assert_eq!(h.db.tables[0].records[0].values[&NAME], "pre");
    let s = vec![
        set_field(NAME, "\"pre2\""),
        open(),
        set_field(NAME, "\"inTx\""),
        lo(&h, "set2"),
        revert(),
        commit(),
        lo(&h, "after"),
    ];
    assert_eq!(x13(&mut h, s).0, "set2=0/1/2;after=0/0/0;", "X23");
    assert_eq!(h.db.tables[0].records[0].values[&NAME], "pre2");
    // X25: Revert outside a block: 3, the script goes on.
    let s = vec![
        revert(),
        lo(&h, "revert"),
        open(),
        commit(),
        revert(),
        lo(&h, "revert2"),
    ];
    assert_eq!(x13(&mut h, s).0, "revert=3/0/0;revert2=3/0/0;", "X25");
    // X30: no alert without error capture.
    let s = vec![var_c(&h, "$$L", "\"\""), revert(), lo(&h, "rev")];
    let mut e = Engine::new(vec![script(1, s)]);
    h.errors.clear();
    e.perform(&mut h, 1, None);
    let l = e.session.globals[&("$$l".into(), 1)].to_text();
    assert_eq!((l.as_str(), h.errors.len()), ("rev=3/0/0;", 0), "X30");
    // X26: 101 does not revert (112, 400, 401: `reverts_on_error`).
    let n0 = h.db.tables[0].records.len();
    let s = vec![
        open(),
        plain(id::NEW_RECORD),
        set_field(NAME, "\"a\""),
        goto(&h, "9999"),
        lo(&h, "go"),
        plain(id::NEW_RECORD),
        commit(),
        lo(&h, "commit"),
    ];
    assert_eq!(x13(&mut h, s).0, "go=101/1/1;commit=0/0/0;", "X26");
    assert_eq!(h.db.tables[0].records.len(), n0 + 2);
    for c in [101, 112, 400, 401] {
        assert!(!fmstore::transactions::reverts_on_error(c), "{c}");
    }
    for c in [201, 301, 503, 509] {
        assert!(fmstore::transactions::reverts_on_error(c), "{c}");
    }
    // X31: Revert in a sub-script reverts the caller's block; the caller
    // goes on after its Commit with 0.
    let n0 = h.db.tables[0].records.len();
    let main = vec![
        step(id::SET_ERROR_CAPTURE, StepParams::Switch(true)),
        var_c(&h, "$$L", "\"\""),
        open(),
        plain(id::NEW_RECORD),
        set_field(NAME, "\"c6\""),
        perform(2, None),
        lo(&h, "afterSub"),
        commit(),
        lo(&h, "commit"),
    ];
    let sub = vec![lo(&h, "subStart"), revert(), lo(&h, "subRev")];
    let mut e = Engine::new(vec![script(1, main), script(2, sub)]);
    e.perform(&mut h, 1, None);
    let l = e.session.globals[&("$$l".into(), 1)].to_text();
    assert_eq!(l, "subStart=0/1/1;commit=0/0/0;", "X31");
    assert_eq!(h.db.tables[0].records.len(), n0);
    // X32: a false condition does nothing; a true one reverts with the
    // code, and the detail is script ¶ step ¶ line ¶ message.
    let s = vec![
        open(),
        plain(id::NEW_RECORD),
        set_field(NAME, "\"d2\""),
        revert_opt(&h, 0x300, [Some("1 = 0"), Some("5001"), Some("\"no\"")]),
        lo(&h, "condFalse"),
        revert_opt(&h, 0x300, [Some("1 = 1"), Some("5001"), Some("\"boom\"")]),
        lo(&h, "skipped"),
        commit(),
        lo(&h, "after"),
    ];
    assert_eq!(
        x13(&mut h, s),
        (
            "condFalse=0/1/1;after=5001/0/0;".into(),
            "S1\rRevert Transaction\r9\rboom".into(),
            n0
        ),
        "X32"
    );
    // X33, X34: options on with no condition, or a text one: never.
    for (label, slots, o) in [
        ("X33", [None, Some("5002"), None], 0x200),
        ("X34", [Some("\"abc\""), Some("5003"), None], 0x300),
    ] {
        let s = vec![
            open(),
            plain(id::NEW_RECORD),
            revert_opt(&h, o, slots),
            lo(&h, "skipped"),
            commit(),
        ];
        let (l, _, n) = x13(&mut h, s);
        assert_eq!((l.as_str(), n), ("skipped=0/1/1;", n0 + 1), "{label}");
        h.db.tables[0].records.pop();
    }
    // X36–X41: the code counts in 5000–5499 only; the detail only then.
    let x36 = ("5499", "S1\rRevert Transaction\r6");
    for (label, slots, o, want) in [
        ("X36", [Some("1"), Some("5499"), None], 0x300, x36),
        (
            "X37",
            [Some("1"), Some("42"), Some("\"m42\"")],
            0x300,
            ("0", ""),
        ),
        ("X38", [Some("1"), Some("\"abc\""), None], 0x300, ("0", "")),
        ("X39", [Some("1"), Some("5500"), None], 0x300, ("0", "")),
        ("X40", [Some("1"), None, None], 0x100, ("0", "")),
        ("X41", [Some("1"), None, Some("\"msg\"")], 0x300, ("0", "")),
    ] {
        let s = vec![
            open(),
            plain(id::NEW_RECORD),
            revert_opt(&h, o, slots),
            commit(),
            lo(&h, "after"),
        ];
        let (l, d, n) = x13(&mut h, s);
        assert_eq!(
            (l, d.as_str(), n),
            (format!("after={}/0/0;", want.0), want.1, n0),
            "{label}"
        );
    }
    // X35: without error capture, the alert of the custom code; the
    // script goes on after the Commit.
    let s = vec![
        open(),
        plain(id::NEW_RECORD),
        revert_opt(&h, 0x300, [Some("1"), Some("5002"), Some("\"b\"")]),
        commit(),
        exit_c(&h, "Get(LastError)"),
    ];
    let mut e = Engine::new(vec![script(1, s)]);
    h.errors.clear();
    assert_eq!(e.perform(&mut h, 1, None).result.to_text(), "5002", "X35");
    assert_eq!(h.errors, [5002]);
    // X43: skip auto-enter takes no serial.
    let s = vec![
        rawp(sid::OPEN_TRANSACTION, &[], 0x1000, 0),
        plain(id::NEW_RECORD),
        commit(),
        lo(&h, "commit"),
    ];
    let next = |h: &TestHost| {
        let f = h.db.tables[0].fields.iter().find(|f| f.id == SN).unwrap();
        f.def.serial_next.clone()
    };
    let before = next(&h);
    assert_eq!(x13(&mut h, s).0, "commit=0/0/0;", "X43");
    assert_eq!(next(&h), before);
    let last = h.db.tables[0].records.last().unwrap();
    assert!(!last.values.contains_key(&SN));
    h.db.tables[0].records.pop();
    // X44–X50: Insert Text in a block is data entry.
    let skip = 0x100;
    let both = || {
        vec![
            insert(VD, "50"),
            lo(&h, "insD"),
            insert(VR, "50"),
            lo(&h, "insR"),
        ]
    };
    let commit503 = "commit=503/0/0;";
    for (label, o, s, want) in [
        ("X44", 0, both(), format!("insD=0/1/1;{commit503}")),
        (
            "X45",
            skip,
            both(),
            format!("insD=0/1/1;insR=0/1/1;{commit503}"),
        ),
        (
            "X46",
            0,
            vec![insert(VD, "50"), lo(&h, "insD")],
            format!("insD=0/1/1;{commit503}"),
        ),
        (
            "X47",
            skip,
            vec![insert(VD, "50"), lo(&h, "insD")],
            "insD=0/1/1;commit=0/0/0;".into(),
        ),
        (
            "X48",
            skip,
            vec![insert(VR, "50"), lo(&h, "insR")],
            format!("insR=0/1/1;{commit503}"),
        ),
        ("X49", 0, vec![set_field(VR, "50")], commit503.into()),
        ("X50", skip, vec![set_field(VR, "50")], commit503.into()),
    ] {
        let mut all = vec![
            rawp(sid::OPEN_TRANSACTION, &[], o, 0),
            plain(id::NEW_RECORD),
        ];
        let n = s.len();
        all.extend(s);
        all.extend([commit(), lo(&h, "commit")]);
        let (l, d, count) = x13(&mut h, all);
        let saved = label == "X47";
        assert_eq!((l, count), (want, n0 + usize::from(saved)), "{label}");
        // The detail names the commit (X46) or the failing step (X49).
        let at = match label {
            "X47" => String::new(),
            "X44" => "S1\rInsert Text\r8".into(),
            "X49" | "X50" => "S1\rSet Field\r6".into(),
            _ => format!("S1\rCommit Transaction\r{}", 6 + n),
        };
        assert_eq!(d, at, "{label}");
        if saved {
            let last = h.db.tables[0].records.last().unwrap();
            assert_eq!(last.values[&VD], "50");
            h.db.tables[0].records.pop();
        }
    }
}

/// v1.4 X67–X69: Insert Calculated Result and Paste are data entry too,
/// Set Field is not.
#[test]
fn rec07_v14_data_entry_steps() {
    let mut h = host13();
    let n0 = h.db.tables[0].records.len();
    let icr = raw_step(id::INSERT_CALCULATED_RESULT, T, VD, &[c("50")], 0x1000);
    let paste = raw_step(id::PASTE, T, VD, &[], 0x1000);
    for (label, s, want) in [
        ("X68", icr, 503),
        ("X69", paste, 503),
        ("X67", set_field(VD, "50"), 0),
    ] {
        let steps = vec![
            step(id::SET_ERROR_CAPTURE, StepParams::Switch(true)),
            open(),
            plain(id::NEW_RECORD),
            s,
            var_c(&h, "$$step", "Get ( LastError )"),
            commit(),
            exit_c(&h, "$$step & \"/\" & Get ( LastError )"),
        ];
        let mut e = Engine::new(vec![script(1, steps)]);
        e.clipboard = Some("50".into());
        let o = e.perform(&mut h, 1, None);
        assert_eq!(o.result.to_text(), format!("0/{want}"), "{label}");
        let saved = usize::from(want == 0);
        assert_eq!(h.db.tables[0].records.len(), n0 + saved, "{label}");
    }
}

/// X24, X25: Commit Transaction needs its Open; Revert stands anywhere.
#[test]
fn rec07_v13_editor_check() {
    let bad = Err(fmstore::transactions::INVALID_STEP);
    assert_eq!(check_transaction_blocks(&[commit()]), bad);
    assert_eq!(check_transaction_blocks(&[open(), commit(), commit()]), bad);
    assert_eq!(check_transaction_blocks(&[revert()]), Ok(()));
    assert_eq!(
        check_transaction_blocks(&[open(), commit(), revert()]),
        Ok(())
    );
}

/// REC-07 v1.4 §2.6: Revert Transaction's options as stored: flags
/// `4100` (condition) with a message alone in part `0002`, `4300` with an
/// error code in part `0001`. The code counts only with `0200`.
#[test]
fn rec07_v14_revert_options_as_stored() {
    let mut h = host13();
    let n0 = h.db.tables[0].records.len();
    for (o, slots, want) in [
        (
            0x4100,
            [Some("1"), None, Some("\"msg\"")],
            ("after=0/0/0;", ""),
        ),
        (
            0x4100,
            [Some("1"), Some("5001"), None],
            ("after=0/0/0;", ""),
        ),
        (
            0x4300,
            [Some("1"), Some("5001"), Some("\"boom\"")],
            ("after=5001/0/0;", "S1\rRevert Transaction\r6\rboom"),
        ),
    ] {
        let s = vec![
            open(),
            plain(id::NEW_RECORD),
            revert_opt(&h, o, slots),
            commit(),
            lo(&h, "after"),
        ];
        let (l, d, n) = x13(&mut h, s);
        assert_eq!((l.as_str(), d.as_str(), n), (want.0, want.1, n0), "{o:x}");
    }
}
