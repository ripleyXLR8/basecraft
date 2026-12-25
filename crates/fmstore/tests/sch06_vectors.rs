//! SCH-06 v1.0–v1.3 vectors: the 15 stored definitions of §2.2 byte for
//! byte (v1.3: all three options in byte 2, V33),
//! the catalog `21` of §2.1, and the 35 black-box vectors of §3
//! (`sch06/vectors.tsv`, from `gen_sch06.py`) on the test file `vls`
//! rebuilt in memory (`sch06/data.tsv`). Run with `--nocapture` for the
//! per-section summary.
#![allow(clippy::panic)]

mod common;

use std::collections::BTreeMap;

use common::Tally;
use fmstore::fields::DataType;
use fmstore::header::Header;
use fmstore::index::Lang;
use fmstore::pages::check_links;
use fmstore::stream::FullKey;
use fmstore::tables::Author;
use fmstore::tree::{ItemKey, build_items, scan_items};
use fmstore::update::{Layout, check_layout};
use fmstore::valuelists::{
    BY_SECOND, CUSTOM, FieldRef, RELATED, RESORT_BLOCK, Resort, SECOND_ONLY, ValueList,
    ValueListFile, VlDef, create_value_list, read_value_list_header, read_value_lists,
    reserve_value_list_id, source_key, value_list_ids, value_list_items, value_list_names,
};

const WHO: Author<'static> = Author {
    user: "user1ab",
    account: "Admin",
};
/// Occurrences `fnd` and `C`.
const FND: u32 = 1_065_089;
const C: u32 = 1_065_090;
const T: u32 = 6;
const N: u32 = 7;
const D: u32 = 8;

fn ok<T, E: std::fmt::Debug>(r: Result<T, E>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("unexpected error: {e:?}"),
    }
}

fn hex(s: &str) -> Vec<u8> {
    let s: String = s.split_whitespace().collect();
    (0..s.len())
        .step_by(2)
        .map(|i| ok(u8::from_str_radix(&s[i..i + 2], 16)))
        .collect()
}

fn p(s: &str) -> FullKey {
    s.split('/').map(hex).collect()
}

fn val(f: &[u8], s: &str) -> Option<Vec<u8>> {
    ok(scan_items(f))
        .into_iter()
        .collect::<BTreeMap<_, _>>()
        .get(&ItemKey::value(p(s)))
        .cloned()
}

/// The §2.2 table, written out: (id, name, `02`).
fn observed() -> Vec<(u32, &'static str, String)> {
    let none = "020100";
    let f1t = |field: &str| {
        format!("01 00 00 0403D00001 {field} 0001 {none} {none} 0001 {none} {none} {none} 017A")
    };
    // v1.2 correction: the second field's options are in byte 2 (the
    // v1.0 table's byte-1 form of f3, f4 and r3 is withdrawn).
    let f2 = |opt: &str| {
        format!(
            "01 00 {opt} 0403D00001 020106 0001 0403D00001 020107 0001 {none} {none} {none} 017A"
        )
    };
    let block = "00 00 00 01 02 01 00 02 01 00 00 01 02 01 00 02 01 00 00 01 00 00";
    vec![
        (
            2,
            "c1",
            format!("00 00 00 {none} {none} 0001 {none} {none} 0001 {none} {none} {none} 017A"),
        ),
        (1, "f1", f1t("020106")),
        (3, "f2", f2("00")),
        (4, "f3", f2("06")),
        (5, "f4", f2("02")),
        (6, "f5", format!("{} {block} 00000002", f1t("020106"))),
        (14, "f8", format!("{} {block} 00000018", f1t("020106"))),
        (15, "f9", format!("{} {block} 00000029", f1t("020106"))),
        (7, "f6", f1t("020107")),
        (8, "f7", f1t("020108")),
        (
            9,
            "r1",
            "01 00 01 0403D00002 020106 0001 020100 020100 0001 0403D00001 020100 020100 017A"
                .into(),
        ),
        (
            10,
            "r2",
            "01 00 00 0403D00002 020106 0001 020100 020100 0001 020100 020100 020100 017A".into(),
        ),
        (
            11,
            "r3",
            // v1.3: related (01) and show only the 2nd (06) in byte 2.
            "01 00 07 0403D00002 020106 0001 0403D00002 020107 0001 0403D00001 020100 020100 017A"
                .into(),
        ),
        (
            12,
            "e1",
            "02 00 00 020100 020100 0001 020100 020100 0001 020100 020101 020101 017A".into(),
        ),
        (
            16,
            "e2",
            "02 00 00 020100 020100 0001 020100 020100 0001 020100 020101 020102 017A".into(),
        ),
    ]
}

/// The definitions of §2.2 built through the API.
fn def(name: &str) -> VlDef {
    let t = FieldRef::new(FND, T);
    let two = |second_options| VlDef {
        second_options,
        second: FieldRef::new(FND, N),
        ..VlDef::field(t)
    };
    let resort = |l| VlDef {
        resort: Some(Resort::new(l)),
        ..VlDef::field(t)
    };
    match name {
        "c1" => VlDef::new(CUSTOM),
        "f1" => VlDef::field(t),
        "f2" => two(0),
        "f3" => two(BY_SECOND | SECOND_ONLY),
        "f4" => two(BY_SECOND),
        "f5" => resort(Lang::Unicode),
        "f8" => resort(Lang::French),
        "f9" => resort(Lang::Swedish),
        "f6" => VlDef::field(FieldRef::new(FND, N)),
        "f7" => VlDef::field(FieldRef::new(FND, D)),
        "r1" => VlDef {
            second_options: RELATED,
            related_from: FND,
            ..VlDef::field(FieldRef::new(C, T))
        },
        "r2" => VlDef::field(FieldRef::new(C, T)),
        "r3" => VlDef {
            second_options: RELATED | BY_SECOND | SECOND_ONLY,
            second: FieldRef::new(C, N),
            related_from: FND,
            ..VlDef::field(FieldRef::new(C, T))
        },
        "e1" => VlDef::external(1, 1),
        "e2" => VlDef::external(1, 2),
        _ => panic!("no list {name}"),
    }
}

fn empty() -> Vec<u8> {
    ok(build_items(Header::new(0x1000), &[], Layout::default()))
}

fn add(f: &mut Vec<u8>, name: &str, values: &[&str]) -> u32 {
    ok(create_value_list(
        f,
        name,
        &def(name),
        values,
        WHO,
        Layout::default(),
    ))
}

/// `vls` after the first 12 lists, and after the cancelled 13, `f8`, `f9`
/// and `e2` (§3 method).
fn build_vls() -> (Vec<u8>, Vec<u8>) {
    let mut f = empty();
    for (i, n) in [
        "f1", "c1", "f2", "f3", "f4", "f5", "f6", "f7", "r1", "r2", "r3", "e1",
    ]
    .into_iter()
    .enumerate()
    {
        let values: &[&str] = if n == "c1" {
            &["b", "a", "-", "Élan", "b", "10"]
        } else {
            &[]
        };
        assert_eq!(add(&mut f, n, values), i as u32 + 1);
    }
    let first = f.clone();
    assert_eq!(ok(reserve_value_list_id(&mut f, Layout::default())), 13);
    for (n, id) in [("f8", 14), ("f9", 15), ("e2", 16)] {
        assert_eq!(add(&mut f, n, &[]), id);
    }
    (first, f)
}

fn build_vlx() -> Vec<u8> {
    let mut f = empty();
    let c = VlDef::new(CUSTOM);
    let vl = ["Marie", "jean", "x", "-", "10", "zzz", "abc123"];
    let vn = ["10", "1,5", "-3", "abc"];
    for (n, v, id) in [("vl", &vl[..], 1), ("vn", &vn[..], 2)] {
        assert_eq!(
            ok(create_value_list(&mut f, n, &c, v, WHO, Layout::default())),
            id
        );
    }
    f
}

/// One open file: its lists, its records (`id`, `t`, `n`, `d`) seen
/// through `fnd` and `C`, the window's current record, and `vlx`.
struct File {
    name: &'static str,
    lists: BTreeMap<u32, ValueList>,
    rows: Vec<(u64, [String; 3])>,
    current: Option<u64>,
    other: Option<Box<File>>,
}

impl ValueListFile for File {
    fn value_lists(&self) -> BTreeMap<u32, ValueList> {
        self.lists.clone()
    }
    fn field(&self, occurrence: u32, field: u32) -> Option<(DataType, Lang)> {
        if occurrence != FND && occurrence != C {
            return None;
        }
        let ty = match field {
            T => DataType::Text,
            N => DataType::Number,
            D => DataType::Date,
            _ => return None,
        };
        Some((ty, Lang::French))
    }
    fn records(&self, _occurrence: u32) -> Vec<u64> {
        self.rows.iter().map(|r| r.0).collect()
    }
    fn value(&self, _occurrence: u32, record: u64, field: u32) -> String {
        let i = (field - T) as usize;
        self.rows
            .iter()
            .find(|r| r.0 == record)
            .map(|r| r.1[i].clone())
            .unwrap_or_default()
    }
    /// `fnd::id = C::g`, `g = Div ( id ; 10 )` (FND-03 §3).
    fn related(&self, from: u32, occurrence: u32) -> Vec<u64> {
        match (from, occurrence, self.current) {
            (FND, C, Some(p)) => self
                .rows
                .iter()
                .map(|r| r.0)
                .filter(|id| id / 10 == p)
                .collect(),
            _ => Vec::new(),
        }
    }
    fn file(&self, name: &str) -> Option<&dyn ValueListFile> {
        if name.eq_ignore_ascii_case(self.name) {
            return Some(self);
        }
        self.other
            .as_deref()
            .filter(|o| name.eq_ignore_ascii_case(o.name))
            .map(|o| o as &dyn ValueListFile)
    }
    fn source(&self, source: u32) -> Option<&dyn ValueListFile> {
        (source == 1)
            .then_some(self.other.as_deref()?)
            .map(|o| o as &dyn ValueListFile)
    }
}

fn rows() -> Vec<(u64, [String; 3])> {
    include_str!("sch06/data.tsv")
        .lines()
        .skip(1)
        .map(|l| {
            let c: Vec<&str> = l.split('\t').collect();
            (
                ok(c[0].parse()),
                [c[1].to_string(), c[2].to_string(), c[3].to_string()],
            )
        })
        .collect()
}

/// Per-section pass / fail, plus the overall [`Tally`].
#[derive(Default)]
struct Sections {
    t: Tally,
    by: BTreeMap<String, (usize, usize)>,
}

impl Sections {
    fn check(&mut self, sec: &str, id: &str, ok: bool, detail: impl FnOnce() -> String) {
        let e = self.by.entry(sec.into()).or_default();
        if ok {
            e.0 += 1;
        } else {
            e.1 += 1;
        }
        self.t.check(id, ok, detail);
    }
    fn report(&self) {
        for (s, (p, f)) in &self.by {
            println!("SCH-06 {s}: {p} passed, {f} failed");
        }
        self.t.report("SCH-06");
    }
}

#[test]
fn sch06_vectors() {
    let mut s = Sections::default();
    let (first, full) = build_vls();

    // §2.2: the 15 definitions, byte for byte.
    let sec = "§2.2 definitions";
    let stored = ok(read_value_lists(&full));
    for (id, name, h) in observed() {
        let bytes = hex(&h);
        let parsed = VlDef::parse(&bytes);
        s.check(
            sec,
            &format!("def {name} round-trip"),
            parsed.as_ref().and_then(VlDef::encode).as_ref() == Some(&bytes),
            || format!("{parsed:?}"),
        );
        s.check(
            sec,
            &format!("def {name} built"),
            def(name).encode().as_ref() == Some(&bytes) && parsed.as_ref() == Some(&def(name)),
            || format!("{:02X?}", def(name).encode()),
        );
        let at = format!("21/05/{id:02X}/02");
        s.check(
            sec,
            &format!("def {name} stored"),
            val(&full, &at).as_ref() == Some(&bytes)
                && stored.get(&id).is_some_and(|l| l.name == name),
            || format!("{:02X?}", val(&full, &at)),
        );
    }
    let f5 = VlDef::parse(&hex(&observed()[5].2));
    s.check(
        sec,
        "def re-sort block and language",
        f5.and_then(|d| d.resort)
            .is_some_and(|r| r.block == RESORT_BLOCK && r.lang() == Some(Lang::Unicode)),
        String::new,
    );
    s.check(
        sec,
        "def refused when cut or extended",
        VlDef::parse(&hex("01 00 00 0403D00001")).is_none()
            && VlDef::parse(&[hex(&observed()[1].2), vec![0]].concat()).is_none(),
        String::new,
    );

    // V33 (v1.3): two-table file, `Clients` = D00002, `Factures` =
    // D00003; related-only from `Clients` puts `04 03 D00002` in the
    // context reference.
    let fac = |f| FieldRef::new(C + 1, f);
    let rel = |second_options, second: Option<u32>| VlDef {
        second_options,
        second: second.map(fac).unwrap_or_default(),
        related_from: if second_options & RELATED != 0 { C } else { 0 },
        ..VlDef::field(fac(6))
    };
    for (name, d, head) in [
        ("ra", rel(RELATED, None), "01 00 01"),
        (
            "rb",
            rel(RELATED | BY_SECOND | SECOND_ONLY, Some(7)),
            "01 00 07",
        ),
        ("rc", rel(RELATED | BY_SECOND, Some(7)), "01 00 03"),
        ("rd", rel(BY_SECOND | SECOND_ONLY, Some(7)), "01 00 06"),
    ] {
        let e = d.encode().unwrap_or_default();
        let ctx = [hex("0403D00002"), hex("020100")].concat();
        let has_ctx = e.windows(ctx.len()).any(|w| w == ctx.as_slice());
        s.check(
            "§2.2 definitions",
            &format!("V33 {name}"),
            e.starts_with(&hex(head))
                && has_ctx == (d.second_options & RELATED != 0)
                && VlDef::parse(&e).as_ref() == Some(&d),
            || format!("{e:02X?}"),
        );
    }

    // §2.1: header and entries.
    let sec = "§2.1 storage";
    let h = ok(read_value_list_header(&full));
    s.check(
        sec,
        "header 00 = 16, 04 = 15, 20 = 01",
        val(&full, "21/01/00") == Some(hex("0110"))
            && h.last_id == Some(16)
            && h.count == 15
            && val(&full, "21/01/04") == Some(hex("0000000F"))
            && h.flag == Some(vec![1]),
        || format!("{h:?}"),
    );
    s.check(
        sec,
        "name index f1 = 12A3 1206 000000",
        val(&full, "21/01/01/12A31206000000") == Some(hex("0101"))
            && h.by_name.len() == 15
            && h.by_name.values().all(|id| stored.contains_key(id)),
        || format!("{:?}", h.by_name),
    );
    s.check(
        sec,
        "id index, 13 skipped",
        val(&full, "21/01/03/0000000E") == Some(hex("010E"))
            && h.by_id
                .keys()
                .copied()
                .eq([1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 14, 15, 16])
            && h.by_id.iter().all(|(k, v)| k == v),
        || format!("{:?}", h.by_id),
    );
    s.check(
        sec,
        "source index 0001 12A31206 0000 = f1",
        source_key(1, "f1") == hex("000112A312060000")
            && val(&full, "21/01/06/000112A312060000") == Some(hex("0101"))
            && h.by_source.get(&source_key(0, "c1")) == Some(&2)
            && h.by_source.get(&source_key(2, "e2")) == Some(&16)
            && h.by_source.len() == 15,
        || format!("{:?}", h.by_source),
    );
    s.check(
        sec,
        "file valid after the writes",
        Header::open(&full).is_ok()
            && check_links(&full).is_ok()
            && check_layout(&full).is_ok_and(|v| v.is_empty()),
        String::new,
    );
    // The short form of an id, as in FileMaker's own files.
    let ids = h.present.len() == 15 && h.present.iter().all(|k| k.len() == 1);
    s.check(sec, "07 one key per id", ids, || format!("{:?}", h.present));
    s.check(
        sec,
        "custom values 03",
        val(&full, "21/05/02/03") == Some(hex("38 57 3B 57 77 57 93 36 3B 34 57 38 57 6B 6A"))
            && stored[&2].values == ["b", "a", "-", "Élan", "b", "10"]
            && stored[&1].values.is_empty()
            && val(&full, "21/05/01/03").is_none(),
        || format!("{:02X?}", val(&full, "21/05/02/03")),
    );
    s.check(
        sec,
        "name taken without case",
        create_value_list(
            &mut full.clone(),
            "F1",
            &VlDef::new(CUSTOM),
            &[],
            WHO,
            Layout::default(),
        )
        .is_err(),
        String::new,
    );

    // §3 vectors.
    let file = |bytes: &[u8], current| File {
        name: "vls",
        lists: ok(read_value_lists(bytes)),
        rows: rows(),
        current,
        other: Some(Box::new(File {
            name: "vlx",
            lists: ok(read_value_lists(&build_vlx())),
            rows: Vec::new(),
            current: None,
            other: None,
        })),
    };
    let j = |v: Vec<String>| v.join("¶");
    let lines: Vec<&str> = include_str!("sch06/vectors.tsv").lines().skip(1).collect();
    assert_eq!(lines.len(), 35);
    for line in lines {
        let c: Vec<&str> = line.split('\t').collect();
        let [id, sec, kind, goto, fname, list, expected] = c[..] else {
            panic!("bad row {line}");
        };
        let stage1 = id.starts_with('V') && id < "V24";
        let bytes = if stage1 { &first } else { &full };
        let goto: u64 = goto.parse().unwrap_or(1);
        let f = file(bytes, Some(goto));
        let items = |f: &File, l: &str| j(value_list_items(f, fname, l));
        let count = |f: &File| f.related(FND, C).len();
        let got = match kind {
            "names" => j(value_list_names(&f, fname)),
            "ids" => j(value_list_ids(&f, fname)
                .iter()
                .map(u32::to_string)
                .collect()),
            "ids_names" => format!(
                "{}|{}",
                j(value_list_ids(&f, fname)
                    .iter()
                    .map(u32::to_string)
                    .collect()),
                j(value_list_names(&f, fname))
            ),
            "items" => items(&f, list),
            "isempty" => {
                let v = items(&f, list);
                format!("{v}|{}", u8::from(v.is_empty()))
            }
            "related" => format!("{goto}|{}|{}", count(&f), items(&f, list)),
            "window" => {
                // The window on a one-record found set: record 11.
                let w = file(bytes, Some(11));
                let lists: Vec<String> = list.split(',').map(|l| items(&w, l)).collect();
                let ct: Vec<String> = w
                    .related(FND, C)
                    .into_iter()
                    .map(|r| w.value(C, r, T))
                    .filter(|t| !t.is_empty())
                    .collect();
                if id == "W01" {
                    format!("11|1|{}|{}|{}", count(&w), j(ct), lists[0])
                } else {
                    format!("11|{}|{}", count(&w), lists.join("|"))
                }
            }
            k => panic!("kind {k}"),
        };
        s.check(sec, id, got == expected, || {
            format!("\n    got      {got}\n    expected {expected}")
        });
    }
    s.report();
}
