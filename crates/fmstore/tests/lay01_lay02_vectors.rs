//! LAY-01 v1.3 and LAY-02 v1.2 vectors: the tagged-block samples,
//! the test file `lay` (§3: `fnd`, `L2`…`L5`, a separator, a folder)
//! rebuilt through the API (Y01–Y03), `L5`'s nine parts, the theme
//! catalog, and LAY-02's `fnd` and `L5` objects (O01–O05). `lay01_summary`
//! and `lay02_summary` print them (`--nocapture`).
#![allow(clippy::panic)]

mod common;

use std::collections::BTreeMap;

use fmstore::header::Header;
use fmstore::layouts::{
    Block, Bounds, CharStyle, DISPLAY_CALENDAR, DISPLAY_CHECKBOX, DISPLAY_DROPDOWN, DISPLAY_EDIT,
    DISPLAY_POPUP, DISPLAY_RADIO, IN_PORTAL, Kind, NewKind, NewObject, OBJ_BUTTON, OBJ_FIELD,
    OBJ_FLAGS, OBJ_LINE, OBJ_PORTAL, OBJ_RECTANGLE, OBJ_TEXT, ObjectEdit, PART_BODY, Part, Place,
    STYLE_ALL, StyledText, TreeNode, Value, add_object, button_record, create_layout,
    create_layout_folder, create_layout_separator, delete_objects, edit_objects, field_record,
    layout_number, portal_record, read_layout_header, read_layout_list, read_layout_tree,
    read_layouts, read_objects, read_themes, set_layout_theme, set_layout_width, set_object_bounds,
    set_parts, shape_record, text_record,
};
use fmstore::scripts::{Calc, FieldRef, GoTo, ObjRef, SortEntry, go_to_record, perform_script};
use fmstore::stream::FullKey;
use fmstore::tables::Author;
use fmstore::tree::{ItemKey, build_items, scan_items};
use fmstore::update::Layout;

type R = Result<(), String>;

const WHO: Author<'static> = Author {
    user: "user1ab",
    account: "Admin",
};
const D1: u32 = 1_065_089;
const D2: u32 = 1_065_090;
const D3: u32 = 1_065_091;

fn e<T, E: std::fmt::Debug>(r: Result<T, E>) -> Result<T, String> {
    r.map_err(|e| format!("{e:?}"))
}

fn hex(s: &str) -> Vec<u8> {
    let h: String = s.split_whitespace().collect();
    (0..h.len() / 2)
        .map(|i| u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap_or(0))
        .collect()
}

fn x(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02X}")).collect()
}

fn p(s: &str) -> FullKey {
    s.split('/').map(hex).collect()
}

fn val(f: &[u8], s: &str) -> Result<Option<Vec<u8>>, String> {
    Ok(e(scan_items(f))?
        .into_iter()
        .collect::<BTreeMap<_, _>>()
        .get(&ItemKey::value(p(s)))
        .cloned())
}

fn is(f: &[u8], path: &str, want: Option<&str>) -> R {
    let got = val(f, path)?;
    match got == want.map(hex) {
        true => Ok(()),
        false => Err(format!(
            "{path}: {:?}, want {want:?}",
            got.as_deref().map(x)
        )),
    }
}

fn check(ok: bool, what: impl FnOnce() -> String) -> R {
    if ok { Ok(()) } else { Err(what()) }
}

fn lay() -> Layout {
    Layout::default()
}

fn empty() -> Result<Vec<u8>, String> {
    e(build_items(Header::new(0x1000), &[], lay()))
}

// ------------------------------------------------------------ tagged blocks

/// Decodes `h`, re-encodes it exactly, returns the block.
fn rt(h: &str) -> Result<Block, String> {
    let b = Block::decode(&hex(h)).ok_or(format!("{h}: no block"))?;
    check(b.encode() == hex(h), || format!("{h}: {}", x(&b.encode())))?;
    Ok(b)
}

fn tagged() -> R {
    check(rt("08 0C")?.int(1) == Some(12), || "08 0C".into())?;
    for (h, occ) in [
        ("10 81 81 41", D1),
        ("10 82 81 41", D2),
        ("10 83 81 41", D3),
    ] {
        check(rt(h)?.int(2) == Some(u64::from(occ)), || h.into())?;
    }
    let f = format!("21 {}", x(&110f64.to_le_bytes()));
    check(rt(&f)?.float(4) == Some(110.0), || f.clone())?;
    // Fields 10 / 11: `18` + a small integer, nested.
    let n = rt("52 02 18 05")?;
    check(n.block(10).and_then(|b| b.int(3)) == Some(5), || {
        "52".into()
    })?;
    // Repeats and unknown kinds of values are kept in order.
    let r = rt("08 01 08 02 12 03 61 62 63 08 03")?;
    check(r.all(1).count() == 3 && r.bytes(2) == Some(b"abc"), || {
        format!("{r:?}")
    })?;
    // v1.3: tags are varints. Field 16 of kind 2 is 130 = `82 01`.
    let t = rt("82 01 02 08 00")?;
    check(t.block(16).and_then(|b| b.int(1)) == Some(0), || {
        "82 01".into()
    })?;
    let mut big = Block::default();
    big.0.push((40, Value::Int(1)));
    check(big.encode() == hex("C0 02 01"), || x(&big.encode()))?;
    // Refused: a padded varint, kind 3, a short float, a long length.
    for bad in ["08 80 00", "0B 00", "21 00 00", "12 05 00"] {
        check(Block::decode(&hex(bad)).is_none(), || bad.into())?;
    }
    Ok(())
}

// ------------------------------------------------------------ the file `lay`

/// `lay` (§3): fnd, L2 (hidden), L3, L4, separator, folder D1 + end, L5.
fn lay_file() -> Result<Vec<u8>, String> {
    let mut f = empty()?;
    let l = lay();
    e(create_layout(
        &mut f,
        "fnd",
        D1,
        NewKind::Form,
        true,
        None,
        WHO,
        l,
    ))?;
    e(create_layout(
        &mut f,
        "L2",
        D2,
        NewKind::Form,
        false,
        None,
        WHO,
        l,
    ))?;
    e(create_layout(
        &mut f,
        "L3",
        D1,
        NewKind::List,
        true,
        None,
        WHO,
        l,
    ))?;
    e(create_layout(
        &mut f,
        "L4",
        D3,
        NewKind::Table,
        true,
        None,
        WHO,
        l,
    ))?;
    e(create_layout_separator(&mut f, None, WHO, l))?;
    e(create_layout_folder(&mut f, "D1", None, WHO, l))?;
    e(create_layout(
        &mut f,
        "L5",
        D1,
        NewKind::Form,
        true,
        None,
        WHO,
        l,
    ))?;
    Ok(f)
}

fn y01() -> R {
    let f = lay_file()?;
    let all = e(read_layouts(&f))?;
    let mut log = vec![];
    for id in [1, 2, 3, 4, 8] {
        let l = &all[&id];
        let n = e(layout_number(&f, id))?.unwrap_or(0);
        let occ = match l.occurrence() {
            Some(D1) => "fnd",
            Some(D2) => "C",
            Some(D3) => "D",
            _ => "?",
        };
        log.push(format!("{}={n}/{}/{occ}/0", l.name, l.name));
    }
    let list = e(read_layout_list(&f))?;
    let names: Vec<&str> = list.iter().map(|l| l.1.as_str()).collect();
    let ids: Vec<String> = list.iter().map(|l| l.0.to_string()).collect();
    let got = format!(
        "{}; count={} names={} ids={}",
        log.join(";"),
        list.len(),
        names.join(","),
        ids.join(",")
    );
    let want = "fnd=1/fnd/fnd/0;L2=2/L2/C/0;L3=3/L3/fnd/0;L4=4/L4/D/0;L5=6/L5/fnd/0; count=6 names=fnd,L2,L3,L4,-,L5 ids=1,2,3,4,5,8";
    check(got == want, || got.clone())?;
    check(!all[&2].in_menu() && all[&1].in_menu(), || {
        "L2 hidden".into()
    })
}

fn y02() -> R {
    let f = lay_file()?;
    is(&f, "04/01/00", Some("01 08"))?;
    is(&f, "04/01/04", Some("00000008"))?;
    for i in 1..=8u32 {
        is(
            &f,
            &format!("04/01/03/{i:08X}"),
            Some(&format!("01 {i:02X}")),
        )?;
    }
    is(&f, "04/01/07/05/10", Some("77"))?;
    is(
        &f,
        "04/01/07/06/10",
        Some(&x(&"D1".bytes().map(|b| b ^ 0x5A).collect::<Vec<_>>())),
    )?;
    is(&f, "04/01/07/06/F0", Some("0000000000000001"))?;
    is(&f, "04/01/07/07/10", Some("7777"))?;
    is(&f, "04/01/07/07/F0", Some("0000000000000002"))?;
    is(&f, "04/01/07/02/F0", Some("0000000000000008"))?;
    is(&f, "04/05/02/F0", Some("0000000000000008"))?;
    is(&f, "04/01/20", Some("04"))?;
    // Field 2 of the property block, in the entry and the summary.
    for (id, occ) in [(1, "818141"), (2, "828141"), (4, "838141"), (8, "818141")] {
        for at in [
            format!("04/05/{id:02X}/02"),
            format!("04/01/07/{id:02X}/02"),
        ] {
            let v = val(&f, &at)?.unwrap_or_default();
            check(x(&v).starts_with(&format!("10{occ}")), || {
                format!("{at}: {}", x(&v))
            })?;
        }
    }
    let h = e(read_layout_header(&f))?;
    check(
        h.last_id == Some(8) && h.count == 8 && h.summaries[&6].f0 == 1,
        || format!("{h:?}"),
    )?;
    let tree = e(read_layout_tree(&f))?;
    let want = vec![
        TreeNode::Layout(1),
        TreeNode::Layout(2),
        TreeNode::Layout(3),
        TreeNode::Layout(4),
        TreeNode::Separator(5),
        TreeNode::Folder {
            id: 6,
            end: Some(7),
            children: vec![],
        },
        TreeNode::Layout(8),
    ];
    check(tree == want, || format!("{tree:?}"))?;
    let all = e(read_layouts(&f))?;
    let kinds: Vec<Kind> = all.values().map(|l| l.kind()).collect();
    check(
        kinds
            == [
                Kind::Layout,
                Kind::Layout,
                Kind::Layout,
                Kind::Layout,
                Kind::Separator,
                Kind::Folder,
                Kind::FolderEnd,
                Kind::Layout,
            ],
        || format!("{kinds:?}"),
    )
}

fn spans(parts: &[Part]) -> Vec<(u64, f64, f64)> {
    parts
        .iter()
        .map(|p| {
            (
                p.kind().unwrap_or(99),
                p.top().unwrap_or(-1.0),
                p.height().unwrap_or(-1.0),
            )
        })
        .collect()
}

fn y03_defaults() -> R {
    let f = lay_file()?;
    let all = e(read_layouts(&f))?;
    let types = |id: u32| -> Vec<u64> {
        all[&id]
            .parts
            .iter()
            .flatten()
            .filter_map(Part::kind)
            .collect()
    };
    check(types(2) == [12, 4], || format!("{:?}", types(2)))?;
    check(types(3) == [12, 4, 7], || format!("{:?}", types(3)))?;
    check(types(4) == [12, 1, 4, 7, 13], || format!("{:?}", types(4)))?;
    let form = spans(all[&1].parts.as_deref().unwrap_or(&[]));
    check(form == [(12, 0.0, 110.0), (4, 110.0, 658.0)], || {
        format!("{form:?}")
    })?;
    let list = spans(all[&3].parts.as_deref().unwrap_or(&[]));
    check(
        list == [(12, 0.0, 110.0), (4, 110.0, 48.0), (7, 158.0, 22.0)],
        || format!("{list:?}"),
    )?;
    // v1.3: the table layout `L4`.
    let table = spans(all[&4].parts.as_deref().unwrap_or(&[]));
    check(
        table
            == [
                (12, 0.0, 110.0),
                (1, 110.0, 110.0),
                (4, 220.0, 504.0),
                (7, 724.0, 22.0),
                (13, 746.0, 22.0),
            ],
        || format!("{table:?}"),
    )?;
    // `03/00` = `01` + count; a part block is `08 <type> 10 00 18 00 21 … 29 …`.
    is(&f, "04/05/03/03/00", Some("01 03"))?;
    let body = format!(
        "08 04 10 00 18 00 21 {} 29 {}",
        x(&110f64.to_le_bytes()),
        x(&48f64.to_le_bytes())
    );
    is(&f, "04/05/03/03/02/02", Some(&body))?;
    is(&f, "04/05/03/03/02/07", Some("00000000"))?;
    is(&f, "04/05/03/0B", Some("0101"))
}

/// L5 after *Modèles › Eléments…* (§2.3).
fn l5_parts() -> Result<Vec<Part>, String> {
    let rows: [(u64, f64, f64); 9] = [
        (12, 0.0, 110.0),
        (0, 110.0, 22.0),
        (1, 132.0, 110.0),
        (2, 242.0, 22.0),
        (4, 264.0, 658.0),
        (5, 922.0, 22.0),
        (7, 944.0, 22.0),
        (8, 966.0, 22.0),
        (13, 988.0, 22.0),
    ];
    rows.iter()
        .map(|&(k, t, h)| {
            let p = Part::new(k, t, h);
            if k == 5 {
                p.with_sort_field(FieldRef {
                    occurrence: D1,
                    field: 6,
                })
                .ok_or("sort field".to_string())
            } else {
                Ok(p)
            }
        })
        .collect()
}

fn lay_with_l5() -> Result<Vec<u8>, String> {
    let mut f = lay_file()?;
    e(set_parts(&mut f, 8, &l5_parts()?, WHO, lay()))?;
    Ok(f)
}

fn y03_l5() -> R {
    let f = lay_with_l5()?;
    let parts = e(read_layouts(&f))?[&8].parts.clone().unwrap_or_default();
    let got = spans(&parts);
    let want: Vec<_> = spans(&l5_parts()?);
    check(got == want && got.len() == 9, || format!("{got:?}"))?;
    for w in got.windows(2) {
        check(w[0].1 + w[0].2 == w[1].1, || format!("gap at {w:?}"))?;
    }
    let sort = parts[5].sort_field();
    check(
        sort == Some(FieldRef {
            occurrence: D1,
            field: 6,
        }),
        || format!("{sort:?}"),
    )?;
    check(
        parts[5].block.bytes(6) == Some(&hex("08 07 00 03 D00001 01 06")[..]),
        || "sort bytes".into(),
    )?;
    check(e(read_layouts(&f))?[&8].height() == Some(1010.0), || {
        "height".into()
    })?;
    // Every stored part block re-encodes byte for byte.
    for n in 1..=9u32 {
        let v = val(&f, &format!("04/05/08/03/{n:02X}/02"))?.unwrap_or_default();
        let b = Block::decode(&v).ok_or("decode")?;
        check(b.encode() == v, || format!("part {n}"))?;
    }
    is(&f, "04/05/08/03/00", Some("01 09"))
}

fn folder_placement() -> R {
    let mut f = lay_file()?;
    let id = e(create_layout(
        &mut f,
        "in",
        D1,
        NewKind::Form,
        true,
        Some(6),
        WHO,
        lay(),
    ))?;
    let tree = e(read_layout_tree(&f))?;
    let inside = tree.iter().any(|n| {
        matches!(n, TreeNode::Folder { id: 6, children, .. } if children == &[TreeNode::Layout(id)])
    });
    check(inside, || format!("{tree:?}"))?;
    // Folders are not counted: L5 stays 6, the new one is 6 before it.
    check(
        e(layout_number(&f, id))? == Some(6) && e(layout_number(&f, 8))? == Some(7),
        || "numbers".into(),
    )?;
    let bad = create_layout(&mut f, "x", D1, NewKind::Form, true, Some(1), WHO, lay());
    check(bad.is_err(), || "a layout is not a folder".into())
}

fn themes() -> R {
    let name = "com.filemaker.theme.apex_blue";
    let text: Vec<u8> = name.bytes().map(|b| b ^ 0x5A).collect();
    let items = vec![(ItemKey::value(p("06/05/01/10")), text)];
    let f = e(build_items(Header::new(0x1000), &items, lay()))?;
    let t = e(read_themes(&f))?;
    check(t.get(&1).map(String::as_str) == Some(name), || {
        format!("{t:?}")
    })
}

fn errors() -> R {
    let mut f = lay_file()?;
    let r = create_layout(&mut f, "", D1, NewKind::Form, true, None, WHO, lay());
    check(r.is_err(), || "empty name".into())?;
    check(set_parts(&mut f, 5, &[], WHO, lay()).is_err(), || {
        "parts of a separator".into()
    })
}

macro_rules! vectors {
    ($name:ident: $($f:ident = $id:literal),* $(,)?) => {
        const $name: &[(&str, fn() -> R)] = &[$(($id, $f)),*];
    };
}

// ------------------------------------------------------------ LAY-02

fn b(top: f64, left: f64, bottom: f64, right: f64) -> Bounds {
    Bounds {
        top,
        left,
        bottom,
        right,
    }
}

/// §2.7: L5's objects, pasted into the body (part 5).
fn lay2() -> Result<Vec<u8>, String> {
    let mut f = lay_with_l5()?;
    let l = lay();
    let body = Place::Part(5);
    let add = |f: &mut Vec<u8>, r: Block, t: Option<&str>, at: Place| {
        let o = NewObject {
            text: t.map(str::to_string),
            ..NewObject::from(r)
        };
        e(add_object(f, 8, o, at, WHO, l))
    };
    add(
        &mut f,
        text_record(b(719.0, 475.0, 741.0, 675.0)),
        Some("Nom : <<fnd::t>>"),
        body,
    )?;
    add(
        &mut f,
        shape_record(b(759.0, 475.0, 819.0, 625.0), OBJ_RECTANGLE),
        None,
        body,
    )?;
    add(
        &mut f,
        shape_record(b(839.0, 475.0, 839.0, 725.0), OBJ_LINE),
        None,
        body,
    )?;
    let btn = e(button_record(
        b(859.0, 475.0, 889.0, 605.0),
        &go_to_record(GoTo::First),
        None,
    ))?;
    e(add_object(&mut f, 8, btn, body, WHO, l))?;
    let fld = field_record(
        b(909.0, 475.0, 931.0, 675.0),
        FieldRef {
            occurrence: D1,
            field: 7,
        },
        5,
        None,
    );
    add(&mut f, fld, None, body)?;
    let portal = add(
        &mut f,
        portal_record(b(949.0, 475.0, 1059.0, 825.0), D2, 1, 4.0, 0),
        None,
        body,
    )?;
    let inner = field_record(
        b(532.0, 52.0, 554.0, 300.0),
        FieldRef {
            occurrence: D2,
            field: 6,
        },
        DISPLAY_EDIT,
        None,
    );
    add(&mut f, inner, None, Place::Portal(portal))?;
    Ok(f)
}

fn o03() -> R {
    let f = lay2()?;
    let o = e(read_objects(&f, 8))?;
    // LAY-01 v1.5 §2.3: the portal's field 7 is not in the stacking order.
    check(o.stacking == [1, 2, 3, 4, 5, 6], || {
        format!("{:?}", o.stacking)
    })?;
    let table: [(u32, u64, [f64; 4]); 7] = [
        (1, OBJ_TEXT, [719.0, 475.0, 741.0, 675.0]),
        (2, OBJ_RECTANGLE, [759.0, 475.0, 819.0, 625.0]),
        (3, OBJ_LINE, [839.0, 475.0, 839.0, 725.0]),
        (4, OBJ_BUTTON, [859.0, 475.0, 889.0, 605.0]),
        (5, OBJ_FIELD, [909.0, 475.0, 931.0, 675.0]),
        (6, OBJ_PORTAL, [949.0, 475.0, 1059.0, 825.0]),
        (7, OBJ_FIELD, [532.0, 52.0, 554.0, 300.0]),
    ];
    for (id, kind, [t, l, bo, r]) in table {
        let ob = o.get(id).ok_or(format!("object {id}"))?;
        check(ob.kind == kind && ob.bounds == Some(b(t, l, bo, r)), || {
            format!("{id}: {ob:?}")
        })?;
    }
    let get = |id| o.get(id).ok_or(format!("object {id}"));
    check(get(1)?.text.as_deref() == Some("Nom : <<fnd::t>>"), || {
        "text".into()
    })?;
    check(get(2)?.shape == Some(5) && get(3)?.shape == Some(4), || {
        "9.1".into()
    })?;
    let step = get(4)?.step.clone().ok_or("button step")?;
    check(
        step.code == 16 && step.flags == 130 && step.param == 1,
        || format!("{step:?}"),
    )?;
    let fo = get(5)?.field.ok_or("field 8")?;
    check(
        fo.field.occurrence == D1
            && fo.field.field == 7
            && fo.display == Some(5)
            && fo.value_list.is_none()
            && fo.repetition == 1
            && fo.repetitions == Some(1)
            && fo.flags == Some(32),
        || format!("{fo:?}"),
    )?;
    let po = get(6)?.portal.ok_or("portal")?;
    check(
        po.occurrence == D2
            && po.rows == Some(4.0)
            && po.first_row == Some(1)
            && po.first_object == Some(7),
        || format!("{po:?}"),
    )?;
    let inner = get(7)?;
    check(
        inner.flags == 0x3042_0000
            && inner.in_portal()
            && inner.field.map(|f| (f.field.occurrence, f.field.field)) == Some((D2, 6)),
        || format!("{inner:?}"),
    )?;
    let styles: Vec<Option<u64>> = o.objects.iter().map(|o| o.style).collect();
    check(
        styles == [70, 51, 50, 80, 61, 83, 61].map(Some).to_vec(),
        || format!("{styles:?}"),
    )?;
    check(
        get(1)?.flags == OBJ_FLAGS && OBJ_FLAGS | IN_PORTAL == 0x3042_0000,
        || "flags".into(),
    )?;
    // Body part `03/05` `07`: `00000006` + objects 1–6.
    is(
        &f,
        "04/05/08/03/05/07",
        Some("00000006 020101 020102 020103 020104 020105 020106"),
    )?;
    // Tab order: 5 then 7.
    check(o.tab_order == [5, 7], || format!("{:?}", o.tab_order))?;
    is(&f, "04/05/08/15/0001", Some("00 02 01 05 00000000 01"))?;
    is(&f, "04/05/08/15/0002", Some("00 02 01 07 00000000 01"))?;
    is(&f, "04/05/08/05/00", Some("01 07"))?;
    // Round trip: the block and each record, byte for byte.
    let raw = val(&f, "04/05/08/07")?.ok_or("07 single value")?;
    check(o.block.encode() == raw, || "block".into())?;
    check(
        Block::decode(&raw).map(|b| b.encode()) == Some(raw.clone()),
        || "decode".into(),
    )?;
    for ob in &o.objects {
        let rec = ob.record.encode();
        check(Block::decode(&rec).as_ref() == Some(&ob.record), || {
            format!("record {}", ob.id)
        })?;
    }
    Ok(())
}

fn o04() -> R {
    let f = lay2()?;
    is(
        &f,
        "04/05/08/05/01/01",
        Some("14 35 37 7A 60 7A 66 66 3C 34 3E 60 60 2E 64 64"),
    )
}

fn o05() -> R {
    let f = lay2()?;
    is(&f, "04/05/08/01/D00001/07/05", Some(""))?;
    is(&f, "04/05/08/01/D00002/06/07", Some(""))?;
    is(&f, "04/05/08/01/D00002/00/06", Some("09"))?;
    let o = e(read_objects(&f, 8))?;
    let idx: Vec<(u32, u32, u32)> = o
        .field_index
        .iter()
        .map(|i| (i.occurrence, i.field, i.object))
        .collect();
    check(idx == [(D1, 7, 5), (D2, 0, 6), (D2, 6, 7)], || {
        format!("{idx:?}")
    })
}

/// O01 / O02: `fnd`, 13 labels and fields, a block cut into pieces.
fn fnd_layout() -> Result<Vec<u8>, String> {
    fnd_layout_padded(0)
}

/// [`fnd_layout`], the first label carrying `pad` unknown bytes (field
/// 12), so the block can be given O01's length.
fn fnd_layout_padded(pad: usize) -> Result<Vec<u8>, String> {
    let mut f = lay_file()?;
    let names = [
        "t", "n", "a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k",
    ];
    for (i, n) in (0u32..).zip(names) {
        let dy = f64::from(i) * 40.0;
        let (lb, fb) = if i == 0 {
            (b(120.0, 118.0, 142.0, 127.0), b(114.0, 138.0, 146.0, 391.0))
        } else {
            (
                b(120.0 + dy, 118.0, 142.0 + dy, 127.0),
                b(114.0 + dy, 138.0, 146.0 + dy, 391.0),
            )
        };
        let fr = FieldRef {
            occurrence: D1,
            field: 6 + i,
        };
        let mut rec = text_record(lb);
        if i == 0 && pad > 0 {
            rec.0.push((12, Value::Bytes(vec![0; pad])));
        }
        let label = NewObject {
            text: Some(n.into()),
            ..NewObject::from(rec)
        };
        e(add_object(&mut f, 1, label, Place::Auto, WHO, lay()))?;
        let fo = field_record(fb, fr, DISPLAY_EDIT, None);
        e(add_object(&mut f, 1, fo, Place::Auto, WHO, lay()))?;
    }
    Ok(f)
}

fn o01() -> R {
    let f = fnd_layout()?;
    let o = e(read_objects(&f, 1))?;
    let want: Vec<u32> = (1..=26).collect();
    check(o.stacking == want, || format!("{:?}", o.stacking))?;
    let o1 = o.get(1).ok_or("1")?;
    let o2 = o.get(2).ok_or("2")?;
    check(
        o1.kind == OBJ_TEXT && o1.bounds == Some(b(120.0, 118.0, 142.0, 127.0)),
        || format!("{o1:?}"),
    )?;
    let r = o2
        .field
        .map(|f| (f.field.occurrence, f.field.field, f.repetition));
    check(
        o2.kind == OBJ_FIELD
            && o2.bounds == Some(b(114.0, 138.0, 146.0, 391.0))
            && r == Some((D1, 6, 1)),
        || format!("{o2:?}"),
    )?;
    // Odd ids labels, even ids fields.
    check(
        o.objects
            .iter()
            .all(|x| x.kind == if x.id % 2 == 1 { OBJ_TEXT } else { OBJ_FIELD }),
        || "label / field".into(),
    )?;
    // Cut into pieces: `07/00` = the length, then `07/01…`.
    let len = o.block.encode().len();
    check(len > 1000, || format!("{len} bytes"))?;
    is(&f, "04/05/01/07/00", Some(&format!("{len:08X}")))?;
    let mut joined = vec![];
    for n in 1u8.. {
        match val(&f, &format!("04/05/01/07/{n:02X}"))? {
            Some(v) => joined.extend(v),
            None => break,
        }
    }
    check(joined == o.block.encode(), || "pieces".into())?;
    is(&f, "04/05/01/07", None)?;
    // v1.2: 2 379 bytes = `0000094B`, pieces of 1 000, 1 000 and 379.
    // Field 12 of n padding bytes takes 1 + 2 + n (n ≥ 128), and the
    // label's record length grows to 2 bytes.
    let g = fnd_layout_padded(2379 - len - 4)?;
    is(&g, "04/05/01/07/00", Some("0000094B"))?;
    let sizes: Vec<usize> = (1..=4)
        .map(|n| val(&g, &format!("04/05/01/07/{n:02X}")).map(|v| v.map_or(0, |v| v.len())))
        .collect::<Result<_, _>>()?;
    check(sizes == [1000, 1000, 379, 0], || format!("{sizes:?}"))?;
    // All in the body (part 2: 110–768).
    let parts = e(read_layouts(&f))?[&1].parts.clone().unwrap_or_default();
    check(
        parts[1].kind() == Some(PART_BODY) && parts[1].objects == want,
        || format!("{:?}", parts[1].objects),
    )
}

fn o02() -> R {
    let f = fnd_layout()?;
    is(&f, "04/05/01/05/01/01", Some("2E"))?;
    is(&f, "04/05/01/05/03/01", Some("34"))?;
    let o = e(read_objects(&f, 1))?;
    check(
        o.get(3).and_then(|x| x.text.as_deref()) == Some("n"),
        || "label n".into(),
    )
}

fn unknown_fields() -> R {
    let mut f = lay_file()?;
    let mut r = text_record(b(200.0, 10.0, 220.0, 50.0));
    r.0.push((12, Value::Bytes(hex("DEADBEEF"))));
    r.0.push((40, Value::Int(300)));
    let id = e(add_object(&mut f, 3, r, Place::Auto, WHO, lay()))?;
    let o = e(read_objects(&f, 3))?;
    let ob = o.get(id).ok_or("object")?;
    check(
        ob.record.bytes(12) == Some(&hex("DEADBEEF")[..]) && ob.record.int(40) == Some(300),
        || format!("{ob:?}"),
    )?;
    // The list layout's footer (158–180) holds a top of 200? No: the last
    // part takes what no part spans.
    let parts = e(read_layouts(&f))?[&3].parts.clone().unwrap_or_default();
    check(parts[2].objects == [id], || format!("{parts:?}"))
}

/// Y04: width 1024.0 → 777.0, theme `01 01` → `01 02`, theme 2's name.
fn y04() -> R {
    let mut f = lay_file()?;
    let id = e(create_layout(
        &mut f,
        "P",
        D1,
        NewKind::Form,
        true,
        None,
        WHO,
        lay(),
    ))?;
    let l = &e(read_layouts(&f))?[&id];
    check(l.width() == Some(1024.0) && l.theme == Some(1), || {
        format!("{l:?}")
    })?;
    let at = format!("04/05/{id:02X}/02");
    let want = format!("10 818141 18 00 41 {}", x(&1024f64.to_le_bytes()));
    is(&f, &at, Some(&want))?;
    e(set_layout_width(&mut f, id, 777.0, WHO, lay()))?;
    is(&f, &at, Some("10 818141 18 00 41 00 00 00 00 00 48 88 40"))?;
    e(set_layout_theme(&mut f, id, 2, WHO, lay()))?;
    is(&f, &format!("04/05/{id:02X}/0B"), Some("01 02"))?;
    let l = &e(read_layouts(&f))?[&id];
    check(l.width() == Some(777.0) && l.theme == Some(2), || {
        format!("{l:?}")
    })?;
    let tranquil: Vec<u8> = "com.filemaker.theme.tranquil"
        .bytes()
        .map(|b| b ^ 0x5A)
        .collect();
    let apex: Vec<u8> = "com.filemaker.theme.apex_blue"
        .bytes()
        .map(|b| b ^ 0x5A)
        .collect();
    let items = vec![
        (ItemKey::value(p("06/05/01/10")), apex),
        (ItemKey::value(p("06/05/02/10")), tranquil),
    ];
    let t = e(read_themes(&e(build_items(
        Header::new(0x1000),
        &items,
        lay(),
    ))?))?;
    check(
        t.get(&2).map(String::as_str) == Some("com.filemaker.theme.tranquil"),
        || format!("{t:?}"),
    )
}

vectors!(LAY01:
    y04 = "Y04",
    tagged = "tagged blocks",
    y01 = "Y01",
    y02 = "Y02",
    y03_defaults = "Y03 defaults",
    y03_l5 = "Y03 L5",
    folder_placement = "folder placement",
    themes = "themes",
    errors = "errors",
);

/// `lay3`'s layout `P` (a form on `fnd`).
fn lay3() -> Result<(Vec<u8>, u32), String> {
    let mut f = lay_file()?;
    let id = e(create_layout(
        &mut f,
        "P",
        D1,
        NewKind::Form,
        true,
        None,
        WHO,
        lay(),
    ))?;
    Ok((f, id))
}

/// O06: control styles 0–6 (7 is not kept) with value list 2.
fn o06() -> R {
    let (mut f, id) = lay3()?;
    let t = FieldRef {
        occurrence: D1,
        field: 6,
    };
    let styles = [
        DISPLAY_EDIT,
        DISPLAY_DROPDOWN,
        DISPLAY_POPUP,
        DISPLAY_CHECKBOX,
        DISPLAY_RADIO,
        5,
        DISPLAY_CALENDAR,
    ];
    for (i, d) in (0u32..).zip(styles) {
        let top = 120.0 + f64::from(i) * 30.0;
        let r = field_record(b(top, 10.0, top + 22.0, 200.0), t, d, Some(2));
        e(add_object(&mut f, id, r, Place::Auto, WHO, lay()))?;
    }
    let o = e(read_objects(&f, id))?;
    let got: Vec<(Option<u64>, Option<u32>, Option<u64>)> = o
        .objects
        .iter()
        .map(|x| {
            let fo = x.field;
            (
                fo.and_then(|f| f.display),
                fo.and_then(|f| f.value_list),
                x.style,
            )
        })
        .collect();
    let want: Vec<_> = [0, 1, 2, 3, 4, 5, 6]
        .into_iter()
        .zip([61, 61, 63, 64, 65, 61, 61])
        .map(|(d, s)| (Some(d), Some(2), Some(s)))
        .collect();
    check(got == want, || format!("{got:?}"))
}

/// O07: Perform Script `S1` with parameter `"abc"`, label `Lancer`.
fn o07() -> R {
    let (mut f, id) = lay3()?;
    let abc = Calc {
        source: hex("13 03 3B 38 39 00"),
        exec: hex("13 03 3B 38 39 00"),
    };
    for _ in 0..11 {
        e(add_object(
            &mut f,
            id,
            shape_record(b(130.0, 1.0, 140.0, 9.0), OBJ_RECTANGLE),
            Place::Auto,
            WHO,
            lay(),
        ))?;
    }
    let btn = e(button_record(
        b(200.0, 10.0, 230.0, 140.0),
        &perform_script(1, Some(abc.clone())),
        Some("Lancer"),
    ))?;
    let bid = e(add_object(&mut f, id, btn, Place::Auto, WHO, lay()))?;
    check(bid == 12, || format!("id {bid}"))?;
    let at = format!("04/05/{id:02X}/05/0C");
    is(
        &f,
        &format!("{at}/01"),
        Some(&x(&"Lancer".bytes().map(|c| c ^ 0x5A).collect::<Vec<_>>())),
    )?;
    is(
        &f,
        &format!("{at}/11/0000/05/05"),
        Some("13 03 3B 38 39 00"),
    )?;
    is(&f, &format!("{at}/11/0000/05/04"), Some("01 00"))?;
    let o = e(read_objects(&f, id))?;
    let ob = o.get(12).ok_or("button")?;
    let s = ob.step.clone().ok_or("step")?;
    check(
        s.code == 1 && s.flags == 0x4040 && s.reference == Some(ObjRef::Object(1)),
        || format!("{s:?}"),
    )?;
    check(
        ob.step_calc.as_ref() == Some(&abc) && ob.text.as_deref() == Some("Lancer"),
        || format!("{ob:?}"),
    )?;
    // Go to Layout by name keeps its calculation in part 5: read back too.
    let go = fmstore::scripts::go_to_layout_by_name(abc.clone());
    let go = e(button_record(b(240.0, 10.0, 270.0, 140.0), &go, None))?;
    let gid = e(add_object(&mut f, id, go, Place::Auto, WHO, lay()))?;
    is(
        &f,
        &format!("04/05/{id:02X}/05/{gid:02X}/11/0005/05/05"),
        Some("13 03 3B 38 39 00"),
    )?;
    let o2 = e(read_objects(&f, id))?;
    let got = o2.get(gid).and_then(|g| g.step_calc.clone());
    check(got == Some(abc), || format!("{got:?}"))?;
    // v1.3: field 16 is stored with the tag `82 01`.
    let enc = ob.record.encode();
    let f16 = ob.record.bytes(16).ok_or("16")?;
    let mut want = vec![0x82, 0x01, f16.len() as u8];
    want.extend_from_slice(f16);
    check(enc.ends_with(&want), || x(&enc))?;
    // The observed 16.3 {1, 4, 16 450, `02 01 01 6B` + zeros} reads as a
    // step and builds back byte for byte.
    let seen = format!(
        "08 01 10 04 18 C2 80 01 22 0E 02 01 01 6B {}",
        "00 ".repeat(10)
    );
    let blk = rt(&seen)?;
    let mut rec = text_record(b(0.0, 0.0, 1.0, 1.0));
    let mut b16 = Block::default();
    b16.0.push((3, Value::Bytes(blk.encode())));
    rec.0.push((16, Value::Bytes(b16.encode())));
    let mut g = lay3()?.0;
    let oid = e(add_object(&mut g, id, rec, Place::Auto, WHO, lay()))?;
    let st = e(read_objects(&g, id))?
        .get(oid)
        .and_then(|o| o.step.clone())
        .ok_or("seen step")?;
    check(
        st.code == 1 && st.param == 4 && st.flags == 16450 && st.leftovers[4] == 0x6B,
        || format!("{st:?}"),
    )?;
    let back = e(button_record(b(0.0, 0.0, 1.0, 1.0), &st, None))?;
    let back3 = back
        .record
        .block(16)
        .and_then(|x| x.bytes(3).map(<[u8]>::to_vec));
    check(back3 == Some(hex(&seen)), || format!("{back3:?}"))?;
    // No label, no key 01.
    let plain = e(button_record(
        b(300.0, 0.0, 310.0, 9.0),
        &go_to_record(GoTo::First),
        None,
    ))?;
    let pid = e(add_object(&mut f, id, plain, Place::Auto, WHO, lay()))?;
    is(&f, &format!("04/05/{id:02X}/05/{pid:02X}/01"), None)
}

/// O08 / O09: a portal on `C` sorted by `t` descending, filtered by
/// `C::t <> "zz"`, row 2, 5 rows.
fn o08() -> R {
    let (mut f, id) = lay3()?;
    for _ in 0..9 {
        e(add_object(
            &mut f,
            id,
            shape_record(b(130.0, 1.0, 140.0, 9.0), OBJ_LINE),
            Place::Auto,
            WHO,
            lay(),
        ))?;
    }
    let filter = Calc {
        source: hex(
            "16 04 04 03 D00002 02 01 06 00 01 0C 13 01 7A 00 45 0C 13 01 7A 00 13 02 20 20 00",
        ),
        exec: vec![],
    };
    let o = NewObject {
        sort: Some(vec![SortEntry::new(D2, 6, true)]),
        filter: Some(filter.clone()),
        ..NewObject::from(portal_record(
            b(300.0, 10.0, 420.0, 300.0),
            D2,
            2,
            5.0,
            0x98,
        ))
    };
    let pid = e(add_object(&mut f, id, o, Place::Auto, WHO, lay()))?;
    check(pid == 10, || format!("id {pid}"))?;
    let at = format!("04/05/{id:02X}/05/0A");
    is(
        &f,
        &format!("{at}/0A"),
        Some("00000001 04 03 D00002 02 01 06 00 01 02 01 00 02 01 00 00 01 00 01 00000000"),
    )?;
    is(&f, &format!("{at}/25/05"), Some(&x(&filter.source)))?;
    is(&f, &format!("04/05/{id:02X}/01/D00002/06/0A"), Some("09"))?;
    is(&f, &format!("04/05/{id:02X}/01/D00002/00/0A"), Some("09"))?;
    let ob = e(read_objects(&f, id))?.get(10).cloned().ok_or("portal")?;
    let po = ob.portal.ok_or("15")?;
    check(
        po.flags == 152 && po.filter_on() && po.first_row == Some(2) && po.rows == Some(5.0),
        || format!("{po:?}"),
    )?;
    check(
        ob.sort == Some(vec![SortEntry::new(D2, 6, true)]) && ob.filter == Some(filter.clone()),
        || format!("{ob:?}"),
    )?;
    // O09: 15.3 = 24 (filter off), `25` kept.
    let off = NewObject {
        filter: Some(filter),
        ..NewObject::from(portal_record(
            b(500.0, 10.0, 600.0, 300.0),
            D2,
            1,
            4.0,
            0x18,
        ))
    };
    let qid = e(add_object(&mut f, id, off, Place::Auto, WHO, lay()))?;
    let q = e(read_objects(&f, id))?
        .get(qid)
        .cloned()
        .ok_or("portal 2")?;
    check(
        q.portal.is_some_and(|p| p.flags == 24 && !p.filter_on()) && q.filter.is_some(),
        || format!("{q:?}"),
    )
}

vectors!(LAY02:
    o06 = "O06",
    o07 = "O07",
    o08 = "O08/O09",
    o01 = "O01",
    o02 = "O02",
    o03 = "O03",
    o04 = "O04",
    o05 = "O05",
    unknown_fields = "unknown fields",
);

#[test]
fn lay01_summary() {
    let mut t = common::Tally::default();
    for (id, f) in LAY01 {
        let r = f();
        t.check(id, r.is_ok(), || r.err().unwrap_or_default());
    }
    t.skip("F1 (8 bytes), part types 3 and 6, theme resources 0E: 🔸");
    t.report("LAY-01 storage");
}

#[test]
fn lay02_summary() {
    let mut t = common::Tally::default();
    for (id, f) in LAY02 {
        let r = f();
        t.check(id, r.is_ok(), || r.err().unwrap_or_default());
    }
    t.skip("O01's other bytes: the unknown fields of fnd's records are not specified (🔸)");
    t.skip("subtree 0D, style subfields, control style 5, 16.2/16.3.2: 🔸");
    t.report("LAY-02 storage");
}

// ------------------------------------------------- LAY-02 v1.9 / LAY-01 v1.5

fn fr(field: u32) -> FieldRef {
    FieldRef {
        occurrence: D1,
        field,
    }
}

/// A form layout `CP` (id 1) with a header 0–110 and a body 110–768,
/// eight fields `fnd::t` in tab order (three in the header), then texts
/// up to `last` objects in all.
fn cp(last: u32) -> Result<Vec<u8>, String> {
    let mut f = empty()?;
    let l = lay();
    let id = e(create_layout(
        &mut f,
        "CP",
        D1,
        NewKind::Form,
        true,
        None,
        WHO,
        l,
    ))?;
    let parts = [Part::new(1, 0.0, 110.0), Part::new(PART_BODY, 110.0, 658.0)];
    e(set_parts(&mut f, id, &parts, WHO, l))?;
    let mut edits = vec![];
    for t in [10.0, 40.0, 70.0, 150.0, 180.0, 200.0, 220.0, 240.0] {
        let r = field_record(b(t, 20.0, t + 22.0, 120.0), fr(6), DISPLAY_EDIT, None);
        edits.push(ObjectEdit::Add(Box::new(r.into()), Place::Auto));
    }
    for i in 8..last {
        let t = 300.0 + f64::from(i);
        let o = NewObject {
            text: Some("t".into()),
            ..NewObject::from(text_record(b(t, 400.0, t + 10.0, 420.0)))
        };
        edits.push(ObjectEdit::Add(Box::new(o), Place::Auto));
    }
    e(edit_objects(&mut f, id, edits, WHO, l))?;
    Ok(f)
}

fn part_list(f: &[u8], n: usize) -> Result<Vec<u32>, String> {
    let ls = e(read_layouts(f))?;
    let parts = ls.get(&1).and_then(|l| l.parts.clone()).ok_or("parts")?;
    Ok(parts.get(n).map(|p| p.objects.clone()).unwrap_or_default())
}

/// The `0A` entries of layout 1, as (hex key, hex value).
fn spatial(f: &[u8]) -> Result<Vec<(String, String)>, String> {
    let at = p("04/05/01/0A");
    Ok(e(scan_items(f))?
        .into_iter()
        .filter(|(k, _)| k.full.len() == at.len() + 1 && k.full.starts_with(&at))
        .map(|(k, v)| (x(&k.full[at.len()]), x(&v)))
        .collect())
}

/// LAY-02 v1.11 §2.10: a new field's `0D` (213 bytes).
const FIELD_0D: &str = "000c0100000020ac00000000000000000000202f002cdd0000000002004f0075006900000000000000000000004e006f006e0000000000000000000000000101002f030106080000000000000000000000000000000000200000000000000000000000000000002000000000000000000000000000000020000000000000000000000000000000000000000000000000000000000000009f00000100003a00000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000500";

/// X04–X06, Y06: a field named `cn 2` pasted at 264, 591 as object `2B`,
/// moved to 100, 300, then deleted.
fn x04_x06() -> R {
    let l = lay();
    let mut f = cp(42)?;
    let before = spatial(&f)?;
    check(before.len() == 8, || format!("8 fields: {before:?}"))?;
    let o = NewObject {
        name: Some("cn 2".into()),
        ..NewObject::from(field_record(
            b(264.0, 591.0, 286.0, 791.0),
            fr(7),
            DISPLAY_EDIT,
            None,
        ))
    };
    let id = e(add_object(&mut f, 1, o, Place::Auto, WHO, l))?;
    check(id == 0x2B, || format!("id {id:X}"))?;
    // X04.
    is(&f, "04/05/01/05/00", Some("01 2B"))?;
    is(&f, "04/05/01/0A/0108024F002A", Some("0002012B0000000001"))?;
    is(&f, "04/05/01/15/0009", Some("0002012B0000000001"))?;
    is(&f, "04/05/01/01/D00001/07/2B", Some(""))?;
    is(&f, "04/05/01/08/123D136D020A1207000000", Some("01 2B"))?;
    is(&f, "04/05/01/05/2B/10", Some("39 34 7A 68"))?;
    is(&f, "04/05/01/05/2B/8A/04", Some("0000"))?;
    // v1.11: the §2.10 format block, byte for byte as on X04's fields
    // `05`, `07` and `2B`; no `07`, no `D9`.
    check(FIELD_0D.len() == 426, || "426 digits".into())?;
    for id in ["05", "07", "2B"] {
        is(&f, &format!("04/05/01/05/{id}/0D"), Some(FIELD_0D))?;
    }
    is(&f, "04/05/01/05/2B/07", None)?;
    is(&f, "04/05/01/05/2B/D9", None)?;
    check(
        val(&f, "04/05/01/05/2B/D8")?.is_some_and(|v| v.len() == 16),
        || "D8".into(),
    )?;
    check(part_list(&f, 1)?.last() == Some(&id), || "body list".into())?;
    let o = e(read_objects(&f, 1))?;
    check(o.stacking.last() == Some(&id), || "stacking".into())?;
    check(o.tab_order.get(8) == Some(&id), || {
        format!("{:?}", o.tab_order)
    })?;
    // X05, Y06: moved to 100, 300 (the header).
    let to = b(100.0, 300.0, 120.0, 500.0);
    e(set_object_bounds(&mut f, 1, id, to, WHO, l))?;
    is(&f, "04/05/01/0A/0108024F002A", None)?;
    is(&f, "04/05/01/0A/0064012C002A", Some("0002012B0000000001"))?;
    check(spatial(&f)?.len() == 9, || "others untouched".into())?;
    let o = e(read_objects(&f, 1))?;
    check(o.tab_order.iter().position(|&i| i == id) == Some(3), || {
        format!("tab order {:?}", o.tab_order)
    })?;
    is(&f, "04/05/01/15/0004", Some("0002012B0000000001"))?;
    check(!part_list(&f, 1)?.contains(&id), || "left the body".into())?;
    check(part_list(&f, 0)?.last() == Some(&id), || {
        "joined the header".into()
    })?;
    // A resize alone keeps the key.
    e(set_object_bounds(
        &mut f,
        1,
        id,
        b(100.0, 300.0, 140.0, 520.0),
        WHO,
        l,
    ))?;
    is(&f, "04/05/01/0A/0064012C002A", Some("0002012B0000000001"))?;
    // X06: deleted.
    e(delete_objects(&mut f, 1, &[id], WHO, l))?;
    check(spatial(&f)? == before, || "0A".into())?;
    is(&f, "04/05/01/08/123D136D020A1207000000", None)?;
    is(&f, "04/05/01/05/2B/D8", None)?;
    is(&f, "04/05/01/01/D00001/07/2B", None)?;
    is(&f, "04/05/01/15/0009", None)?;
    is(&f, "04/05/01/05/00", Some("01 2B"))?;
    let o = e(read_objects(&f, 1))?;
    check(
        o.tab_order.len() == 8 && o.get(id).is_none() && !o.stacking.contains(&id),
        || format!("{:?}", o.tab_order),
    )?;
    check(!part_list(&f, 0)?.contains(&id), || "header list".into())?;
    // Ids are not reused.
    let r = text_record(b(1.0, 1.0, 2.0, 2.0));
    let t = e(add_object(&mut f, 1, r, Place::Auto, WHO, l))?;
    check(t == 0x2C, || format!("next {t:X}"))
}

/// A part's object list over 1 000 bytes is cut, as the layout's own list:
/// FileMaker Pro 26.0.1 reads 1 000 bytes of one stored whole.
fn long_part_list() -> R {
    let l = lay();
    let mut f = cp(400)?;
    let cut = |f: &[u8]| -> R {
        is(f, "04/05/01/03/02/07", None)?;
        is(f, "04/05/01/03/02/07/00", Some("000005BC"))?;
        for (piece, len) in [("01", 1000), ("02", 468)] {
            let v = val(f, &format!("04/05/01/03/02/07/{piece}"))?;
            check(v.is_some_and(|v| v.len() == len), || piece.into())?;
        }
        check(part_list(f, 1)?.into_iter().eq(4..=400), || "400".into())
    };
    cut(&f)?;
    let parts = e(read_layouts(&f))?.remove(&1).and_then(|l| l.parts);
    e(set_parts(&mut f, 1, &parts.ok_or("parts")?, WHO, l))?;
    cut(&f)?;
    // Short again, it is stored whole.
    let gone: Vec<u32> = (200..=400).collect();
    e(delete_objects(&mut f, 1, &gone, WHO, l))?;
    let v = val(&f, "04/05/01/03/02/07")?;
    check(v.is_some_and(|v| v.len() == 664), || "whole".into())?;
    is(&f, "04/05/01/03/02/07/00", None)?;
    check(part_list(&f, 1)?.into_iter().eq(4..=199), || "199".into())
}

/// X08, Y07: five texts pasted at tops 804–904, below the body (768).
fn x08_y07() -> R {
    let l = lay();
    let mut f = cp(37)?;
    let before = spatial(&f)?;
    let mut ids = vec![];
    for i in 0..5 {
        let t = 804.0 + 25.0 * f64::from(i);
        let o = NewObject {
            text: Some(format!("plain{}", i + 1)),
            ..NewObject::from(text_record(b(t, 10.0, t + 23.0, 90.0)))
        };
        ids.push(e(add_object(&mut f, 1, o, Place::Auto, WHO, l))?);
    }
    check(ids == [0x26, 0x27, 0x28, 0x29, 0x2A], || format!("{ids:?}"))?;
    check(spatial(&f)? == before, || "0A changed".into())?;
    is(&f, "04/05/01/05/26/01", Some("2A 36 3B 33 34 6B"))?;
    is(&f, "04/05/01/05/26/0D", Some("000C"))?;
    let body = e(read_layouts(&f))?
        .get(&1)
        .and_then(|l| l.parts.clone())
        .and_then(|p| p.get(1).cloned())
        .ok_or("body")?;
    check(body.height() == Some(817.0), || {
        format!("{:?}", body.height())
    })?;
    let list = part_list(&f, 1)?;
    check(ids.iter().all(|i| list.contains(i)), || format!("{list:?}"))
}

/// LAY-01 v1.5 Y05: three layout triggers.
fn y05() -> R {
    use fmstore::triggers::{
        ON_LAYOUT_ENTER, ON_LAYOUT_KEYSTROKE, ON_RECORD_LOAD, Trigger, set_triggers,
    };
    let mut f = cp(8)?;
    is(&f, "04/01/07/01/30", Some("00000000"))?;
    let t: Vec<Trigger> = [ON_RECORD_LOAD, ON_LAYOUT_KEYSTROKE, ON_LAYOUT_ENTER]
        .into_iter()
        .map(|ev| Trigger::new(ev, 1, None))
        .collect();
    e(set_triggers(&mut f, 1, None, &t, WHO, lay()))?;
    is(&f, "04/01/07/01/30", Some("00000003"))?;
    is(&f, "04/05/01/30/04", Some("0003"))?;
    // An object's triggers are not counted there.
    e(set_triggers(&mut f, 1, Some(1), &t[..1], WHO, lay()))?;
    is(&f, "04/01/07/01/30", Some("00000003"))?;
    e(set_triggers(&mut f, 1, None, &[], WHO, lay()))?;
    is(&f, "04/01/07/01/30", Some("00000000"))
}

/// Adds `s` as a text object of `CP`, reads it back; returns (file, id).
fn styled(s: &StyledText) -> Result<(Vec<u8>, u32), String> {
    let mut f = cp(8)?;
    let o = NewObject {
        styled: Some(s.clone()),
        ..NewObject::from(text_record(b(400.0, 10.0, 420.0, 90.0)))
    };
    let id = e(add_object(&mut f, 1, o, Place::Auto, WHO, lay()))?;
    let got = e(read_objects(&f, 1))?.get(id).cloned().ok_or("object")?;
    check(
        got.styled.as_ref() == Some(s) && got.text.as_deref() == Some(s.text.as_str()),
        || format!("{:?}", got.styled),
    )?;
    Ok((f, id))
}

const GREY: [u8; 4] = [0x28, 0x28, 0x28, 0xFF];

/// X01–X03: styled texts.
fn x01_x03() -> R {
    // X01: `AB`, B with face 1 (pasted; not bold, LAY-04 v1.8 §2.12.1).
    let s = StyledText {
        text: "AB".into(),
        runs: vec![(0, 0), (1, 1)],
        styles: vec![
            CharStyle::new(0, 0, 0, 16, GREY),
            CharStyle::new(STYLE_ALL, 0, 1, 16, GREY),
        ],
    };
    let (f, id) = styled(&s)?;
    let at = format!("04/05/01/05/{id:02X}/01");
    is(&f, &format!("{at}/00"), Some("000000020000000200000005"))?;
    is(&f, &format!("{at}/01"), Some("1B18"))?;
    let runs = val(&f, &format!("{at}/FF/01"))?.ok_or("FF/01")?;
    check(runs.len() == 24 + 2 * 21, || x(&runs))?;
    check(
        x(&runs[..24]) == "000000020000000000000000000000010000000100000002",
        || x(&runs),
    )?;
    check(x(&runs[24..34]) == "000000010000000D0000", || x(&runs))?;
    check(x(&runs[45..59]) == "000000010000000D7FB700000001", || {
        x(&runs)
    })?;
    // X02: `ABC`, B red, C 24 pt.
    let s = StyledText {
        text: "ABC".into(),
        runs: vec![(0, 0), (1, 1), (2, 2)],
        styles: vec![
            CharStyle::new(0, 0, 0, 16, GREY),
            CharStyle::new(STYLE_ALL, 0, 0, 16, [0xFF, 0, 0, 0xFF]),
            CharStyle::new(STYLE_ALL, 0, 0, 24, GREY),
        ],
    };
    let (f, id) = styled(&s)?;
    let h = format!("04/05/01/05/{id:02X}/01/00");
    is(&f, &h, Some("000000030000000300000005"))?;
    let st = e(read_objects(&f, 1))?
        .get(id)
        .and_then(|o| o.styled.clone())
        .ok_or("x02")?;
    check(
        st.styles.iter().map(CharStyle::size).collect::<Vec<_>>() == [16, 16, 24]
            && st.styles[1].rgba() == [0xFF, 0, 0, 0xFF]
            && st.styles[0].rgba() == GREY,
        || format!("{st:?}"),
    )?;
    // X03: `AB`, A in Arial: one run, font 7, read as stored.
    let s = StyledText {
        text: "AB".into(),
        runs: vec![(0, 0)],
        styles: vec![CharStyle::new(STYLE_ALL, 7, 0, 16, GREY)],
    };
    let (f, id) = styled(&s)?;
    let st = e(read_objects(&f, 1))?
        .get(id)
        .and_then(|o| o.styled.clone())
        .ok_or("x03")?;
    check(st.runs.len() == 1 && st.styles[0].font() == 7, || {
        format!("{st:?}")
    })
}

/// LAY-01 v1.5: objects inside a container are in no part list and not in
/// the stacking order; deleting a container deletes them.
fn containers() -> R {
    let l = lay();
    let mut f = cp(8)?;
    let (c, panels) = e(fmstore::layouts::add_tab_control(
        &mut f,
        1,
        b(300.0, 300.0, 470.0, 590.0),
        &[("Un", 54), ("Deux", 71)],
        Place::Auto,
        WHO,
        l,
    ))?;
    let r = field_record(b(89.0, 4.5, 111.0, 104.5), fr(6), DISPLAY_EDIT, None);
    let ft = e(add_object(
        &mut f,
        1,
        r,
        Place::Container(panels[0]),
        WHO,
        l,
    ))?;
    let o = e(read_objects(&f, 1))?;
    check(
        o.stacking.contains(&c) && !o.stacking.contains(&panels[0]) && !o.stacking.contains(&ft),
        || format!("{:?}", o.stacking),
    )?;
    let body = part_list(&f, 1)?;
    check(body.contains(&c) && !body.contains(&ft), || {
        format!("{body:?}")
    })?;
    e(delete_objects(&mut f, 1, &[c], WHO, l))?;
    let o = e(read_objects(&f, 1))?;
    check(
        o.get(c).is_none() && o.get(panels[1]).is_none() && o.get(ft).is_none(),
        || "contents left".into(),
    )?;
    check(spatial(&f)?.len() == 8 && o.tab_order.len() == 8, || {
        "indexes".into()
    })?;
    check(!part_list(&f, 1)?.contains(&c), || "body list".into())
}

// ------------------------------------------------------------ LAY-02 v1.10

/// The `05/<id>/07` of each object of layout 1, in tab order.
fn ranks(f: &[u8]) -> Result<Vec<Option<String>>, String> {
    let o = e(read_objects(f, 1))?;
    o.tab_order
        .iter()
        .map(|id| Ok(val(f, &format!("04/05/01/05/{id:02X}/07"))?.map(|v| x(&v))))
        .collect()
}

/// X09–X10: the order set by hand (`07` on every object) is kept when an
/// object moves above another.
fn x09_x10() -> R {
    let l = lay();
    let mut f = cp(8)?;
    // Fields added: `15` only, no `07`.
    check(ranks(&f)?.iter().all(Option::is_none), || "no 07".into())?;
    // X09: three objects clicked, then the rest added.
    let order = [7, 5, 2, 1, 3, 4, 6, 8];
    e(fmstore::layouts::set_tab_order(&mut f, 1, &order, WHO, l))?;
    is(&f, "04/05/01/05/07/07", Some("0001"))?;
    is(&f, "04/05/01/05/05/07", Some("0002"))?;
    is(&f, "04/05/01/05/02/07", Some("0003"))?;
    is(&f, "04/05/01/15/0001", Some("000201070000000001"))?;
    check(ranks(&f)?.iter().all(Option::is_some), || {
        "07 on all".into()
    })?;
    // X10: object 7 (top 220) moved to 112, above 4 (150).
    e(set_object_bounds(
        &mut f,
        1,
        7,
        b(112.0, 20.0, 134.0, 120.0),
        WHO,
        l,
    ))?;
    let o = e(read_objects(&f, 1))?;
    check(o.tab_order == order, || format!("{:?}", o.tab_order))?;
    is(&f, "04/05/01/05/07/07", Some("0001"))
}

/// X05 with hand-set objects: a layout whose three header fields have
/// `07` = 1–3 and five body fields none; a field pasted (9th) and moved
/// to 100, 300 becomes 4th, behind the hand-set ones, and gets no `07`.
fn x05_merge() -> R {
    let l = lay();
    let mut f = cp(8)?;
    e(delete_objects(&mut f, 1, &[4, 5, 6, 7, 8], WHO, l))?;
    e(fmstore::layouts::set_tab_order(
        &mut f,
        1,
        &[3, 2, 1],
        WHO,
        l,
    ))?;
    let mut body = vec![];
    for t in [150.0, 180.0, 200.0, 220.0, 240.0] {
        let r = field_record(b(t, 20.0, t + 22.0, 120.0), fr(6), DISPLAY_EDIT, None);
        body.push(e(add_object(&mut f, 1, r, Place::Auto, WHO, l))?);
    }
    let r = field_record(b(264.0, 591.0, 286.0, 791.0), fr(7), DISPLAY_EDIT, None);
    let id = e(add_object(&mut f, 1, r, Place::Auto, WHO, l))?;
    let o = e(read_objects(&f, 1))?;
    check(o.tab_order.get(8) == Some(&id), || {
        format!("{:?}", o.tab_order)
    })?;
    e(set_object_bounds(
        &mut f,
        1,
        id,
        b(100.0, 300.0, 120.0, 500.0),
        WHO,
        l,
    ))?;
    let o = e(read_objects(&f, 1))?;
    let want: Vec<u32> = [3, 2, 1, id].into_iter().chain(body).collect();
    check(o.tab_order == want, || format!("{:?}", o.tab_order))?;
    let r = ranks(&f)?;
    check(
        r[..3]
            == [
                Some("0001".to_string()),
                Some("0002".into()),
                Some("0003".into()),
            ]
            && r[3..].iter().all(Option::is_none),
        || format!("{r:?}"),
    )?;
    // A delete closes the order up; the others keep their `07`, gap
    // included (v1.11, X17).
    e(delete_objects(&mut f, 1, &[2], WHO, l))?;
    let r = ranks(&f)?;
    check(
        r[..2] == [Some("0001".to_string()), Some("0003".into())]
            && r[2..].iter().all(Option::is_none),
        || format!("{r:?}"),
    )
}

/// The `0A` key of object `id` (top, left, id − 1), when it has one.
fn spatial_of(f: &[u8], id: u32) -> Result<Option<String>, String> {
    let v = format!("000201{id:02X}0000000001");
    Ok(spatial(f)?.into_iter().find(|s| s.1 == v).map(|s| s.0))
}

/// X11: fields, buttons, button bars, tab controls and web viewers are in
/// `0A`; texts, rectangles, lines, portals, tab panels and a portal's
/// contents are not. The third word is id − 1 for each.
fn x11() -> R {
    let l = lay();
    let mut f = cp(0)?;
    let body = Place::Auto;
    let btn = e(button_record(
        b(400.0, 10.0, 430.0, 100.0),
        &go_to_record(GoTo::First),
        None,
    ))?;
    let bt = e(add_object(&mut f, 1, btn, body, WHO, l))?;
    let (bar, segs) = e(fmstore::layouts::add_button_bar(
        &mut f,
        1,
        b(440.0, 10.0, 480.0, 310.0),
        &[go_to_record(GoTo::First)],
        body,
        WHO,
        l,
    ))?;
    let (tc, panels) = e(fmstore::layouts::add_tab_control(
        &mut f,
        1,
        b(500.0, 10.0, 600.0, 300.0),
        &[("Un", 54)],
        body,
        WHO,
        l,
    ))?;
    let wv = e(fmstore::layouts::add_web_viewer(
        &mut f,
        1,
        b(610.0, 10.0, 700.0, 300.0),
        e(fmstore::layouts::text_calc("x"))?,
        body,
        WHO,
        l,
    ))?;
    let txt = e(add_object(
        &mut f,
        1,
        text_record(b(400.0, 400.0, 420.0, 450.0)),
        body,
        WHO,
        l,
    ))?;
    let rect = e(add_object(
        &mut f,
        1,
        shape_record(b(430.0, 400.0, 450.0, 450.0), OBJ_RECTANGLE),
        body,
        WHO,
        l,
    ))?;
    let line = e(add_object(
        &mut f,
        1,
        shape_record(b(460.0, 400.0, 460.0, 450.0), OBJ_LINE),
        body,
        WHO,
        l,
    ))?;
    let portal = e(add_object(
        &mut f,
        1,
        portal_record(b(500.0, 400.0, 600.0, 700.0), D2, 1, 4.0, 0),
        body,
        WHO,
        l,
    ))?;
    let inner = field_record(b(5.0, 5.0, 25.0, 100.0), fr(6), DISPLAY_EDIT, None);
    let pf = e(add_object(&mut f, 1, inner, Place::Portal(portal), WHO, l))?;
    for id in [bt, bar, tc, wv] {
        let k = spatial_of(&f, id)?.ok_or(format!("{id} not in 0A"))?;
        check(k.ends_with(&format!("{:04X}", id - 1)), || {
            format!("{id}: {k}")
        })?;
    }
    let v = format!("000201{bt:02X}0000000001");
    is(
        &f,
        &format!("04/05/01/0A/0190000A{:04X}", bt - 1),
        Some(v.as_str()),
    )?;
    // v1.11: a button bar's segments are not in it.
    for id in [txt, rect, line, portal, pf, panels[0]]
        .into_iter()
        .chain(segs)
    {
        check(spatial_of(&f, id)?.is_none(), || format!("{id} in 0A"))?;
    }
    // A move rewrites a button's key; a delete removes it.
    e(set_object_bounds(
        &mut f,
        1,
        bt,
        b(410.0, 20.0, 440.0, 110.0),
        WHO,
        l,
    ))?;
    check(
        spatial_of(&f, bt)? == Some(format!("019A0014{:04X}", bt - 1)),
        || format!("{:?}", spatial_of(&f, bt)),
    )?;
    e(delete_objects(&mut f, 1, &[bt, wv], WHO, l))?;
    check(
        spatial_of(&f, bt)?.is_none() && spatial_of(&f, wv)?.is_none(),
        || "deleted".into(),
    )
}

/// X12: a button on a tab panel, the control at 116, 349, stored at 60,
/// 610: its key is at 176, 959; moving the control moves it.
fn x12() -> R {
    let l = lay();
    let mut f = cp(0)?;
    let (tc, panels) = e(fmstore::layouts::add_tab_control(
        &mut f,
        1,
        b(116.0, 349.0, 416.0, 1049.0),
        &[("Un", 54), ("Deux", 71)],
        Place::Auto,
        WHO,
        l,
    ))?;
    let btn = e(button_record(
        b(60.0, 610.0, 90.0, 690.0),
        &go_to_record(GoTo::First),
        None,
    ))?;
    let bt = e(add_object(
        &mut f,
        1,
        btn,
        Place::Container(panels[1]),
        WHO,
        l,
    ))?;
    check(
        spatial_of(&f, bt)? == Some(format!("00B003BF{:04X}", bt - 1)),
        || format!("{:?}", spatial_of(&f, bt)),
    )?;
    e(set_object_bounds(
        &mut f,
        1,
        tc,
        b(126.0, 349.0, 426.0, 1049.0),
        WHO,
        l,
    ))?;
    check(
        spatial_of(&f, bt)? == Some(format!("00BA03BF{:04X}", bt - 1)),
        || format!("{:?}", spatial_of(&f, bt)),
    )?;
    e(delete_objects(&mut f, 1, &[tc], WHO, l))?;
    check(spatial(&f)?.len() == 8, || format!("{:?}", spatial(&f)))
}

// ------------------------------------------------------------ LAY-02 v1.11

/// X13–X14: `AB`, B with face 2 / 4 / 3, then each bit from 8 to 16384:
/// style 1's face is stored as given, mask `7FB7`, and read back.
fn x13_x14() -> R {
    let faces = [2, 4, 3].into_iter().chain((3..15).map(|b| 1u16 << b));
    for face in faces {
        let s = StyledText {
            text: "AB".into(),
            runs: vec![(0, 0), (1, 1)],
            styles: vec![
                CharStyle::new(0, 0, 0, 16, GREY),
                CharStyle::new(STYLE_ALL, 0, face, 16, GREY),
            ],
        };
        let (f, id) = styled(&s)?;
        let runs = val(&f, &format!("04/05/01/05/{id:02X}/01/FF/01"))?.ok_or("FF/01")?;
        check(x(&runs[53..59]) == format!("7FB70000{face:04X}"), || {
            format!("{face:04X}: {}", x(&runs))
        })?;
    }
    Ok(())
}

/// X15–X17 on `CP` with the hand-set order of X09: a field pasted, a
/// button bar drawn (🔸 a web viewer and a slide control likewise), the
/// field moved to the top, then object 5 (`07` = 2) deleted.
fn x15_x17() -> R {
    let l = lay();
    let mut f = cp(8)?;
    let order = [7, 5, 2, 1, 3, 4, 6, 8];
    e(fmstore::layouts::set_tab_order(&mut f, 1, &order, WHO, l))?;
    let hand = ranks(&f)?;
    // X15: appended to `15`, no `07`, the others' `07` unchanged.
    let r = field_record(b(264.0, 591.0, 286.0, 791.0), fr(7), DISPLAY_EDIT, None);
    let fd = e(add_object(&mut f, 1, r, Place::Auto, WHO, l))?;
    let v = |id: u32| format!("000201{id:02X}0000000001");
    is(&f, "04/05/01/15/0009", Some(&v(fd)))?;
    is(&f, &format!("04/05/01/05/{fd:02X}/07"), None)?;
    check(ranks(&f)?[..8] == hand[..], || "07 changed".into())?;
    // X16: the bar appended, without `07`; its segments are not in `15`.
    let steps = [
        go_to_record(GoTo::First),
        go_to_record(GoTo::First),
        go_to_record(GoTo::First),
    ];
    let (bar, segs) = e(fmstore::layouts::add_button_bar(
        &mut f,
        1,
        b(400.0, 10.0, 440.0, 310.0),
        &steps,
        Place::Auto,
        WHO,
        l,
    ))?;
    is(&f, "04/05/01/15/000A", Some(&v(bar)))?;
    is(&f, &format!("04/05/01/05/{bar:02X}/07"), None)?;
    let o = e(read_objects(&f, 1))?;
    check(
        o.tab_order.len() == 10 && segs.iter().all(|s| !o.tab_order.contains(s)),
        || format!("{:?}", o.tab_order),
    )?;
    let wv = e(fmstore::layouts::add_web_viewer(
        &mut f,
        1,
        b(450.0, 10.0, 500.0, 310.0),
        e(fmstore::layouts::text_calc("x"))?,
        Place::Auto,
        WHO,
        l,
    ))?;
    let (sc, _) = e(fmstore::layouts::add_slide_control(
        &mut f,
        1,
        b(510.0, 10.0, 600.0, 310.0),
        2,
        Place::Auto,
        WHO,
        l,
    ))?;
    is(&f, "04/05/01/15/000B", Some(&v(wv)))?;
    is(&f, "04/05/01/15/000C", Some(&v(sc)))?;
    let r = ranks(&f)?;
    check(
        r[..8] == hand[..] && r[8..].iter().all(Option::is_none),
        || format!("{r:?}"),
    )?;
    // X17: moved to the top: no object with `07` is left behind it.
    let before = e(read_objects(&f, 1))?.tab_order;
    e(set_object_bounds(
        &mut f,
        1,
        fd,
        b(112.0, 591.0, 134.0, 791.0),
        WHO,
        l,
    ))?;
    let o = e(read_objects(&f, 1))?;
    check(o.tab_order == before, || format!("{:?}", o.tab_order))?;
    // X17: 5 (`07` = 2) deleted: `15` closes up, the `07` keep the gap.
    e(delete_objects(&mut f, 1, &[5], WHO, l))?;
    let o = e(read_objects(&f, 1))?;
    let want: Vec<u32> = before.iter().copied().filter(|&i| i != 5).collect();
    check(o.tab_order == want, || format!("{:?}", o.tab_order))?;
    is(&f, "04/05/01/15/000B", Some(&v(sc)))?;
    is(&f, "04/05/01/15/000C", None)?;
    let r: Vec<String> = ranks(&f)?.into_iter().flatten().collect();
    check(
        r == ["0001", "0003", "0004", "0005", "0006", "0007", "0008"],
        || format!("{r:?}"),
    )
}

vectors!(LAY02V19:
    x04_x06 = "X04–X06, Y06",
    long_part_list = "long part list",
    x08_y07 = "X08, Y07",
    y05 = "Y05",
    x01_x03 = "X01–X03",
    containers = "v1.5 containers",
    x09_x10 = "v1.10 X09–X10",
    x05_merge = "v1.10 X05 with hand-set objects",
    x11 = "v1.10 X11",
    x12 = "v1.10 X12",
    x13_x14 = "v1.11 X13–X14",
    x15_x17 = "v1.11 X15–X17",
);

#[test]
fn lay02v19_summary() {
    let mut t = common::Tally::default();
    for (id, f) in LAY02V19 {
        let r = f();
        t.check(id, r.is_ok(), || r.err().unwrap_or_default());
    }
    t.skip("X07 (FileMaker opening a file without an 0A entry): not testable here");
    t.skip("0D subtree rebuilt on save, header words 6 and 7, style words 1 and 0D: 🔸");
    t.report("LAY-02 v1.9 writing");
}
