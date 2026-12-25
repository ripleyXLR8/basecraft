//! `check <file>` and `recover <file> [-o out] [--mode rebuild|logical|asis]
//! [--no-schema] [--no-structure] [--no-indexes] [--indexes-later]
//! [--keep-cache] [--bypass-startup]`: File › Recover… (STO-06,
//! `fmstore::recover`). The source is only read; `Recuperer.log` is
//! appended next to it. The output defaults to `output_name` in the
//! source's folder.

use std::path::Path;

use fmstore::recover::{self, IndexTiming, LogTime, Mode, Options};
use fmstore::runtime::RealFs;
use fmstore::session::{read_path, same_file, write_atomic};
use serde_json::{Value as Json, json};

use crate::Res;

/// Now, on the computer's clock.
pub fn now() -> LogTime {
    let ms = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64);
    let off = calc::functions::utc_offset_secs() / 60;
    LogTime::from_unix_millis(ms, off as i16)
}

fn read(path: &str) -> Res<Vec<u8>> {
    read_path(path).map_err(|e| format!("{path}: {e}"))
}

fn lines(l: &[recover::LogLine]) -> Json {
    l.iter()
        .map(|l| json!({ "code": l.code, "message": l.message }))
        .collect()
}

pub fn check(path: &str) -> Res<Json> {
    let r = recover::check(&read(path)?);
    let log = r.log_lines(false);
    recover::append_log(&mut RealFs, Path::new(path), now(), &log);
    Ok(json!({
        "ok": r.ok(), "blocks": r.total, "bad_blocks": r.bad,
        "alert": r.alert(), "log": lines(&log),
    }))
}

pub fn recover(path: &str, args: &[String]) -> Res<Json> {
    let mut o = Options::default();
    let mut out = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" | "--out" => out = Some(it.next().ok_or("-o needs a value")?.clone()),
            "--mode" => {
                o.mode = match it.next().map(String::as_str) {
                    Some("rebuild") => Mode::Rebuild,
                    Some("logical") => Mode::Logical,
                    Some("asis") => Mode::AsIs,
                    _ => return Err("--mode rebuild|logical|asis".into()),
                }
            }
            "--no-schema" => o.schema = false,
            "--no-structure" => o.structure = false,
            "--no-indexes" => o.indexes = false,
            "--indexes-later" => o.index_timing = IndexTiming::Later,
            "--keep-cache" => o.clear_cache = false,
            "--bypass-startup" => o.bypass_startup = true,
            _ => return Err(format!("recover: unknown option {a:?}")),
        }
    }
    let src = Path::new(path);
    let name = src
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let out = match out {
        Some(o) => o,
        None => {
            // Not asked for by name: an earlier recovery there may be in use.
            let o = src.with_file_name(recover::output_name(&name));
            if o.exists() {
                return Err(format!("{}: already there, give -o", o.display()));
            }
            o.to_string_lossy().into_owned()
        }
    };
    if same_file(Path::new(&out), src) {
        return Err("recover: the output must not be the source file".into());
    }
    let bytes = read(path)?;
    let confirmation = o
        .needs_confirmation()
        .then_some(recover::CONFIRM_NO_ANALYSIS);
    // A failed as-is copy keeps the source locked for the session (MCP).
    thread_local!(static LOCKS: std::cell::RefCell<recover::Locks> = Default::default());
    match LOCKS.with(|l| l.borrow_mut().recover(&name, &bytes, &o)) {
        Ok((file, report)) => {
            write_atomic(Path::new(&out), &file).map_err(|e| format!("{out}: {e}"))?;
            recover::append_log(&mut RealFs, src, now(), &report.lines);
            Ok(json!({
                "saved": out, "pages": report.pages, "skipped": report.skipped.total(),
                "compacted": report.compacted, "alert": report.alert(),
                "confirmation": confirmation, "log": lines(&report.lines),
            }))
        }
        Err(e) => {
            recover::append_log(&mut RealFs, src, now(), &e.lines);
            Err(format!("{} ({}): {}", e.alert, e.code, recover::LOG_NAME))
        }
    }
}
