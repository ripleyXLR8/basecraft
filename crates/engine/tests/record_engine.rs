//! What a record keeps and shows: styles that follow a value (APP-11,
//! CAL-11), found sets of a replace, texts read in the file's formats,
//! summaries, ids and counts written, open storage (REC-08).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use calc::Value;
use engine::replace::{FindReplace, ReplaceWith, replace_all, replace_from_layout};
use engine::{Database, FoundSet, Refusal, Styled, rep_key};
use fmp12::schema::{DataType, DateOrder, Locale, SummaryOp};
use fmp12::schema_edit::{FieldSpec, FieldType};
use fmstore::styled::{CharStyle, mask};

type File = (fmp12::File, Database, u32);

fn new_file() -> File {
    let file = fmp12::File::from_bytes(fmp12::schema_edit::new_file("P").unwrap()).unwrap();
    let db = Database::load(&file).unwrap();
    let t = db.tables[0].id;
    (file, db, t)
}

fn add(f: &mut File, spec: &FieldSpec) -> u32 {
    f.1.add_field(&mut f.0, f.2, spec).unwrap()
}

fn unstored(name: &str, dt: DataType, calc: &str) -> FieldSpec {
    let mut s = FieldSpec::calculated(name, dt, calc);
    if let FieldType::Calculated { stored, .. } = &mut s.field_type {
        *stored = false;
    }
    s
}

fn french() -> Locale {
    Locale {
        language: 24,
        date_order: DateOrder::Dmy,
        decimal: ',',
        list_separator: ';',
        thousands: '\u{A0}',
        am: String::new(),
        pm: String::new(),
        ..Locale::default()
    }
}

fn record(db: &mut Database, t: u32, values: &[(u32, &str)]) -> usize {
    let r = db.new_record(t).unwrap();
    let values: Vec<(u32, String)> = values.iter().map(|(f, v)| (*f, v.to_string())).collect();
    db.set_values(t, r, &values);
    r
}

fn bold(text: &str, range: std::ops::Range<usize>) -> Styled {
    let mut s = Styled::plain(text);
    s.apply_chars(range, CharStyle::plain(16, [0x28, 0x28, 0x28, 0xFF]), |c| {
        c.set_face_attr(mask::BOLD, true);
    });
    s
}

fn occurrence(db: &Database, t: u32) -> u32 {
    let mut of = db.occurrences.iter().filter(|o| o.base_table == t);
    of.next().unwrap().id
}

fn eval(db: &Database, t: u32, r: usize, src: &str) -> String {
    db.eval_source(src, t, occurrence(db, t), Some(r)).to_text()
}

fn reload(file: &fmp12::File, db: &Database) -> (fmp12::File, Database) {
    let file = file.replaced(db.save(file).unwrap()).unwrap();
    let db = Database::load(&file).unwrap();
    (file, db)
}

/// Replace All splices the runs once per match, as Replace & Find Again.
#[test]
fn replace_all_keeps_the_runs() {
    let mut f = new_file();
    let tf = add(&mut f, &FieldSpec::new("t", DataType::Text));
    let (_, mut db, t) = f;
    let a = record(&mut db, t, &[(tf, "foo BAR foo")]);
    let b = record(&mut db, t, &[(tf, "foo")]);
    db.set_styled(t, a, tf, Some(bold("foo BAR foo", 4..7)));
    db.set_styled(t, b, tf, Some(bold("foo", 0..3)));
    let q = FindReplace {
        find: "foo".into(),
        replace: "x".into(),
        ..Default::default()
    };
    assert_eq!(
        replace_all(&mut db, t, &[a, b], &[tf], &q, (&Default::default(), &[])),
        3
    );
    assert_eq!(db.styled_rep(t, a, tf, 1), Some(bold("x BAR x", 2..5)));
    assert_eq!(db.styled_rep(t, b, tf, 1), Some(bold("x", 0..1)));
}

/// A text with many styles and alignments is saved, and comes back with
/// them.
#[test]
fn a_text_with_many_styles_is_saved() {
    use fmstore::styled::{ParaStyle, align, para};
    let mut f = new_file();
    let tf = add(&mut f, &FieldSpec::new("t", DataType::Text));
    let (file, mut db, t) = f;
    let text = "ab\r".repeat(600);
    let r = record(&mut db, t, &[(tf, &text)]);
    let first = bold(&text, 1..2).chars;
    let sides = [align::CENTER, align::RIGHT].map(|a| ParaStyle::new(para::ALIGN, 1.0, a));
    let mut s = Styled::plain(&text);
    for i in 0..600 {
        s.chars
            .extend([(3 * i, first[0].1), (3 * i + 1, first[1].1)]);
        s.paras.push((3 * i, sides[i as usize % 2]));
    }
    db.set_styled(t, r, tf, Some(s.clone()));
    let (_, db) = reload(&file, &db);
    assert_eq!(db.styled_rep(t, 0, tf, 1), Some(s));
}

/// APP-11 §2.4: a stored calculation that copies a value follows its runs,
/// set by the Format menu or by a styled result over the same text.
#[test]
fn stored_calculations_follow_the_runs() {
    let mut f = new_file();
    let tf = add(&mut f, &FieldSpec::new("t", DataType::Text));
    let cf = add(&mut f, &FieldSpec::calculated("c", DataType::Text, "t"));
    let (_, mut db, t) = f;
    let r = record(&mut db, t, &[(tf, "ab")]);
    db.set_styled(t, r, tf, Some(bold("ab", 0..2)));
    let css = |db: &Database| eval(db, t, r, "GetAsCSS ( c )");
    assert!(css(&db).contains("font-weight: bold"), "{}", css(&db));
    assert!(db.styled_rep(t, r, cf, 1).is_some());
    db.set_styled(t, r, tf, None);
    assert!(!css(&db).contains("bold"), "{}", css(&db));
    let v = db.eval_source("TextStyleAdd ( t ; Bold )", t, 0, Some(r));
    db.store_styles(t, r, tf, &v);
    assert!(css(&db).contains("font-weight: bold"), "{}", css(&db));
}

/// CAL-11 v1.2 §2.8: a font the file does not know, in a global too.
#[test]
fn a_global_keeps_an_unknown_font() {
    let mut f = new_file();
    let mut g = FieldSpec::new("g", DataType::Text);
    g.storage.global = true;
    let g = add(&mut f, &g);
    let (_, mut db, t) = f;
    let r = record(&mut db, t, &[(g, "Abc")]);
    let v = db.eval_source("TextFont ( \"Abc\" ; \"NoSuchFontQ\" )", t, 0, Some(r));
    db.store_styles(t, r, g, &v);
    let css = eval(&db, t, r, "GetAsCSS ( g )");
    assert!(css.contains("NoSuchFontQ"), "{css}");
}

/// Replace Field Contents keeps the calculation's styles (CAL-11), and the
/// calculation sees the window's found set (CAL-17 §2.8, SCR-13 V03).
#[test]
fn replace_by_calculation() {
    let mut f = new_file();
    let tf = add(&mut f, &FieldSpec::new("t", DataType::Text));
    let nf = add(&mut f, &FieldSpec::new("n", DataType::Text));
    let (_, mut db, t) = f;
    for v in ["a", "b", "c", "d", "e"] {
        record(&mut db, t, &[(tf, v)]);
    }
    let to = occurrence(&db, t);
    let records = [4, 1, 3];
    let found = FoundSet {
        table: t,
        records: &records,
        sort: &[],
    };
    let mut replace = |f: u32, source: &str| {
        let with = ReplaceWith::Calc {
            source: source.into(),
            to,
        };
        let pairs = records.map(|r| (r, r));
        replace_from_layout(&mut db, to, found, &pairs, (to, f), &with, false).unwrap()
    };
    let src = "Get ( RecordNumber ) & GetNthRecord ( t ; 1 )";
    assert_eq!(replace(nf, src), 3);
    replace(tf, "TextStyleAdd ( t ; Bold )");
    let n = |r| db.value(t, r, nf).to_text();
    assert_eq!([n(4), n(1), n(3), n(0)], ["1e", "2e", "3e", ""]);
    assert_eq!(
        db.styled_rep(t, 1, tf, 1).unwrap().chars[0].1.mask(),
        mask::BOLD
    );
    assert!(db.styled_rep(t, 0, tf, 1).is_none());
}

/// CAL-02 §2, CAL-15 XR16, GT04, V03: a field's text is read as the same
/// literal is, in the file's formats.
#[test]
fn stored_texts_are_read_in_the_files_formats() {
    let mut f = new_file();
    let ids = [DataType::Number, DataType::Date, DataType::Time]
        .map(|dt| add(&mut f, &FieldSpec::new(&format!("{dt:?}"), dt)));
    let (_, mut db, t) = f;
    db.locale = french();
    let r = record(
        &mut db,
        t,
        &[
            (ids[0], "1.5e3"),
            (ids[1], "31 12 2019"),
            (ids[2], "2:30 PM"),
        ],
    );
    let read = |src: &str| eval(&db, t, r, src);
    assert_eq!(read("GetAsNumber ( Number )"), "153");
    assert_eq!(read("IsValid ( Date )"), "0");
    assert_eq!(read("GetAsNumber ( Time ) = 52200"), "0");
    db.set_values(t, r, &[(ids[0], "n.d.".into())]);
    assert_eq!(eval(&db, t, r, "Number & \"\""), "n.d.");
}

/// CAL-15 SF01, SF02, SF08, SF09: the separator and the 12-hour form stay
/// in results, in stored values and in what reads them.
#[test]
fn dates_and_times_keep_their_form() {
    let mut f = new_file();
    let d = add(&mut f, &FieldSpec::new("d", DataType::Date));
    let h = add(&mut f, &FieldSpec::new("h", DataType::Time));
    let day = "GetAsDate ( \"12.31.2019\" )";
    let cd = add(&mut f, &FieldSpec::calculated("cd", DataType::Date, day));
    let ct = add(&mut f, &FieldSpec::calculated("ct", DataType::Text, day));
    let half = "GetAsTime ( \"2:30 PM\" )";
    let ch = add(&mut f, &unstored("ch", DataType::Text, half));
    let (_, mut db, t) = f;
    db.locale = Locale::default();
    let r = record(&mut db, t, &[(d, "12.31.2019"), (h, "2:30 PM")]);
    let raw = |f| db.field_text(t, r, f, 1);
    assert_eq!(
        [raw(cd), raw(ct), raw(ch)],
        ["12.31.2019", "12.31.2019", "2:30 PM"]
    );
    assert_eq!(eval(&db, t, r, "d & \"|\" & h"), "12.31.2019|2:30 PM");
    assert_eq!(eval(&db, t, r, "GetAsText ( d + 1 )"), "1/1/2020");
}

/// CAL-04 §2.1, FD05: an unknown table is 106, an unknown field 102; `$`
/// names have no case (CAL-01 §2.6), in a calculation field too.
#[test]
fn names_in_calculations() {
    let mut f = new_file();
    add(&mut f, &FieldSpec::new("n", DataType::Number));
    let source = "Let ( [ $Total = 2 ] ; $total * 2 )";
    let c = add(&mut f, &unstored("c", DataType::Number, source));
    let (_, mut db, t) = f;
    let r = record(&mut db, t, &[]);
    assert_eq!(db.value(t, r, c).to_text(), "4");
    let code = |n: &str| {
        let src = format!("EvaluationError ( Evaluate ( \"{n}\" ) )");
        eval(&db, t, r, &src)
    };
    assert_eq!(code("nope::a"), "106");
    assert_eq!(code("P::NoSuch"), "102");
}

/// Only the result type of a stored calculation changes: evaluated again.
#[test]
fn a_new_result_type_is_evaluated() {
    let mut f = new_file();
    let source = "Date ( 1 ; 2 ; 2026 )";
    let c = add(&mut f, &FieldSpec::calculated("c", DataType::Date, source));
    let (mut file, mut db, t) = f;
    let r = record(&mut db, t, &[]);
    (file, db) = reload(&file, &db);
    let spec = FieldSpec::calculated("c", DataType::Number, source);
    db.set_field(&mut file, t, c, &spec).unwrap();
    let day = calc::value::day_number(2026, 1, 2).to_string();
    assert_eq!(db.value(t, r, c).to_text(), day);
}

/// FND-06 S04: a total over every repetition, together or one by one; a
/// List keeps the numbers as entered.
#[test]
fn summaries_of_repetitions_and_entries() {
    let mut f = new_file();
    let mut spec = FieldSpec::new("rp", DataType::Number);
    spec.storage.repetitions = 2;
    let rp = add(&mut f, &spec);
    let n = add(&mut f, &FieldSpec::new("n", DataType::Number));
    add(&mut f, &FieldSpec::summary("s", SummaryOp::Total, rp));
    let i = add(&mut f, &FieldSpec::summary("i", SummaryOp::Total, rp));
    add(&mut f, &FieldSpec::summary("l", SummaryOp::List, n));
    let (_, mut db, t) = f;
    db.locale = Locale::default();
    calc::functions::set_use_system_formats(false);
    // « Individually ».
    let def = &mut db.tables[0]
        .fields
        .iter_mut()
        .find(|f| f.id == i)
        .unwrap()
        .def;
    def.summary_raw[1] |= 0x02;
    record(
        &mut db,
        t,
        &[(rp, "10"), (rep_key(rp, 2), "1"), (n, "1.50")],
    );
    record(&mut db, t, &[(rp, "20"), (rep_key(rp, 2), "2"), (n, "007")]);
    assert_eq!(eval(&db, t, 0, "s"), "33");
    assert_eq!(eval(&db, t, 0, "l"), "1.50\r007");
    assert_eq!(eval(&db, t, 0, "i"), "30");
    assert_eq!(eval(&db, t, 0, "GetRepetition ( i ; 2 )"), "3");
}

/// APP-13 I24: a container's file name is no text to find.
#[test]
fn quick_find_leaves_containers_out() {
    let mut f = new_file();
    let c = add(&mut f, &FieldSpec::new("c", DataType::Container));
    let tf = add(&mut f, &FieldSpec::new("t", DataType::Text));
    let (_, mut db, t) = f;
    let a = record(&mut db, t, &[(tf, "x")]);
    let b = record(&mut db, t, &[(tf, "jean")]);
    db.insert_file(t, a, c, 1, "jean.jpg", b"x".to_vec());
    let to = u64::from(occurrence(&db, t));
    let show = |id: u64, f: u32| fmp12::layouts::LayoutObject {
        id,
        kind: fmp12::layouts::kind::FIELD,
        field: Some((0x10_4000 | to, u64::from(f), 1)),
        ..Default::default()
    };
    let mut layout = db.layouts[0].clone();
    layout.objects = vec![show(1, c), show(2, tf)];
    assert_eq!(engine::quick_find(&db, &layout, "jean").unwrap(), [b]);
}

/// LAY-03 v1.14 §2.11.2 (V65, V76): what does not read is refused.
#[test]
fn an_entry_that_does_not_read_is_refused() {
    let mut f = new_file();
    let ids = [DataType::Date, DataType::Time, DataType::Timestamp]
        .map(|dt| add(&mut f, &FieldSpec::new(&format!("{dt:?}"), dt)));
    let (_, mut db, t) = f;
    db.locale = Locale::default();
    let [d, h, ts] = ids;
    calc::functions::set_use_system_formats(false);
    let typed = |f, s: &str| db.entered_text(t, f, s);
    assert_eq!(typed(d, "abc"), Err(Refusal::Date("12/25/2013".into())));
    assert!(matches!(typed(d, "2/30/2024"), Err(Refusal::Date(_))));
    assert!(matches!(typed(h, "abc"), Err(Refusal::Time(_))));
    assert!(matches!(
        typed(ts, "1/31/2024 99"),
        Err(Refusal::Timestamp(_))
    ));
    assert_eq!(typed(h, "8:75").as_deref(), Ok("8:75"));
    assert_eq!(typed(d, " ").as_deref(), Ok(" "));
}

/// LAY-03 §2.2, §2.4: a value that is none of the field's type shows only
/// as entered.
#[test]
fn formats_leave_other_values_empty() {
    use cal01::display::{DateFormat, NumberStyle};
    let mut f = fmp12::formats::Format::new_default();
    let show = |f: &fmp12::formats::Format, dt| {
        let v = engine::typed_in("abc", dt, &Locale::default());
        engine::format::apply_stored(f, &v, dt, Some("abc"), &Locale::default()).map(|x| x.0)
    };
    assert_eq!(show(&f, DataType::Number), None);
    assert_eq!(show(&f, DataType::Date), None);
    f.fmt.number.style = NumberStyle::Decimal;
    f.fmt.date = DateFormat::SystemLong;
    assert_eq!(show(&f, DataType::Number).as_deref(), Some(""));
    assert_eq!(show(&f, DataType::Date).as_deref(), Some(""));
    assert_eq!(show(&f, DataType::Text), None);
}

/// CAL-20 G02, CAL-41a §2.1, SCH-05 §2.4: ids of occurrences, tables of
/// ExecuteSQL, open files.
#[test]
fn design_functions_name_the_file() {
    let mut f = new_file();
    add(&mut f, &FieldSpec::new("n", DataType::Number));
    f.1.add_occurrence(&mut f.0, f.2, "C").unwrap();
    let (_, mut db, t) = f;
    let r = record(&mut db, t, &[]);
    let of = |n: &str| {
        let o = db.occurrences.iter().find(|o| o.name == n).unwrap();
        0x10_4000 + o.id
    };
    let (p, c) = (of("P"), of("C"));
    assert_eq!(p, 1_065_089);
    let ids = eval(&db, t, r, "TableIDs ( \"\" )");
    let mut ids: Vec<&str> = ids.split('\r').collect();
    ids.sort_unstable();
    assert_eq!(ids, [p.to_string(), c.to_string()]);
    let sql = |db: &Database, q: &str| {
        let src = format!("ExecuteSQLe ( \"{q}\" ; \"\" ; \"\" )");
        eval(db, t, r, &src)
    };
    let id = "SELECT TableId FROM FileMaker_Tables WHERE TableName = 'C'";
    assert_eq!(sql(&db, id), c.to_string());
    for o in &mut db.occurrences {
        o.name.push_str("_main");
    }
    assert_eq!(sql(&db, "SELECT COUNT(*) FROM P_main"), "1");
    let gone = sql(&db, "SELECT COUNT(*) FROM P");
    assert!(gone.contains("FQL0002"), "{gone}");
    // A calculation field, as a script, sees every open file.
    let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
    db.windows.file = "P".into();
    db.windows.all = vec![pair("K1", "K1"), pair("P", "P"), pair("P", "P - 2")];
    db.windows.hidden = vec!["E1".into(), "k1".into()];
    assert_eq!(eval(&db, t, r, "DatabaseNames"), "P\rK1\rE1");
}

/// REC-01 §2.2.1, §4: ids given are never given again; a commit counts
/// when no value changed.
#[test]
fn ids_and_counts_are_written() {
    let mut f = new_file();
    let n = add(&mut f, &FieldSpec::new("n", DataType::Number));
    let (file, mut db, t) = f;
    record(&mut db, t, &[(n, "1")]);
    let (file, mut db) = reload(&file, &db);
    let last = db.tables[0].records[0].id;
    let gone = db.new_record(t).unwrap();
    db.delete_records(t, &[gone]);
    let before = db.tables[0].records[0].modifications;
    db.set_values(t, 0, &[(n, "1".into())]);
    db.commit_record(t, 0);
    db.commit_record(t, 0);
    let now = db.tables[0].records[0].modifications;
    assert!(now > before);
    let (_, mut db) = reload(&file, &db);
    assert_eq!(db.tables[0].records[0].modifications, now);
    let r = db.new_record(t).unwrap();
    assert_eq!(db.tables[0].records[r].id, last + 2);
}

/// REC-04 §2.4, REC-05 §2.6: one line per key, `?` last, every repetition.
#[test]
fn the_index_has_one_line_per_key() {
    let mut f = new_file();
    let mut n = FieldSpec::new("n", DataType::Number);
    n.storage.repetitions = 2;
    let n = add(&mut f, &n);
    let h = add(&mut f, &FieldSpec::new("h", DataType::Time));
    let tf = add(&mut f, &FieldSpec::new("t", DataType::Text));
    let (_, mut db, t) = f;
    db.locale = Locale::default();
    for (x, y, z) in [
        ("1.50", "9:00:00", "b\ra"),
        ("abc", "5h", "A"),
        ("1.5", "10:00:00", "-"),
        ("xyz", "", ""),
    ] {
        record(&mut db, t, &[(n, x), (h, y), (tf, z)]);
    }
    record(&mut db, t, &[(rep_key(n, 2), "-3")]);
    assert_eq!(db.index_values(t, n), ["-3", "1.50", "?"]);
    assert_eq!(db.index_values(t, h), ["9:00:00", "10:00:00", "?"]);
    assert_eq!(db.index_values(t, tf), ["-", "a", "b"]);
}

/// REC-08 §2.1, §2.3, H06: the field's own folder, the `DPI:` line, and a
/// lost file put back by inserting it again.
#[test]
fn open_storage() {
    use fmstore::containers::create_container_field;
    // 3 × 2, `pHYs` 3780 per metre (96 dpi).
    let mut png =
        b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x03\0\0\0\x02\x08\0\0\0\0\0\0\0\0".to_vec();
    png.extend(b"\0\0\0\x09pHYs\0\0\x0e\xc4\0\0\x0e\xc4\x01\0\0\0\0");
    png.extend(b"\0\0\0\0IDAT\0\0\0\0\0\0\0\0IEND\xaeB`\x82");
    let dir = std::env::temp_dir().join(format!("basecraft-l19-open-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let (file, db, t) = new_file();
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    let mut bytes = file.bytes().to_vec();
    let layout = Default::default();
    let occ = occurrence(&db, t);
    let own = Some(("docs/", occ));
    let (c, _) = create_container_field(&mut bytes, t, "fE", own, who, layout).unwrap();
    let file = file.replaced(bytes).unwrap();
    let mut db = Database::load(&file).unwrap();
    db.read_external_containers(&dir);
    let a = record(&mut db, t, &[]);
    db.insert_file(t, a, c, 1, "p.png", png.clone());
    assert_eq!(
        eval(&db, t, a, "GetAsText ( fE )"),
        "remote:p.png\rsize:3,2\rDPI:96\rPNGf:docs/p.png"
    );
    let b = record(&mut db, t, &[]);
    db.insert_file(t, b, c, 1, "hello.txt", b"Hello".to_vec());
    let written = db.write_external_containers(&dir).unwrap();
    assert_eq!(written.len(), 2);
    let hello = written
        .iter()
        .find(|p| p.ends_with("docs/hello.txt"))
        .unwrap();
    let (_, mut db) = reload(&file, &db);
    // The file is lost; inserting it again gives it back to both records.
    std::fs::remove_file(hello).unwrap();
    db.read_external_containers(&dir);
    let again = record(&mut db, t, &[]);
    db.insert_file(t, again, c, 1, "hello.txt", b"Hello".to_vec());
    let raw = |r| db.tables[0].raw(r, c).cloned();
    assert_eq!(raw(again), raw(b));
    let back = db.write_external_containers(&dir).unwrap();
    assert_eq!(back, std::slice::from_ref(hello));
    assert_eq!(std::fs::read(hello).unwrap(), b"Hello");
    let Value::Container(v) = db.value(t, b, c) else {
        panic!("no container");
    };
    assert_eq!(v.data, b"Hello");
    std::fs::remove_dir_all(&dir).unwrap();
}

/// SCR-12 v1.6 F21: another occurrence of the same table without a
/// relationship is not linked: it stands for no record.
#[test]
fn an_unrelated_occurrence_shows_nothing() {
    let mut f = new_file();
    let n = add(&mut f, &FieldSpec::new("n", DataType::Number));
    let u = f.1.add_occurrence(&mut f.0, f.2, "U").unwrap();
    let (_, mut db, t) = f;
    let r = record(&mut db, t, &[(n, "1")]);
    let own = occurrence(&db, t);
    assert_eq!(db.row_record(own, r, own), Some(r));
    assert_eq!(db.row_record(own, r, u), None);
    assert!(engine::replace::replaced_records(&db, own, &[r], u).is_empty());
}

/// CAL-10b §2.1: a line separator parts the keys of a match value too.
#[test]
fn a_line_separator_parts_match_keys() {
    let mut f = new_file();
    let k = add(&mut f, &FieldSpec::new("k", DataType::Text));
    let (mut file, mut db, t) = f;
    let c = db.add_table(&mut file, "C").unwrap();
    let ck = FieldSpec::new("k", DataType::Text);
    let ck = db.add_field(&mut file, c, &ck).unwrap();
    let (to, cto) = (occurrence(&db, t), occurrence(&db, c));
    let rel = fmp12::schema_edit::RelationshipSpec::equal(to, k, cto, ck);
    db.add_relationship(&mut file, &rel).unwrap();
    let r = record(&mut db, t, &[(k, "a\u{2028}b")]);
    let related = ["a", "x", "b"].map(|v| record(&mut db, c, &[(ck, v)]));
    assert_eq!(db.related(to, r, cto), [related[0], related[2]]);
}
