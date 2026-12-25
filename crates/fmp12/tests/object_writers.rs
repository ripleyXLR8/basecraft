//! Layout object writing (LAY-02 v1.9 §2.10, LAY-01 v1.5 §2.3) through
//! `fmp12::save::save_layouts` on copies of the repo fixtures (and, when
//! installed, the FileMaker starter templates, read in memory): a field and
//! a text added, an object moved, one resized, one deleted; the file
//! reopened and read back with `fmstore`'s reader. With `OBJ_DUMP=<dir>`
//! each result is also summarised into `<dir>/<name>.txt` (to compare two
//! writers).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::path::PathBuf;

use fmp12::layouts::{Bounds, Layout, LayoutObject};
use fmstore::layouts::{OBJ_FIELD, OBJ_TEXT, read_layouts, read_objects};

const FIXTURES: [(&str, &[u8]); 2] = [
    ("blank", include_bytes!("../assets/blank.fmp12")),
    ("charts", include_bytes!("fixtures/charts.fmp12")),
];

/// The first layout with parts, preferring one with a top-level field.
fn pick(ls: &[Layout]) -> Option<usize> {
    let usable = |l: &Layout| l.is_layout() && !l.parts.is_empty();
    ls.iter()
        .position(|l| usable(l) && l.objects.iter().any(|o| o.kind == 1 && o.parent.is_none()))
        .or_else(|| ls.iter().position(usable))
}

fn at(top: f64, left: f64, h: f64, w: f64) -> Bounds {
    Bounds {
        top,
        left,
        bottom: top + h,
        right: left + w,
    }
}

struct Edits {
    layout: u32,
    field: u64,
    text: u64,
    moved: Option<(u64, Bounds)>,
    resized: Option<(u64, Bounds)>,
    deleted: Option<u64>,
}

/// Adds a field (a copy of the first one, else one on the layout's
/// occurrence) and a text; moves the first top-level object without
/// contents, resizes the next, deletes the last.
fn edit(l: &mut Layout) -> Edits {
    let next = l.objects.iter().map(|o| o.id).max().unwrap_or(0) + 1;
    // Picked in id order (the list is front to back).
    let mut by_id: Vec<LayoutObject> = l.objects.clone();
    by_id.sort_by_key(|o| o.id);
    let proto = by_id
        .iter()
        .find(|o| o.kind == 1 && o.parent.is_none())
        .cloned()
        .unwrap_or_else(|| LayoutObject {
            kind: 1,
            field: Some((l.table_occurrence, 1, 1)),
            ..Default::default()
        });
    let body = l.parts.iter().find(|p| p.kind == 4).unwrap_or(&l.parts[0]);
    let top = body.top + 4.0;
    let field = LayoutObject {
        id: next,
        bounds: at(top, 600.0, 22.0, 120.0),
        name: "cn 2".into(),
        label_key: None,
        triggers: vec![],
        ..proto
    };
    let text = LayoutObject {
        id: next + 1,
        kind: 2,
        bounds: at(top + 30.0, 600.0, 20.0, 80.0),
        text: Some("Hello".into()),
        style_raw: l
            .objects
            .iter()
            .find(|o| o.kind == 2)
            .map(|o| o.style_raw.clone())
            .unwrap_or_default(),
        ..Default::default()
    };
    let tops: Vec<u64> = by_id
        .iter()
        .filter(|o| o.parent.is_none() && !l.objects.iter().any(|c| c.parent == Some(o.id)))
        .filter(|o| o.chart.is_none())
        .map(|o| o.id)
        .collect();
    let (m, r, d) = match tops.as_slice() {
        [m, r, .., d] => (Some(*m), Some(*r), Some(*d)),
        _ => (None, None, None),
    };
    let (mut moved, mut resized) = (None, None);
    for o in &mut l.objects {
        if Some(o.id) == m {
            o.bounds.top += 10.0;
            o.bounds.bottom += 10.0;
            o.bounds.left += 5.0;
            o.bounds.right += 5.0;
            moved = Some((o.id, o.bounds.clone()));
        } else if Some(o.id) == r {
            o.bounds.bottom += 7.0;
            o.bounds.right += 7.0;
            resized = Some((o.id, o.bounds.clone()));
        }
    }
    if let Some(d) = d {
        l.objects.retain(|o| o.id != d);
        l.tab_order.retain(|&i| i != d);
    }
    l.objects.insert(0, text);
    l.objects.insert(0, field);
    Edits {
        layout: l.id,
        field: next,
        text: next + 1,
        moved,
        resized,
        deleted: d,
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect()
}

/// What the writers are compared on: the layout's stacking order, objects
/// (kind, bounds, text, name), part lists, tab order, `05/00`, and the
/// raw `0A`, `08` and field-index entries.
fn summary(bytes: &[u8], l: u32) -> String {
    let mut s = String::new();
    let o = read_objects(bytes, l).unwrap();
    writeln!(s, "stacking {:?}", o.stacking).unwrap();
    writeln!(s, "last {:?}", o.last_id).unwrap();
    writeln!(s, "tab {:?}", o.tab_order).unwrap();
    for x in &o.objects {
        let b = x.bounds.map(|b| (b.top, b.left, b.bottom, b.right));
        writeln!(
            s,
            "obj {} kind {} {:?} text {:?} name {:?} styled {} format {}",
            x.id,
            x.kind,
            b,
            x.text,
            x.name,
            x.styled.is_some(),
            x.format.as_ref().map_or(0, Vec::len),
        )
        .unwrap();
    }
    let parts = read_layouts(bytes).unwrap()[&l].parts.clone().unwrap();
    for (i, p) in parts.iter().enumerate() {
        let h = p.height();
        writeln!(s, "part {} {:?} {h:?} {:?}", i + 1, p.kind(), p.objects).unwrap();
    }
    let key = fmstore::tables::key_number(l).unwrap();
    for (k, v) in fmstore::tree::scan_items(bytes).unwrap() {
        let f = &k.full;
        let mine = f.len() >= 4 && f[0] == [4] && f[1] == [5] && f[2] == key;
        if mine
            && k.kind == fmstore::tree::ItemKind::Value
            && matches!(f[3].as_slice(), [0x0A] | [0x08] | [0x01])
        {
            let path: Vec<String> = f[3..].iter().map(|x| hex(x)).collect();
            writeln!(s, "idx {} = {}", path.join("/"), hex(&v)).unwrap();
        }
    }
    s
}

fn spatial_ids(bytes: &[u8], l: u32) -> BTreeSet<u32> {
    let key = fmstore::tables::key_number(l).unwrap();
    fmstore::tree::scan_items(bytes)
        .unwrap()
        .into_iter()
        .filter(|(k, _)| {
            k.full.len() == 5
                && k.full[..3] == [vec![4], vec![5], key.clone()]
                && k.full[3] == [0x0A]
        })
        .filter_map(|(_, v)| fmstore::tables::parse_id_value(v.get(2..v.len().checked_sub(5)?)?))
        .collect()
}

fn check(name: &str, bytes: &[u8]) {
    let file = fmp12::File::from_bytes(bytes.to_vec()).unwrap();
    let mut ls = fmp12::layouts::layouts(&file).unwrap();
    let Some(i) = pick(&ls) else {
        panic!("{name}: no layout with parts");
    };
    let x = edit(&mut ls[i]);
    let out = fmp12::save::save_layouts(&file, &ls).unwrap();
    let l = x.layout;
    if let Some(dir) = std::env::var_os("OBJ_DUMP") {
        let p = std::path::Path::new(&dir).join(format!("{name}.txt"));
        std::fs::write(p, summary(&out, l)).unwrap();
    }
    // Reopened, read with fmstore.
    let back = fmp12::File::from_bytes(out.clone()).unwrap();
    let o = read_objects(&out, l).unwrap();
    let id = |n: u64| u32::try_from(n).unwrap();
    let f = o.get(id(x.field)).expect("new field");
    assert_eq!(f.kind, OBJ_FIELD, "{name}");
    assert_eq!(f.name.as_deref(), Some("cn 2"), "{name}");
    let t = o.get(id(x.text)).expect("new text");
    let got = (t.kind, t.text.as_deref());
    assert_eq!(got, (OBJ_TEXT, Some("Hello")), "{name}");
    assert!(
        o.last_id >= Some(id(x.text)),
        "{name}: 05/00 {:?}",
        o.last_id
    );
    let (fi, ti) = (id(x.field), id(x.text));
    assert!(
        o.stacking.contains(&fi) && o.stacking.contains(&ti),
        "{name}"
    );
    assert!(o.tab_order.contains(&fi), "{name}: tab order");
    assert!(spatial_ids(&out, l).contains(&fi), "{name}: 0A");
    let parts = read_layouts(&out).unwrap()[&l].parts.clone().unwrap();
    let listed: Vec<u32> = parts.iter().flat_map(|p| p.objects.clone()).collect();
    assert!(
        listed.contains(&fi) && listed.contains(&ti),
        "{name}: parts"
    );
    for (oid, b) in [x.moved.clone(), x.resized.clone()].into_iter().flatten() {
        let g = o.get(id(oid)).and_then(|o| o.bounds).unwrap();
        let got = (g.top, g.left, g.bottom, g.right);
        assert_eq!(got, (b.top, b.left, b.bottom, b.right), "{name}");
    }
    if let Some(d) = x.deleted.map(id) {
        assert!(
            o.get(d).is_none() && !o.stacking.contains(&d),
            "{name}: deleted"
        );
        assert!(
            !listed.contains(&d) && !o.tab_order.contains(&d),
            "{name}: deleted"
        );
        assert!(!spatial_ids(&out, l).contains(&d), "{name}: deleted 0A");
        assert!(o.field_index.iter().all(|e| e.object != d), "{name}: index");
    }
    // The app's reader sees the same layout.
    let again = fmp12::layouts::layouts(&back).unwrap();
    let a = again.iter().find(|a| a.id == l).unwrap();
    let touched = [
        Some(x.field),
        Some(x.text),
        x.moved.map(|m| m.0),
        x.resized.map(|m| m.0),
    ];
    for n in touched.into_iter().flatten() {
        let p = a.objects.iter().find(|o| o.id == n).unwrap();
        let q = ls[i].objects.iter().find(|o| o.id == n).unwrap();
        let (pk, qk) = ((p.kind, &p.bounds, &p.text), (q.kind, &q.bounds, &q.text));
        assert_eq!(pk, qk, "{name} {n}");
    }
    // Saving the layouts as read changes nothing.
    let same = fmp12::save::save_layouts(&back, &again).unwrap();
    assert!(same == out, "{name}: a second save changed the file");
}

#[test]
fn add_move_resize_delete_on_fixtures() {
    for (name, bytes) in FIXTURES {
        check(name, bytes);
    }
}

/// Objects written out of id order (what a new container holds comes after
/// the other new objects) keep `05/00` at the highest id: with a
/// lower one FileMaker 26's Recover resets the layout and warns not to use
/// the recovered file, and its next new object would take an id in use.
#[test]
fn last_object_id_is_the_highest() {
    let (name, bytes) = FIXTURES[0];
    let file = fmp12::File::from_bytes(bytes.to_vec()).unwrap();
    let mut ls = fmp12::layouts::layouts(&file).unwrap();
    let i = pick(&ls).unwrap();
    let x = edit(&mut ls[i]);
    let (to, portal) = (ls[i].table_occurrence, x.text + 1);
    let o = ls[i].objects.iter_mut().find(|o| o.id == x.field).unwrap();
    o.parent = Some(portal);
    let bounds = at(o.bounds.top - 2.0, o.bounds.left - 2.0, 60.0, 200.0);
    ls[i].objects.push(LayoutObject {
        id: portal,
        kind: fmp12::layouts::kind::PORTAL,
        portal: Some((to, 1, 1)),
        bounds,
        ..Default::default()
    });
    let out = fmp12::save::save_layouts(&file, &ls).unwrap();
    let o = read_objects(&out, x.layout).unwrap();
    assert_eq!(o.last_id, o.objects.iter().map(|o| o.id).max(), "{name}");
}

fn template_files() -> Vec<PathBuf> {
    let dir = std::env::var_os("FMP12_TEMPLATES")
        .map(PathBuf::from)
        .unwrap_or_else(|| r"C:\Program Files\FileMaker\FileMaker Pro\DynamicTemplates".into());
    let mut out = Vec::new();
    for t in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        for f in std::fs::read_dir(t.path()).into_iter().flatten().flatten() {
            if f.path().extension().is_some_and(|e| e == "fmp12") {
                out.push(f.path());
            }
        }
    }
    out.sort();
    out
}

/// The same on every installed starter template (skipped without them).
#[test]
fn add_move_resize_delete_on_templates() {
    let mut failed = vec![];
    for p in template_files() {
        let dir = p.parent().and_then(|d| d.file_name()).unwrap();
        let name = format!(
            "{}_{}",
            dir.to_string_lossy(),
            p.file_stem().unwrap().to_string_lossy()
        );
        let bytes = std::fs::read(&p).unwrap();
        if std::panic::catch_unwind(|| check(&name, &bytes)).is_err() {
            failed.push(name);
        }
    }
    assert!(failed.is_empty(), "{failed:?}");
}
