//! cal01's vector tables (CAL-10a, CAL-10b, CAL-12, CAL-17: columns group,
//! id, locale, expression, text, error) through calc's public
//! `evaluate_with_code`: calc runs some of these functions itself.

use calc::MemoryContext;

const TABLES: [&str; 4] = [
    include_str!("../../cal01/tests/cal10a.tsv"),
    include_str!("../../cal01/tests/cal10b.tsv"),
    include_str!("../../cal01/tests/cal12.tsv"),
    include_str!("../../cal01/tests/cal17.tsv"),
];

/// Refused when the text is read as a new formula, which is how the spec
/// ran every row; a stored formula was checked at entry.
const AT_ENTRY: [&str; 2] = ["EV15", "WH04"];
/// `Random`: cal12.rs checks properties of these.
const RANDOM: [&str; 3] = ["RN04", "RN05", "RN07"];

/// The visible text, with the tables' marks for return, line feed and tab;
/// a lone surrogate shows as `�`.
fn visible(t: &str) -> String {
    t.chars()
        .map(|c| match c {
            '\r' => '⏎',
            '\n' => '␊',
            '\t' => '⇥',
            c if (0x10_F800..=0x10_FFFF).contains(&(c as u32)) => '\u{FFFD}',
            c => c,
        })
        .collect()
}

#[test]
fn cal01_tables_through_calc() {
    let (mut run, mut failed) = (0, Vec::new());
    for row in TABLES.iter().flat_map(|t| t.lines().skip(1)) {
        let cols: Vec<&str> = row.split('\t').collect();
        let [_, id, locale @ ("fr" | "en"), src, text, error] = cols[..] else {
            continue; // `s17`: needs that file
        };
        if RANDOM.contains(&id) {
            continue;
        }
        let quoted;
        let src = if AT_ENTRY.contains(&id) {
            let text = src.replace('\\', "\\\\").replace('"', "\\\"");
            quoted = format!("Evaluate(\"{text}\")");
            &quoted
        } else {
            src
        };
        // The whole expression fails, which `EvaluationError` cannot catch.
        let error = if error == "fail" { "1200" } else { error };
        let locale = if locale == "fr" {
            fmlocale::fr_fr()
        } else {
            fmlocale::en_us()
        };
        let mut ctx = MemoryContext {
            locale,
            ..Default::default()
        };
        let got = match calc::evaluate_with_code(src, &mut ctx) {
            Ok((v, code)) => (visible(&v.to_text()), code.to_string()),
            Err(e) => ("?".to_string(), e.code.to_string()),
        };
        run += 1;
        if (got.0.as_str(), got.1.as_str()) != (text, error) {
            failed.push(format!("{id} {src}: got {got:?}, not {text:?} {error}"));
        }
    }
    assert!(run > 1000, "{run} rows");
    assert!(
        failed.is_empty(),
        "{} of {run}:\n{}",
        failed.len(),
        failed.join("\n")
    );
}

/// CAL-01's syntax, variable and operator rows (§3.1, §3.2) in calc's own
/// parser; the FD rows need that file's fields.
#[test]
fn cal01_syntax_through_calc() {
    let mut failed = Vec::new();
    for row in include_str!("../../cal01/tests/vectors.tsv").lines() {
        let cols: Vec<&str> = row.split('\t').collect();
        let ["3.1" | "3.2", id, locale, src, expected, _] = cols[..] else {
            continue;
        };
        // `1 != 2`: 102 needs the file's fields when it is read.
        if id.starts_with("FD") || id == "OP31" {
            continue;
        }
        let mut ctx = MemoryContext {
            locale: if locale == "fr" {
                fmlocale::fr_fr()
            } else {
                fmlocale::en_us()
            },
            flags: [("foundcount".to_string(), calc::Value::int(1))].into(),
            ..Default::default()
        };
        let got = match calc::evaluate_with_code(src, &mut ctx) {
            Ok((v, 0)) if v.to_text().is_empty() => "(empty)".to_string(),
            Ok((v, 0)) => v.to_text(),
            Ok((_, code)) => format!("error {code}"),
            Err(e) => format!("error {}", e.code),
        };
        if got != expected {
            failed.push(format!("{id} [{locale}] {src}: got {got}, not {expected}"));
        }
    }
    assert!(failed.is_empty(), "{}", failed.join("\n"));
}
