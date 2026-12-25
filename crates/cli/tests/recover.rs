//! `basecraft-cli check` and `recover` (STO-06) on a synthetic file with
//! a zeroed leaf page in the middle of its chain (STO-02 K10): the check
//! reports it, the recovery leaves it out, the source stays byte for byte
//! the same, and the recovered file opens in the engine.
#![allow(clippy::unwrap_used)]

use std::process::Command;

use fmstore::fields::{DataType, NewField, create_field};
use fmstore::header::{Header, PAGE_SIZE};
use fmstore::pages::{KIND_LEAF, chain};
use fmstore::record::Record;
use fmstore::records::{FieldInfo, create_record};
use fmstore::recover::{LogTime, RECOVER_WARNING};
use fmstore::tables::{Author, create_table};
use fmstore::update::Layout;
use serde_json::Value as Json;

const LOOSE: Layout = Layout {
    leaf: 3000,
    index: 3000,
};

fn damaged() -> Vec<u8> {
    let who = Author {
        user: "user1ab",
        account: "Admin",
    };
    let mut f = fmstore::tree::build_items(Header::new(0x0400), &[], LOOSE).unwrap();
    let t = create_table(&mut f, "loc", who, LOOSE).unwrap().id;
    let spec = NewField::standard(DataType::Text);
    let a = create_field(&mut f, t, "a", &spec, who, LOOSE).unwrap().0;
    let info = FieldInfo::from_catalog(&f, t).unwrap();
    for i in 0..200 {
        let mut r = Record::default();
        r.fields
            .entry(u16::try_from(a).unwrap())
            .or_default()
            .insert(1, format!("enreg {i} {}", "y".repeat(20 + i % 25)));
        create_record(&mut f, t, &r, &info, LOOSE).unwrap();
    }
    let leaves: Vec<u32> = chain(&f, KIND_LEAF).map(|p| p.number()).collect();
    let mid = leaves[leaves.len() / 2] as usize;
    f[mid * PAGE_SIZE..(mid + 1) * PAGE_SIZE].fill(0);
    f
}

fn cli(args: &[&str]) -> (bool, Json) {
    let o = Command::new(env!("CARGO_BIN_EXE_basecraft-cli"))
        .args(args)
        .output()
        .unwrap();
    (
        o.status.success(),
        serde_json::from_slice(&o.stdout).unwrap(),
    )
}

#[test]
fn recover_never_writes_the_source() {
    let dir = std::env::temp_dir().join(format!("basecraft-recover-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = dir.join("Damaged.fmp12");
    let bytes = damaged();
    std::fs::write(&src, &bytes).unwrap();
    let s = src.to_str().unwrap();

    let (ok, r) = cli(&["check", s]);
    assert!(
        ok && r["ok"] == false && r["bad_blocks"].as_u64() > Some(0),
        "{r}"
    );

    let (ok, r) = cli(&["recover", s]);
    assert!(ok, "{r}");
    let out = dir.join("Damaged Récupéré.fmp12");
    assert_eq!(r["saved"], out.to_str().unwrap());
    assert!(r["skipped"].as_u64() > Some(0), "{r}");
    assert!(r["alert"].as_str().unwrap().starts_with(RECOVER_WARNING));
    assert_eq!(r["confirmation"], Json::Null);

    // Every box off: the confirmation text comes back.
    let other = dir.join("asis.fmp12");
    let o = other.to_str().unwrap();
    let args = [
        "recover",
        s,
        "-o",
        o,
        "--no-schema",
        "--no-structure",
        "--no-indexes",
        "--keep-cache",
    ];
    let (ok, r) = cli(&args);
    assert!(ok && r["confirmation"].as_str().is_some(), "{r}");

    // The source under another spelling, and an earlier recovery.
    let again = dir.join(".").join(if cfg!(windows) {
        "damaged.FMP12"
    } else {
        "Damaged.fmp12"
    });
    let (ok, r) = cli(&["recover", s, "-o", again.to_str().unwrap()]);
    assert!(!ok, "{r}");
    let (ok, r) = cli(&["recover", s]);
    assert!(!ok, "{r}");

    assert_eq!(std::fs::read(&src).unwrap(), bytes, "source changed");
    let rec = std::fs::read(&out).unwrap();
    assert!(fmstore::recover::check(&rec).ok());
    engine::Database::open(&out).unwrap();
    let log = std::fs::read_to_string(dir.join("Recuperer.log")).unwrap();
    assert!(log.starts_with('\u{FEFF}') && log.contains("\tDamaged.fmp12\t"));
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn log_time_from_unix() {
    let t = LogTime::from_unix_millis(1_764_597_478_592, 60);
    assert_eq!(t.to_string(), "2025-12-01 14:57:58.592 +0100");
    let t = LogTime::from_unix_millis(-1, 0);
    assert_eq!(t.to_string(), "1969-12-31 23:59:59.999 +0000");
}
