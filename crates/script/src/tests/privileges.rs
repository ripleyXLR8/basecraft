//! SEC-02: the account's privileges on every step that changes or gives
//! out data.

use super::steps::{go, rawp};
use super::*;
use crate::steps::sid;
use fmp12::scripts::LayoutDest;
use fmp12::security::{self, NO_ACCESS};

/// An account of a copy of [Read-Only Access] changed by `change`.
pub(super) fn access(change: impl FnOnce(&mut fmp12::security::PrivilegeSet)) -> engine::Access {
    use fmp12::security::{Account, Security};
    let blank = include_bytes!("../../../fmp12/assets/blank.fmp12").to_vec();
    let mut sec = Security::load(&fmp12::File::from_bytes(blank).unwrap()).unwrap();
    let mut set = sec.sets[2].clone();
    change(&mut set);
    let id = sec.add_set(set);
    sec.add_account(Account::new("v", "test123", id));
    engine::Access {
        session: Some(sec.login("v", "test123").unwrap()),
        ..Default::default()
    }
}

fn viewer() -> TestHost {
    let mut h = TestHost::new(PEOPLE);
    h.db.access = access(|_| {});
    h
}

fn records(id: u16, dialog: bool) -> Step {
    let count = None;
    step(id, StepParams::Records { dialog, count })
}

/// §2.4: 200 and nothing deleted, with the dialog too.
#[test]
fn deletes_need_the_privilege() {
    let mut truncate = rawp(sid::TRUNCATE_TABLE, &[], 0x80, 1);
    truncate.raw[6..10].copy_from_slice(&[3, 2, 0x80, (T - 128) as u8]);
    for s in [
        records(id::DELETE_ALL_RECORDS, false),
        records(id::DELETE_ALL_RECORDS, true),
        records(id::DELETE_RECORD, false),
        truncate,
    ] {
        let mut h = viewer();
        let (_, o) = go(&mut h, vec![s.clone()]);
        assert_eq!(o.last_error, 200, "{}", s.id);
        assert_eq!((h.db.tables[0].records.len(), h.win.found.len()), (4, 4));
    }
}

/// A full-access script's own steps run with [Full Access], those of the
/// script it calls with the account's set (CAL-30 v1.1 G21); after it the
/// account's privileges hold again.
#[test]
fn full_access_script_is_not_refused() {
    let mut h = viewer();
    let mut e = Engine::new(vec![
        script(1, vec![set_field(CITY, "\"Lyon\""), perform(2, None)]),
        script(2, vec![set_field(NAME, "\"Zed\"")]),
    ]);
    e.full_access.insert(1);
    let o = e.perform(&mut h, 1, None);
    assert_eq!(o.last_error, 200);
    let r = &h.db.tables[0].records[0].values;
    assert_eq!((&*r[&CITY], &*r[&NAME]), ("Lyon", "Ann"));
    assert!(!h.db.full_access());
}

/// §2.2: a layout with no access is not reached; window and found set
/// stay.
#[test]
fn go_to_layout_needs_access() {
    let mut h = TestHost::new(PEOPLE);
    h.db.access = access(|s| s.set_item(security::LAYOUTS, Some(2), NO_ACCESS, 0));
    let mut other = h.db.tables[0].clone();
    other.id = T + 1;
    h.db.tables.push(other);
    h.db.occurrences.push(fmp12::graph::TableOccurrence {
        id: T + 1,
        name: "Other".into(),
        base_table: T + 1,
        ..Default::default()
    });
    h.db.layouts[1].table_occurrence = 0x104000 | u64::from(T + 1);
    h.win.found = vec![1, 2];
    let s = step(
        id::GO_TO_LAYOUT,
        StepParams::GoToLayout {
            dest: LayoutDest::Layout(2),
            animation: 0,
        },
    );
    let (_, o) = go(&mut h, vec![s]);
    assert_eq!(o.last_error, engine::PRIVILEGES);
    assert_eq!((h.win.layout, &h.win.found[..]), (1, &[1, 2][..]));
}

/// §2.2: a script with no access does not run, however it is started.
#[test]
fn scripts_need_access() {
    let mut h = TestHost::new(PEOPLE);
    h.db.access = access(|s| s.set_item(security::SCRIPTS, Some(1), NO_ACCESS, 0));
    let steps = vec![var("$$ran", "1")];
    let mut e = Engine::new(vec![script(1, steps.clone()), script(2, steps)]);
    assert_eq!(e.perform(&mut h, 1, None).last_error, engine::PRIVILEGES);
    assert!(e.session.globals.is_empty());
    assert_eq!(e.perform(&mut h, 2, None).last_error, 0);
    assert!(!e.session.globals.is_empty());
}

/// §2.1: « Autoriser l'impression », « l'exportation »; IO-07 §2: the XML
/// copy needs full access.
#[test]
fn output_steps_need_their_right() {
    let mut h = TestHost::new(PEOPLE);
    h.db.access = access(|s| s.set_flag(security::flag::EXPORT | security::flag::PRINT, false));
    for id in [
        sid::EXPORT_FIELD,
        sid::SAVE_AS_EXCEL,
        sid::SAVE_AS_PDF,
        crate::net::SAVE_AS_JSONL,
        crate::net::SAVE_AS_XML,
    ] {
        let (_, o) = go(&mut h, vec![rawp(id, &[], 0, 0)]);
        assert_eq!(o.last_error, engine::PRIVILEGES, "{id}");
    }
}

/// §2.5: copying a field with no access copies nothing of it.
#[test]
fn copies_leave_unseen_values_out() {
    let mut h = TestHost::new(PEOPLE);
    super::steps::with_fields(&mut h);
    h.db.access = access(|s| {
        let mut t = security::TableAccess {
            access: fmp12::security::RecordAccess::ALL,
            ..Default::default()
        };
        t.fields.insert(CITY, NO_ACCESS);
        s.tables.insert(T, t);
    });
    let (e, _) = go(&mut h, vec![rawp(sid::COPY_ALL_RECORDS, &[], 0, 0)]);
    let all = e.clipboard.unwrap();
    assert!(all.contains("Ann") && !all.contains("Paris"), "{all}");
    let (e, _) = go(&mut h, vec![raw_step(sid::COPY, T, CITY, &[], 0x80)]);
    assert!(!e.clipboard.unwrap_or_default().contains("Paris"));
}
