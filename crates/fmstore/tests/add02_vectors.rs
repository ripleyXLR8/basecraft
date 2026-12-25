//! ADD-02 v1.0 vectors (theme import), on files built through the API:
//! a source whose own theme became personal through `save_style_to_theme`
//! (LAY-04), and a target with only our default theme. `add02_summary`
//! prints them (`--nocapture`).
#![allow(clippy::panic)]

mod common;

use std::collections::BTreeMap;

use fmstore::header::Header;
use fmstore::layouts::{
    Bounds, DISPLAY_EDIT, NewKind, Place, add_object, create_layout, field_record, read_layouts,
};
use fmstore::scripts::FieldRef;
use fmstore::stream::FullKey;
use fmstore::tables::Author;
use fmstore::tables::collation_key;
use fmstore::themes::{
    ThemeDialog, import_themes, importable_themes, read_theme_catalogue, save_style_to_theme,
    set_local_bold,
};
use fmstore::tree::{ItemKey, build_items, scan_items};
use fmstore::update::Layout;
use fmstore::xmlcopy::fc03_timestamp;

type R = Result<(), String>;
type Items = BTreeMap<ItemKey, Vec<u8>>;

const WHO: Author<'static> = Author {
    user: "user1ab",
    account: "Admin",
};
const D1: u32 = 1_065_089;

fn st() -> Layout {
    Layout::default()
}

fn e<T, E: std::fmt::Debug>(r: Result<T, E>) -> Result<T, String> {
    r.map_err(|e| format!("{e:?}"))
}

fn check(ok: bool, what: impl FnOnce() -> String) -> R {
    if ok { Ok(()) } else { Err(what()) }
}

fn all(f: &[u8]) -> Result<Items, String> {
    Ok(e(scan_items(f))?.into_iter().collect())
}

fn val(f: &[u8], path: &[&[u8]]) -> Result<Option<Vec<u8>>, String> {
    let k: FullKey = path.iter().map(|s| s.to_vec()).collect();
    Ok(all(f)?.get(&ItemKey::value(k)).cloned())
}

/// A file with layout `P` and a field; returns it and the layout id.
fn file_with_layout() -> Result<(Vec<u8>, u32, u32), String> {
    let mut f = e(build_items(Header::new(0x1000), &[], st()))?;
    let l = e(create_layout(
        &mut f,
        "P",
        D1,
        NewKind::Form,
        true,
        None,
        WHO,
        st(),
    ))?;
    let b = Bounds {
        top: 120.0,
        left: 20.0,
        bottom: 140.0,
        right: 200.0,
    };
    let fr = FieldRef {
        occurrence: D1,
        field: 6,
    };
    let o = e(add_object(
        &mut f,
        l,
        field_record(b, fr, DISPLAY_EDIT, None),
        Place::Auto,
        WHO,
        st(),
    ))?;
    Ok((f, l, o))
}

/// `ThSrc`: theme 1 made personal by saving style `St1` into it.
fn source() -> Result<Vec<u8>, String> {
    let (mut f, l, o) = file_with_layout()?;
    e(set_local_bold(
        &mut f,
        l,
        o,
        Some(("Arial", "Arial-BoldMT")),
        WHO,
        st(),
    ))?;
    e(save_style_to_theme(&mut f, l, o, "St1", WHO, st()))?;
    Ok(f)
}

/// `ThTgt`: one theme (ours, not personal) and layout `P`.
fn target() -> Result<(Vec<u8>, u32), String> {
    let (f, l, _) = file_with_layout()?;
    Ok((f, l))
}

/// The items under `06/05/<id>`, re-rooted at the entry.
fn entry(f: &[u8], id: u8) -> Result<Items, String> {
    let at: FullKey = vec![vec![6], vec![5], vec![id]];
    Ok(all(f)?
        .into_iter()
        .filter(|(k, _)| k.full.starts_with(&at))
        .map(|(mut k, v)| {
            k.full.drain(..at.len());
            (k, v)
        })
        .collect())
}

fn key(path: &[&[u8]]) -> ItemKey {
    ItemKey::value(path.iter().map(|s| s.to_vec()).collect())
}

/// H03: only the source's personal theme is offered; nothing chosen is
/// refused; a non-personal theme is refused.
fn h03() -> R {
    let src = source()?;
    let (mut tgt, _) = target()?;
    let offered: Vec<u32> = e(importable_themes(&src))?.iter().map(|t| t.id).collect();
    check(offered == [1], || format!("offered {offered:?}"))?;
    let none = e(importable_themes(&tgt))?;
    check(none.is_empty(), || "target's theme offered".into())?;
    let before = tgt.clone();
    check(
        import_themes(&src, &mut tgt, &[], WHO, st()).is_err(),
        || "empty import accepted".into(),
    )?;
    let other = before.clone();
    check(
        import_themes(&other, &mut tgt, &[1], WHO, st()).is_err(),
        || "non-personal theme imported".into(),
    )?;
    check(tgt == before, || "a refused import changed the file".into())
}

/// H05: new number 2, every key copied, new `D8` and `FC03`.
fn h05() -> R {
    let src = source()?;
    let (mut tgt, _) = target()?;
    let new = e(import_themes(&src, &mut tgt, &[1], WHO, st()))?;
    check(new == [2], || format!("new ids {new:?}"))?;
    let a = entry(&src, 1)?;
    let b = entry(&tgt, 2)?;
    let (d8, fc03) = (key(&[&[0xD8]]), key(&[&[0xFC, 3]]));
    let strip = |m: &Items| -> Items {
        m.iter()
            .filter(|(k, _)| **k != d8 && **k != fc03)
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect()
    };
    check(strip(&a) == strip(&b), || "keys differ".into())?;
    for k in [
        &[0x0A][..],
        &[0x10],
        &[0x18],
        &[0x19],
        &[0xFC],
        &[0xFC, 1],
        &[0xFC, 2],
    ] {
        check(b.contains_key(&key(&[k])), || format!("{k:02X?} missing"))?;
    }
    let (sd8, td8) = (a.get(&d8), b.get(&d8));
    check(td8.is_some_and(|v| v.len() == 16) && sd8 != td8, || {
        format!("D8 {sd8:?} -> {td8:?}")
    })?;
    let ts = b.get(&fc03).and_then(|v| fc03_timestamp(v));
    check(ts.as_deref().is_some_and(|t| t >= "2026"), || {
        format!("FC03 {:?}", b.get(&fc03))
    })?;
    let s = e(read_theme_catalogue(&src))?
        .remove(&1)
        .ok_or("no source")?;
    let t = e(read_theme_catalogue(&tgt))?
        .remove(&2)
        .ok_or("no target")?;
    check(
        t.id == 2 && t.personal() && fmstore::themes::Theme { id: 2, ..s } == t,
        || format!("{t:?}"),
    )
}

/// The name index `06/01/01`, `04` and `00`.
fn name_index() -> R {
    let src = source()?;
    let (mut tgt, _) = target()?;
    e(import_themes(&src, &mut tgt, &[1], WHO, st()))?;
    let t = e(read_theme_catalogue(&tgt))?
        .remove(&2)
        .ok_or("no theme")?;
    let nk = collation_key(&t.internal_id).0;
    let idx = val(&tgt, &[&[6], &[1], &[1], &nk])?;
    check(idx == Some(vec![1, 2]), || format!("index {idx:?}"))?;
    let last = val(&tgt, &[&[6], &[1], &[4]])?;
    check(last == Some(vec![0, 0, 0, 2]), || format!("04 {last:?}"))?;
    let count = val(&tgt, &[&[6], &[1], &[0]])?;
    check(count == Some(vec![1, 2]), || format!("00 {count:?}"))
}

/// H04: import, then *Annuler*: nothing added.
fn h04() -> R {
    let src = source()?;
    let (tgt, _) = target()?;
    let mut d = ThemeDialog::begin(&tgt, Some(1));
    e(d.import(&src, &[1], WHO, st()))?;
    check(e(read_theme_catalogue(&d.work))?.len() == 2, || {
        "not imported in the dialog".into()
    })?;
    let before = tgt.clone();
    d.cancel();
    check(tgt == before, || "target changed".into())?;
    check(e(read_theme_catalogue(&tgt))?.len() == 1, || {
        "theme kept".into()
    })
}

/// H05 (dialog): import, then *OK*: the theme is kept and applied.
fn commit() -> R {
    let src = source()?;
    let (mut tgt, l) = target()?;
    let mut d = ThemeDialog::begin(&tgt, Some(1));
    e(d.import(&src, &[1], WHO, st()))?;
    check(d.selected == Some(2), || format!("{:?}", d.selected))?;
    e(d.commit(&mut tgt, Some(l), WHO, st()))?;
    check(e(read_theme_catalogue(&tgt))?.len() == 2, || {
        "not kept".into()
    })?;
    let th = e(read_layouts(&tgt))?.remove(&l).and_then(|x| x.theme);
    check(th == Some(2), || format!("layout theme {th:?}"))
}

type Vector = (&'static str, fn() -> R);

const ADD02: [Vector; 5] = [
    ("H03", h03),
    ("H05", h05),
    ("name index", name_index),
    ("H04", h04),
    ("H05 commit", commit),
];

#[test]
fn add02_summary() {
    let mut t = common::Tally::default();
    for (id, f) in ADD02 {
        let r = f();
        t.check(id, r.is_ok(), || r.err().unwrap_or_default());
    }
    if let (Ok(src), Ok((mut tgt, _))) = (source(), target())
        && let Ok(new) = import_themes(&src, &mut tgt, &[1], WHO, st())
        && let Ok(th) = read_theme_catalogue(&tgt)
    {
        for t in th.values() {
            println!(
                "  target theme {}: {} / {} / {} / personal {} (new {:?})",
                t.id,
                t.name,
                t.family,
                t.internal_id,
                t.personal(),
                new
            );
        }
    }
    t.skip("H01 / H02: dialog buttons and the user Themes folder, no file effect");
    t.skip("0E / 16 / 17 copied byte for byte: FileMaker re-serialises them (🔸)");
    t.skip("theme packages: Claris format not specified; no BaseCraft format defined");
    t.report("ADD-02");
}
