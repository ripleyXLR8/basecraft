use super::*;
use fmp12::layouts::{Bounds, Part};
use fmp12::schema::{Summary, SummaryOp};

const T: u32 = 130;
const NAME: u32 = 1;
const CITY: u32 = 2;
const AMOUNT: u32 = 3;
const TOTAL: u32 = 4;

thread_local! {
    /// Makes `Out::font` act as if no TrueType face were installed.
    pub(crate) static NO_SYSTEM_FONTS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn field(id: u32, name: &str, kind: u8, dt: u8) -> engine::Field {
    let def = fmp12::schema::Field {
        name: name.into(),
        options: vec![kind, dt],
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

fn obj(id: u64, top: f64, left: f64, f: Option<u32>, text: Option<&str>) -> LayoutObject {
    LayoutObject {
        id,
        kind: if f.is_some() { 1 } else { 2 },
        bounds: Bounds {
            top,
            left,
            bottom: top + 18.0,
            right: left + 120.0,
        },
        field: f.map(|f| (0x104000 | T as u64, f as u64, 1)),
        text: text.map(str::to_string),
        ..Default::default()
    }
}

fn part(kind: u64, top: f64, height: f64) -> Part {
    Part {
        kind,
        top,
        height,
        ..Default::default()
    }
}

/// People with a report layout: header, sub-summary by City, body, grand
/// summary, footer.
fn db(rows: &[(&str, &str, &str)]) -> Database {
    let mut total = field(TOTAL, "Total", 3, 2);
    total.def.summary_raw = fmp12::schema::Field::summary_bytes(Summary {
        op: SummaryOp::Total,
        field: AMOUNT,
    });
    let mut t = engine::Table::new(
        T,
        "People",
        vec![
            field(NAME, "Name", 1, 1),
            field(CITY, "City", 1, 1),
            field(AMOUNT, "Amount", 1, 2),
            total,
        ],
    );
    for (n, c, a) in rows {
        let r = t.new_record();
        t.records[r].values = [(NAME, n), (CITY, c), (AMOUNT, a)]
            .into_iter()
            .filter(|(_, v)| !v.is_empty())
            .map(|(k, v)| (k, v.to_string()))
            .collect();
    }
    let mut sub = part(part::LEADING_SUB_SUMMARY, 40.0, 20.0);
    sub.break_field = Some((T, CITY));
    let layout = Layout {
        id: 1,
        name: "Report".into(),
        table_occurrence: 0x104000 | T as u64,
        width: 500.0,
        parts: vec![
            part(part::HEADER, 0.0, 40.0),
            sub,
            part(part::BODY, 60.0, 20.0),
            part(part::TRAILING_GRAND_SUMMARY, 80.0, 20.0),
            part(part::FOOTER, 100.0, 20.0),
        ],
        objects: vec![
            obj(1, 10.0, 0.0, None, Some("People (report)")),
            obj(2, 41.0, 0.0, None, Some("City: <<City>>")),
            obj(3, 41.0, 200.0, Some(TOTAL), None),
            obj(4, 61.0, 0.0, Some(NAME), None),
            obj(5, 61.0, 200.0, Some(AMOUNT), None),
            obj(6, 81.0, 0.0, None, Some("Grand")),
            obj(7, 81.0, 200.0, Some(TOTAL), None),
            obj(
                8,
                101.0,
                0.0,
                None,
                Some("Page {{PageNumber}} of {{PageCount}}"),
            ),
        ],
        ..Default::default()
    };
    Database {
        tables: vec![t],
        occurrences: vec![fmp12::graph::TableOccurrence {
            id: T,
            name: "People".into(),
            base_table: T,
            ..Default::default()
        }],
        relationships: vec![],
        custom_functions: Default::default(),
        base_folder: String::new(),
        encrypted_at_rest: false,
        pictures: Default::default(),
        saved: Default::default(),
        recalc: Default::default(),
        windows: Default::default(),
        external_lists: Default::default(),
        external: Default::default(),
        origin: None,
        joins: Default::default(),
        layouts: vec![layout],
        themes: vec![],
        value_lists: vec![],
        accounts: vec![],
        data_entry: Default::default(),
        access: Default::default(),
        privilege_sets: vec![],
        locale: Default::default(),
    }
}

const PEOPLE: [(&str, &str, &str); 5] = [
    ("Ada", "Rome", "10"),
    ("Bob", "Paris", "20"),
    ("Cy", "Rome", "30"),
    ("Di", "Oslo", "40"),
    ("Ed", "Rome", ""),
];

fn sorted(db: &Database) -> Vec<usize> {
    let mut found: Vec<usize> = (0..db.tables[0].records.len()).collect();
    engine::sort(db, T, &mut found, &[(CITY, Order::Ascending)]);
    found
}

#[test]
fn parts_follow_preview_order() {
    let db = db(&PEOPLE);
    let found = sorted(&db);
    let sort = [(CITY, Order::Ascending)];
    let pages = paginate(&db, &db.layouts[0], &found, &sort, &Paper::letter());
    assert_eq!(pages.len(), 1);
    let kinds: Vec<(u64, Option<usize>)> = pages[0]
        .bands
        .iter()
        .map(|b| (db.layouts[0].parts[b.part].kind, b.record))
        .collect();
    // Oslo: Di; Paris: Bob; Rome: Ada, Cy, Ed.
    let s = part::LEADING_SUB_SUMMARY;
    let b = part::BODY;
    assert_eq!(
        kinds,
        vec![
            (part::HEADER, Some(3)),
            (s, Some(3)),
            (b, Some(3)),
            (s, Some(1)),
            (b, Some(1)),
            (s, Some(0)),
            (b, Some(0)),
            (b, Some(2)),
            (b, Some(4)),
            (part::TRAILING_GRAND_SUMMARY, Some(3)),
            (part::FOOTER, Some(4)),
        ]
    );
    // Footer sits at the bottom of the printable area.
    assert_eq!(pages[0].bands.last().unwrap().y, 720.0 - 20.0);
    // Unsorted: no sub-summaries.
    let pages = paginate(&db, &db.layouts[0], &[0, 1, 2], &[], &Paper::letter());
    assert_eq!(pages[0].bands.len(), 1 + 3 + 1 + 1);
}

fn page_count(pdf: &[u8]) -> usize {
    pdf.windows(13).filter(|w| w == b"/Type /Page\r\n").count()
}

/// The PDF as text: its bytes, then each page's content streams inflated,
/// each `<glyphs> Tj` shown as `(text) Tj` through its font's ToUnicode
/// map (text escaped as in a PDF string).
fn view(pdf: &[u8]) -> String {
    String::from_utf8_lossy(pdf).into_owned() + &page_views(pdf).concat()
}

/// Each page's content streams as [`view`] shows them, in object order.
fn page_views(pdf: &[u8]) -> Vec<String> {
    use fmstore::pdf::{PdfObj, PdfReader};
    use std::collections::HashMap;
    let rd = PdfReader::parse(pdf).unwrap();
    let get = |o: &PdfObj| rd.resolve(o).unwrap();
    let mut pages = Vec::new();
    for &n in rd.xref.keys() {
        let Some(page) = rd.object(n) else { continue };
        if page.get("Type").and_then(PdfObj::name) != Some("Page") {
            continue;
        }
        pages.push(String::new());
        let Some(out) = pages.last_mut() else {
            continue;
        };
        let res = get(page.get("Resources").unwrap());
        let mut fonts: HashMap<String, HashMap<String, String>> = HashMap::new();
        if let Some(f) = res.get("Font") {
            for (name, font) in get(f).dict().unwrap() {
                let uni = get(get(font).get("ToUnicode").unwrap()).decoded().unwrap();
                let uni = String::from_utf8(uni).unwrap();
                let map = uni
                    .lines()
                    .filter_map(|l| {
                        let (g, u) = l.strip_prefix('<')?.split_once("> <")?;
                        let u: Vec<u16> = (0..u.len() - 1)
                            .step_by(4)
                            .map(|i| u16::from_str_radix(&u[i..i + 4], 16).unwrap())
                            .collect();
                        Some((g.to_string(), String::from_utf16(&u).ok()?))
                    })
                    .collect();
                fonts.insert(name.clone(), map);
            }
        }
        let streams = match get(page.get("Contents").unwrap()) {
            PdfObj::Array(a) => a.iter().map(get).collect(),
            s => vec![s],
        };
        let mut font = String::new();
        for st in streams {
            for line in String::from_utf8(st.decoded().unwrap()).unwrap().lines() {
                out.push('\n');
                if line.ends_with(" Tf")
                    && let Some(f) = line.strip_prefix('/').and_then(|l| l.split(' ').next())
                {
                    font = f.to_string();
                }
                let Some(hex) = line.strip_prefix('<').and_then(|l| l.strip_suffix("> Tj")) else {
                    out.push_str(line);
                    continue;
                };
                out.push('(');
                for i in (0..hex.len()).step_by(4) {
                    for c in fonts[&font][&hex[i..i + 4]].chars() {
                        if matches!(c, '(' | ')' | '\\') {
                            out.push('\\');
                        }
                        out.push(c);
                    }
                }
                out.push_str(") Tj");
            }
        }
    }
    pages
}

/// `/BaseFont` of font resource `name` (`FN1`…) of the first page.
fn base_font(pdf: &[u8], name: &str) -> String {
    use fmstore::pdf::{PdfObj, PdfReader};
    let rd = PdfReader::parse(pdf).unwrap();
    let get = |o: &PdfObj| rd.resolve(o).unwrap();
    let page = rd
        .xref
        .keys()
        .filter_map(|&n| rd.object(n))
        .find(|o| o.get("Type").and_then(PdfObj::name) == Some("Page"))
        .unwrap();
    let fonts = get(get(page.get("Resources").unwrap()).get("Font").unwrap());
    let font = get(fonts.get(name).unwrap());
    font.get("BaseFont").unwrap().name().unwrap().to_string()
}

fn has(pdf: &[u8], s: &str) -> bool {
    view(pdf).contains(s)
}

#[test]
fn pdf_smoke() {
    let db = db(&PEOPLE);
    let found = sorted(&db);
    let (bytes, n) = pdf(
        &db,
        &Charts::new(),
        1,
        &found,
        &[(CITY, Order::Ascending)],
        &Paper::letter(),
        None,
    )
    .unwrap();
    // PRN-02 §2.2: no options stored in a step, PDF 1.6; CR LF line ends.
    assert!(bytes.starts_with(b"%PDF-1.6\r\n"));
    assert!(bytes.ends_with(b"%%EOF\r\n"));
    assert_eq!((n, page_count(&bytes)), (1, 1));
    for s in [
        "(People \\(report\\)) Tj",
        "(City: Rome) Tj",
        "(Ada) Tj",
        "(Grand) Tj",
        "(Page 1 of 1) Tj",
    ] {
        assert!(has(&bytes, s), "{s}");
    }
    // Sub-summary totals: Oslo 40, Paris 20, Rome 40; grand total 100.
    assert!(has(&bytes, "(20) Tj") && has(&bytes, "(40) Tj") && has(&bytes, "(100) Tj"));
}

/// Without an installed TrueType face (the web build) text is drawn in
/// egui's bundled Ubuntu Light, embedded with its ToUnicode map.
#[test]
fn pdf_text_in_the_fallback_font() {
    NO_SYSTEM_FONTS.with(|c| c.set(true));
    let db = db(&PEOPLE);
    let found = sorted(&db);
    let (bytes, _) = pdf(&db, &Charts::new(), 1, &found, &[], &Paper::letter(), None).unwrap();
    NO_SYSTEM_FONTS.with(|c| c.set(false));
    assert!(base_font(&bytes, "FN1").ends_with("Ubuntu-Light"));
    for s in ["(People \\(report\\)) Tj", "(Ada) Tj", "(Page 1 of 1) Tj"] {
        assert!(has(&bytes, s), "{s}");
    }
}

/// A graphic object (kind 3) prints its picture from the file's store,
/// once per PDF however many pages show it; `\r` breaks text lines.
#[test]
fn pdf_pictures_and_line_breaks() {
    let mut db = db(&PEOPLE);
    let mut bmp = b"BM".to_vec();
    for v in [62u32, 0, 54, 40, 1, 1] {
        bmp.extend(v.to_le_bytes());
    }
    bmp.extend(1u16.to_le_bytes());
    bmp.extend(24u16.to_le_bytes());
    bmp.extend([0; 24]);
    bmp.extend([0, 255, 0, 0]);
    db.pictures.insert(
        7,
        fmp12::containers::Stored {
            streams: [(*b"BMPf", bmp)].into(),
            ..Default::default()
        },
    );
    let l = &mut db.layouts[0];
    l.objects[0].text = Some("Two\rlines".into());
    let mut g = obj(9, 2.0, 300.0, None, None);
    g.kind = 3;
    g.picture = Some(7);
    l.objects.push(g);
    let found = sorted(&db);
    let paper = Paper::letter();
    let (bytes, _) = pdf(&db, &Charts::new(), 1, &found, &[], &paper, None).unwrap();
    assert!(has(&bytes, "(Two) Tj") && has(&bytes, "(lines) Tj"));
    // 120 × 18 at (36 + 300, 36 + 2) from the top-left corner; the
    // 1 × 1 picture at 1 pt per pixel, centred (PRN-02 §2.8.2).
    assert!(has(
        &bytes,
        "1 0 0 1 336 38 cm\nq\n1 0 0 -1 59.5 9.5 cm\n/Fm1 Do\nQ"
    ));
    assert!(has(
        &bytes,
        "/Width 1\r\n\t/Height 1\r\n\t/BitsPerComponent 8\r\n\t/ColorSpace /DeviceRGB\r\n"
    ));
    // Its one green pixel.
    let rd = fmstore::pdf::PdfReader::parse(&bytes).unwrap();
    let images: Vec<Vec<u8>> = rd
        .xref
        .keys()
        .filter_map(|&n| rd.object(n))
        .filter(|o| o.get("Subtype").and_then(|s| s.name()) == Some("Image"))
        .map(|o| o.decoded().unwrap())
        .collect();
    assert_eq!(images, [vec![0, 255, 0]]);
}

/// A button's icon prints as vector outlines in the icon colour (the
/// text colour without one), its label beside it; an icon-only popover
/// button prints no label.
#[test]
fn pdf_button_icons() {
    use fmp12::layouts::{Icon, icon_position};
    let mut db = db(&PEOPLE);
    let svg = br#"<svg viewBox="0 0 24 24"><g class="fm_fill"><path d="M3 10 L21 10 L21 14 L3 14 Z"/></g></svg>"#;
    db.pictures
        .insert(5, fmp12::containers::Stored::new_icon("minus.svg", svg));
    let l = &mut db.layouts[0];
    let mut b = obj(20, 2.0, 300.0, None, Some("Go"));
    b.kind = 10;
    b.icon = Some(Icon {
        picture: 5,
        size: 12,
        position: icon_position::LEFT,
    });
    l.objects.push(b);
    let mut p = obj(21, 2.0, 440.0, None, Some("Hidden"));
    p.kind = 14;
    p.icon = Some(Icon {
        picture: 5,
        size: 12,
        position: icon_position::ICON_ONLY,
    });
    l.objects.push(p);
    let (bytes, _) = pdf(
        &db,
        &Charts::new(),
        1,
        &sorted(&db),
        &[],
        &Paper::letter(),
        None,
    )
    .unwrap();
    // An icon (PRN-02 §2.8.6: clipped to its 24 × 24 view) filled black
    // (the text colour): the minus bar's outline, even-odd.
    let v = view(&bytes);
    let icon = "0 0 m\n24 0 l\n24 24 l\n0 24 l\nh\nW\nn\n0 0 0 rg\n";
    let path = &v[v.find(icon).expect("icon") + icon.len()..];
    let path = &path[..path.find("Q\n").unwrap()];
    assert!(
        path.contains(" m\n") && path.ends_with(" l\nh\nf*\n"),
        "{path}"
    );
    assert!(has(&bytes, "(Go) Tj"));
    assert!(!has(&bytes, "(Hidden) Tj"));
}

/// Style runs of a text object (FORMAT.md §10): "Big" 24 pt bold red,
/// " ital" italic; a centred second paragraph.
#[test]
fn pdf_styled_text() {
    let mut db = db(&PEOPLE);
    let style = |mask: u16, face: u16, size: u16, rgba: [u8; 4]| {
        let mut v: Vec<u8> = [mask, 0, face, size]
            .iter()
            .flat_map(|x| x.to_be_bytes())
            .collect();
        v.extend(rgba);
        v.push(0);
        v
    };
    let block = |runs: &[(u32, u32)], styles: &[Vec<u8>]| {
        let mut b = (runs.len() as u32).to_be_bytes().to_vec();
        for (s, i) in runs {
            b.extend(s.to_be_bytes());
            b.extend(i.to_be_bytes());
        }
        b.extend((styles.len() as u32).to_be_bytes());
        for st in styles {
            b.extend(1u32.to_be_bytes());
            b.extend((st.len() as u32).to_be_bytes());
            b.extend(st);
        }
        b
    };
    let mut centre = vec![0u8; 36];
    centre[1] = 0x80;
    centre[29] = 2;
    let o = &mut db.layouts[0].objects[0];
    o.text = Some("Big ital\rSecond".into());
    o.text_runs = vec![
        (
            1,
            block(
                &[(0, 0), (3, 1)],
                &[
                    // LAY-02 v1.10: stored face bits, bold 1, italic 2.
                    style(0x16, 1, 24, [255, 0, 0, 255]),
                    style(0x10, 2, 0, [0; 4]),
                ],
            ),
        ),
        (2, block(&[(0, 0), (9, 1)], &[vec![0; 36], centre])),
    ];
    let found = sorted(&db);
    let (bytes, _) = pdf(&db, &Charts::new(), 1, &found, &[], &Paper::letter(), None).unwrap();
    // Each run piece is its own text object (PRN-02 §2.8.4) in its face's
    // font: "Big" red, 24 pt, bold; " ital" black, italic.
    let v = view(&bytes);
    let object = |tj: &str| {
        let end = v.find(tj).expect(tj);
        let start = v[..end].rfind("BT\n").unwrap();
        let font = v[start..end].rsplit_once("/").unwrap().1;
        let font = &font[..font.find(' ').unwrap()];
        (v[start..end].to_string(), base_font(&bytes, font))
    };
    let (big, font) = object("(Big) Tj");
    assert!(
        big.contains("1 0 0 rg\n") && big.contains(" 24 Tf\n"),
        "{big}"
    );
    assert!(font.ends_with("-Bold"), "{font}");
    let (ital, font) = object("( ital) Tj");
    assert!(
        ital.contains("0 0 0 rg\n") && ital.contains(" 12 Tf\n"),
        "{ital}"
    );
    assert!(font.ends_with("-Italic"), "{font}");
    assert!(has(&bytes, "(Second) Tj"));
}

#[test]
fn running_totals_in_bodies_and_sub_summaries() {
    // Total becomes a running total restarting for each City group.
    let mut db = db(&PEOPLE);
    let mut raw = vec![1, 0x15, 2, 1, 0, 0, 0, 0, 2, 1, AMOUNT as u8, 0, 0, 0, 0, 1];
    raw.extend([
        4,
        3,
        0xD0,
        0,
        (T - 128) as u8,
        0x7F,
        2,
        1,
        CITY as u8,
        0,
        0,
        0,
        0,
        1,
    ]);
    db.tables[0].fields[3].def.summary_raw = raw;
    let found = sorted(&db);
    let sort = [(CITY, Order::Ascending)];
    let layout = &db.layouts[0];
    let pages = paginate(&db, layout, &found, &sort, &Paper::letter());
    let shown = |kind: u64| -> Vec<String> {
        pages[0]
            .bands
            .iter()
            .filter(|b| layout.parts[b.part].kind == kind)
            .map(|b| {
                let f = (0x104000 | T as u64, TOTAL as u64, 1);
                field_text(&db, layout, &found, &sort, b, f, &Default::default())
            })
            .collect()
    };
    // Oslo: Di 40; Paris: Bob 20; Rome: Ada 10, Cy 30, Ed (empty).
    assert_eq!(shown(part::BODY), ["40", "20", "10", "40", "40"]);
    assert_eq!(shown(part::LEADING_SUB_SUMMARY), ["40", "20", "40"]);
    // Unsorted, it does not restart.
    let all = [3, 1, 0, 2, 4];
    let pages = paginate(&db, layout, &all, &[], &Paper::letter());
    let body: Vec<String> = pages[0]
        .bands
        .iter()
        .filter(|b| layout.parts[b.part].kind == part::BODY)
        .map(|b| {
            field_text(
                &db,
                layout,
                &all,
                &[],
                b,
                (0x104000 | T as u64, TOTAL as u64, 1),
                &Default::default(),
            )
        })
        .collect();
    assert_eq!(body, ["40", "60", "70", "100", "100"]);
}

/// Two records on a layout whose body is 600 pt with option 64 and holds a
/// 30-line text filling 73–527 (lines of 15 pt from 75, padding 2):
/// record 2 has 60 pt left on page 1 (720 − 40 − 600 − 20), so its cut
/// falls after L3.
fn cut_db() -> Database {
    let mut db = db(&[("Ada", "X", "1"), ("Bob", "X", "1")]);
    let l = &mut db.layouts[0];
    l.parts[2].height = 600.0;
    l.parts[2].options = 64;
    for p in &mut l.parts[3..] {
        p.top += 580.0;
    }
    for o in &mut l.objects[5..] {
        o.bounds.top += 580.0;
        o.bounds.bottom += 580.0;
    }
    let text: Vec<String> = (1..=30).map(|k| format!("L{k}")).collect();
    let mut t = obj(9, 73.0, 300.0, None, Some(&text.join("\r")));
    t.bounds.bottom = 527.0;
    l.objects.push(t);
    db
}

/// PRN-01 v1.6 §2.7 (PR12, PR13): a body cut across pages (option 64) is
/// drawn on both, clipped at the cut: its text splits between its lines,
/// each line wholly on one page, none printed twice.
#[test]
fn cut_text_splits_between_lines() {
    let db = cut_db();
    let (bytes, n) = pdf(&db, &Charts::new(), 1, &[0, 1], &[], &Paper::letter(), None).unwrap();
    assert_eq!(n, 2);
    let pages = page_views(&bytes);
    let count = |p: &str, k: usize| p.matches(&format!("(L{k}) Tj")).count();
    let first: Vec<usize> = (1..=30).filter(|&k| count(&pages[0], k) == 2).collect();
    // Page 1: record 1 whole, record 2's first lines; page 2 the rest.
    assert_eq!(first, [1, 2, 3]);
    for k in 1..=30 {
        assert_eq!(count(&pages[0], k) + count(&pages[1], k), 2, "L{k}");
    }
}

/// PRN-01 v1.7 §2.7 (PR14): beside the 30 lines (15 pt from 15 in the
/// body), a text `G1…G12` half a line lower (from 22.5). The cut (60)
/// falls inside G3 (52.5–67.5): it is raised to G3's top, L3 (45–60) is
/// printed whole on page 1, G3 and L4 on page 2; no line is printed
/// twice or split.
#[test]
fn line_across_the_cut_moves_whole() {
    let mut db = cut_db();
    let g: Vec<String> = (1..=12).map(|k| format!("G{k}")).collect();
    let mut t = obj(10, 80.5, 450.0, None, Some(&g.join("\r")));
    // 12 lines of 15 pt and 2 pt of padding: lines from 82.5.
    t.bounds.bottom = 264.5;
    db.layouts[0].objects.push(t);
    let paper = Paper::letter();
    let (bytes, n) = pdf(&db, &Charts::new(), 1, &[0, 1], &[], &paper, None).unwrap();
    assert_eq!(n, 2);
    let pages = page_views(&bytes);
    let count = |p: &str, s: &str| p.matches(&format!("({s}) Tj")).count();
    let first = |pre: &str, n: usize| -> Vec<usize> {
        (1..=n)
            .filter(|&k| count(&pages[0], &format!("{pre}{k}")) == 2)
            .collect()
    };
    assert_eq!(first("L", 30), [1, 2, 3]);
    assert_eq!(first("G", 12), [1, 2]);
    for (pre, n) in [("L", 30), ("G", 12)] {
        for k in 1..=n {
            let s = format!("{pre}{k}");
            assert_eq!(count(&pages[0], &s) + count(&pages[1], &s), 2, "{s}");
        }
    }
    // Page 1's piece: clipped at the page's limit (60), lines from the
    // raised cut (52.5) on left out.
    let (out, _, _) = drawn(
        &db,
        &Charts::new(),
        1,
        &[0, 1],
        &[],
        &paper,
        &PrintOptions::default(),
    )
    .unwrap();
    let g1 = out.pages[0]
        .groups
        .iter()
        .find(|g| g.cut.is_some())
        .unwrap();
    let top = g1.bounds.top;
    assert_eq!(
        (g1.bounds.bottom - top, g1.cut.map(|c| c - top)),
        (60.0, Some(52.5))
    );
}

/// PRN-01 v1.6 §2.7 (PR13): a text with a fill and a 2-point border
/// crossing the cut is drawn on both pages, clipped at the cut: page 1
/// keeps the fill and the top and side borders (the bottom one is past
/// the clip), page 2 the fill, sides and bottom (the top one above it).
#[test]
fn cut_box_open_at_the_cut() {
    use fmp12::theme::{Length, NORMAL, Rgba, SELF, Theme, Unit, Value, prop};
    let mut db = cut_db();
    let mut own = fmp12::theme::Props::new();
    let red = Value::Color(Rgba {
        r: 1.0,
        g: 0.0,
        b: 0.0,
        a: 1.0,
    });
    own.insert(prop::BACKGROUND_COLOR, red.clone());
    for i in 0..4 {
        own.insert(prop::BORDER_COLOR + i, red.clone());
        let w = Length {
            value: 2.0,
            unit: Unit::Pt,
        };
        own.insert(prop::BORDER_WIDTH + i, Value::Length(w));
    }
    let mut theme = Theme::default();
    theme
        .styles
        .insert((0, String::new()), [((SELF, NORMAL), own)].into());
    db.themes = vec![theme];
    let paper = Paper::letter();
    let (out, _, _) = drawn(
        &db,
        &Charts::new(),
        1,
        &[0, 1],
        &[],
        &paper,
        &PrintOptions::default(),
    )
    .unwrap();
    let ml = paper.margins[3];
    // The cut band's group on page `i`: its height, the text's fill and
    // its horizontal borders' y, in the group's coordinates.
    let piece = |i: usize| {
        let g = out.pages[i]
            .groups
            .iter()
            .find(|g| g.bounds.top > 0.0)
            .unwrap();
        let ours = |s: &&Shape| (s.bounds().left - (ml + 300.0)).abs() < 1e-6;
        let fill = g
            .shapes
            .iter()
            .filter(ours)
            .any(|s| matches!(s, Shape::Path { fill: Some(_), .. }));
        let mut rules: Vec<f64> = g
            .shapes
            .iter()
            .filter(ours)
            .filter(|s| {
                matches!(
                    s,
                    Shape::Path {
                        geometry: Geometry::Line,
                        ..
                    }
                )
            })
            .filter(|s| s.bounds().top == s.bounds().bottom)
            .map(|s| s.bounds().top)
            .collect();
        rules.sort_by(f64::total_cmp);
        (g.bounds.bottom - g.bounds.top, fill, rules)
    };
    let (h1, fill1, r1) = piece(0);
    let (h2, fill2, r2) = piece(1);
    assert!(fill1 && fill2);
    assert_eq!(r1.len(), 2, "{r1:?}");
    assert_eq!(r2.len(), 2, "{r2:?}");
    // Page 1: top border inside, bottom border past the clip.
    assert!(r1[0] >= 0.0 && r1[0] < h1 && r1[1] > h1, "{h1} {r1:?}");
    // Page 2: top border above the clip, bottom border inside.
    assert!(r2[0] < 0.0 && r2[1] > 0.0 && r2[1] <= h2, "{h2} {r2:?}");
}

#[test]
fn page_breaks_at_paper_size() {
    let names: Vec<String> = (0..100).map(|i| format!("P{i}")).collect();
    let rows: Vec<(&str, &str, &str)> = names.iter().map(|n| (n.as_str(), "X", "1")).collect();
    let db = db(&rows);
    let found: Vec<usize> = (0..100).collect();
    // 720 pt minus header 40 and footer 20 leaves 33 bodies a page;
    // 100 bodies and the grand summary need 4 pages.
    let (bytes, n) = pdf(&db, &Charts::new(), 1, &found, &[], &Paper::letter(), None).unwrap();
    assert_eq!((n, page_count(&bytes)), (4, 4));
    assert!(has(&bytes, "/Count 4"));
    assert!(has(&bytes, "(Page 4 of 4) Tj"));
    assert!(has(&bytes, "(P99) Tj"));
    // Landscape letter: 540 - 60 = 480, 24 a page: 5 pages.
    let (_, n) = pdf(
        &db,
        &Charts::new(),
        1,
        &found,
        &[],
        &Paper::letter().landscape(),
        None,
    )
    .unwrap();
    assert_eq!(n, 5);
    let (_, n) = pdf(
        &db,
        &Charts::new(),
        1,
        &found,
        &[],
        &Paper::a4().with_margins(0.0),
        None,
    )
    .unwrap();
    assert_eq!(n, 3);
    // Empty found set: one page with header, grand summary and footer.
    let (bytes, n) = pdf(&db, &Charts::new(), 1, &[], &[], &Paper::letter(), None).unwrap();
    assert_eq!(n, 1);
    assert!(has(&bytes, "(Grand) Tj"));
}

/// File › Print Setup… (PRN-01 v1.9 §2.8): the paper and orientation
/// chosen give the PDF's `MediaBox`; A4 portrait by default (§2.3), and a
/// landscape A4 page is 571 points high inside 12-point margins (§2.7).
#[test]
fn page_setup_paper() {
    let a4 = PageSetup::default().paper([12.0; 4]);
    assert_eq!((a4.width, a4.height), (595.0, 842.0));
    let wide = PageSetup {
        landscape: true,
        ..PageSetup::default()
    }
    .paper([12.0; 4]);
    assert_eq!((wide.width, wide.height), (842.0, 595.0));
    assert_eq!(wide.height - wide.margins[0] - wide.margins[2], 571.0);
    let db = db(&[("A", "X", "1")]);
    let letter = PageSetup {
        size: 1,
        landscape: true,
    };
    for (setup, media) in [
        (PageSetup::default(), "[ 0 0 595 842 ]"),
        (letter, "[ 0 0 792 612 ]"),
    ] {
        let paper = setup.paper([12.0; 4]);
        let (bytes, _) = pdf(&db, &Charts::new(), 1, &[0], &[], &paper, None).unwrap();
        assert!(has(&bytes, media), "{media}");
    }
}

#[test]
fn template_list_layout() {
    let dir =
        std::path::PathBuf::from(r"C:\Program Files\FileMaker\FileMaker Pro\DynamicTemplates");
    let path = dir.join("Assets").join("en.fmp12");
    if !path.exists() {
        return;
    }
    let mut db = Database::open(path).unwrap();
    let ti = db.tables.iter().position(|t| t.name == "Assets").unwrap();
    let tid = db.tables[ti].id;
    let name = db.tables[ti].field_by_name("Name").unwrap().id;
    let price = db.tables[ti].field_by_name("Price").unwrap().id;
    for (n, p) in [("Laptop", "1200"), ("Desk", "300.5")] {
        let r = db.new_record(tid).unwrap();
        db.tables[ti].records[r].values.insert(name, n.into());
        db.tables[ti].records[r].values.insert(price, p.into());
    }
    let layout = db
        .layouts
        .iter()
        .find(|l| l.name == "Asset List")
        .unwrap()
        .id;
    let (bytes, n) = pdf(
        &db,
        &Charts::new(),
        layout,
        &[0, 1],
        &[],
        &Paper::letter().landscape(),
        None,
    )
    .unwrap();
    assert_eq!((n, page_count(&bytes)), (1, 1));
    for s in [
        "(Laptop) Tj",
        "(Desk) Tj",
        "(Purchase Date) Tj",
        // The total with the field object's currency format. The object
        // uses the system's separators (flag 4000, LAY-03 v1.3 §2.9), so
        // on the default (French) system locale FileMaker shows it
        // grouped with a narrow no-break space and a decimal comma.
        "($1\u{202F}500,50) Tj",
    ] {
        assert!(has(&bytes, s), "{s}");
    }
    // Themed: the body text is not plain black everywhere.
    assert!(has(&bytes, " rg\n"));
}

/// The charts of `fmp12/tests/fixtures/charts.fmp12` (made in FileMaker
/// Pro 26) in a PDF: titles, legends, category labels and filled marks.
#[test]
fn charts_in_pdf() {
    let f = fmp12::File::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fmp12/tests/fixtures/charts.fmp12"
    ))
    .unwrap();
    let mut db = engine::Database::load(&f).unwrap();
    let charts = Charts::new();
    let l = db.layouts.iter().position(|l| l.name == "Sales").unwrap();
    // The body (110–768, 658 pt) holds four rows of charts; with
    // « Autoriser le chevauchement » (64), as in PR16, it is cut across
    // pages.
    db.layouts[l].parts[1].options = 64;
    let layout = &db.layouts[l];
    let t = db
        .table_of((layout.table_occurrence & 0xFFF) as u32)
        .unwrap();
    let found: Vec<usize> = (0..t.records.len()).collect();
    // Letter landscape (612 pt tall, 540 printable): page 1 holds the
    // body's first 540 pt, so the lowest row of charts (485–635 in the
    // body) is cut and its labels (680) are on page 2.
    let paper = Paper::letter().landscape();
    let (bytes, _) = pdf(&db, &charts, layout.id, &found, &[], &paper, None).unwrap();
    let pv = page_views(&bytes);
    assert!(!pv[0].contains("(North) Tj") && pv[1].contains("(North) Tj"));
    // PRN-01 v1.7 (PR16): a chart crossing the cut is drawn on both pages,
    // clipped, at the same place and scale: its shapes on page 2 are those
    // of page 1 moved up by the cut.
    let (out, _, _) = drawn(
        &db,
        &charts,
        layout.id,
        &found,
        &[],
        &paper,
        &PrintOptions::default(),
    )
    .unwrap();
    let cut_group = |i: usize| {
        out.pages[i]
            .groups
            .iter()
            .find(|g| g.bounds.top > 0.0)
            .unwrap()
    };
    let (g1, g2) = (cut_group(0), cut_group(1));
    let cut = g1.bounds.bottom - g1.bounds.top;
    let across = g1.shapes.iter().any(|s| {
        let b = s.bounds();
        b.top < cut
            && b.bottom > cut
            && g2.shapes.iter().any(|t| {
                let c = t.bounds();
                (c.top - (b.top - cut)).abs() < 1e-6
                    && (c.bottom - c.top - (b.bottom - b.top)).abs() < 1e-6
                    && c.left == b.left
            })
    });
    assert!(across && cut == 540.0, "{cut}");
    for s in [
        "(Two series) Tj",
        "(Cost) Tj",
        "(Jan) Tj",
        "(May) Tj",
        "(North) Tj",
        "(200) Tj",
        // Filled marks: polygons (pie slices, areas) as filled icon paths
        // in their 24 × 24 view (PRN-02 §2.8.6).
        "\n0 0 m\n24 0 l\n24 24 l\n0 24 l\nh\nW\nn\n",
        " l\nh\nf*\n",
    ] {
        assert!(has(&bytes, s), "{s}");
    }
}

/// CHT-01 v1.1 §2.4: a *Bulles* series takes its X data and radius from its
/// own sub-nodes; without X data, from the chart's.
#[test]
fn bubbles_use_their_own_data() {
    use fmstore::charts::{SUB_0004, bubble_radius, y_data};
    let f = fmp12::File::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fmp12/tests/fixtures/charts.fmp12"
    ))
    .unwrap();
    let db = engine::Database::load(&f).unwrap();
    let l = db.layouts.iter().find(|l| l.name == "Sales").unwrap();
    let o = l.objects.iter().find(|o| o.id == 11).unwrap();
    let mut c = o.chart.as_deref().unwrap().clone();
    c.set_calc(bubble_radius(2, 1), c.calc(y_data(1)).cloned());
    c.set_calc(SUB_0004, c.calc(y_data(2)).cloned());
    let to = (l.table_occurrence & 0xFFF) as u32;
    let d = chart::data(&db, &c, to, &[0, 1, 2], Some(0));
    let (a, b) = (&d.bubbles[0], &d.bubbles[1]);
    assert_eq!(a.radius, d.series[0].1);
    // Series 2 has no radius: the size BaseCraft wrote before v1.1.
    assert_eq!(b.radius, d.series[1].1);
    assert!(a.x.len() == 3 && b.x.is_empty());
}

/// CHT-02 §2.2, byte 161: a chart's X labels at 45° in the PDF, turned about
/// their start; its Y title a quarter turn.
#[test]
fn chart_labels_turn_in_pdf() {
    let f = fmp12::File::open(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../fmp12/tests/fixtures/charts.fmp12"
    ))
    .unwrap();
    let mut db = engine::Database::load(&f).unwrap();
    let l = db.layouts.iter().position(|l| l.name == "Sales").unwrap();
    let id = db.layouts[l].id;
    let made = |db: &Database| {
        pdf(db, &Charts::new(), id, &[0], &[], &Paper::letter(), None)
            .unwrap()
            .0
    };
    let flat = made(&db);
    assert!(
        !has(&flat, "0.707")
            && has(
                &flat,
                "
0 -1 1 0 "
            )
    );
    for o in &mut db.layouts[l].objects {
        if let Some(s) = o.chart.as_mut().and_then(|c| c.settings.as_mut()) {
            s.set_x_label_angle(45).unwrap();
        }
    }
    assert!(has(
        &made(&db),
        "
0.707"
    ));
}

/// `Get ( PageNumber )` and `Get ( PageCount )` while saving as PDF, in a
/// footer calculation and in symbols (any case); 0 and nothing after.
#[test]
fn page_flags_while_printing() {
    let mut db = db(&PEOPLE);
    let mut c = field(9, "PageLabel", 2, 1);
    c.calc = Some("\"P\" & Get ( PageNumber ) & \"/\" & Get ( PageCount )".into());
    db.tables[0].fields.push(c);
    let l = &mut db.layouts[0];
    l.objects.push(obj(9, 101.0, 200.0, Some(9), None));
    l.objects.push(obj(
        10,
        101.0,
        350.0,
        None,
        Some("{{pagenumber}} {{No Such}} {{x"),
    ));
    let found = sorted(&db);
    // Room for header, footer and two body rows a page.
    let paper = Paper {
        height: 72.0 + 40.0 + 20.0 + 45.0,
        ..Paper::letter()
    };
    let (bytes, n) = pdf(&db, &Charts::new(), 1, &found, &[], &paper, None).unwrap();
    assert_eq!(n, 3);
    for s in [
        "(Page 1 of 3) Tj",
        "(Page 3 of 3) Tj",
        "(P1/3) Tj",
        "(P2/3) Tj",
        "(P3/3) Tj",
        "(2 {{No Such}} {{x) Tj",
    ] {
        assert!(has(&bytes, s), "{s}");
    }
    let get = |f: &str| {
        db.eval_source(&format!("Get ( {f} )"), T, T, None)
            .to_text()
    };
    assert_eq!(
        (get("PageNumber"), get("PageCount")),
        ("0".into(), String::new())
    );
}

/// PRN-01 v1.2 §2.5 through `fmstore::paginate`: « page break before
/// each occurrence », title header and leading grand summary, hide when
/// printing and slide left.
#[test]
fn prn01_breaks_titles_hiding_sliding() {
    let mut db = db(&PEOPLE);
    let found = sorted(&db);
    let sort = [(CITY, Order::Ascending)];
    db.layouts[0].parts[1].options = fmstore::layouts::PART_PAGE_BREAK_BEFORE;
    let pages = paginate(&db, &db.layouts[0], &found, &sort, &Paper::letter());
    // Oslo, Paris, Rome: each group but the first on a new page.
    assert_eq!(pages.len(), 3);

    let l = &mut db.layouts[0];
    l.parts[1].options = 0;
    l.parts.insert(0, part(part::TITLE_HEADER, 0.0, 30.0));
    l.parts
        .insert(2, part(part::LEADING_GRAND_SUMMARY, 70.0, 10.0));
    let l = &db.layouts[0];
    let pages = paginate(&db, l, &found, &sort, &Paper::letter());
    let kinds: Vec<u64> = pages[0]
        .bands
        .iter()
        .map(|b| l.parts[b.part].kind)
        .collect();
    assert_eq!(
        kinds[..3],
        [
            part::TITLE_HEADER,
            part::LEADING_GRAND_SUMMARY,
            part::LEADING_SUB_SUMMARY
        ]
    );
    assert_eq!(pages[0].bands[1].y, 30.0);
    assert_eq!(pages[0].bands[2].y, 40.0);
    // Page 1's room: 720 less title header 30, leading summary 10 and
    // footer 20; page 2 has the header (40) instead.
    let rows: Vec<(String, &str, &str)> = (0..60).map(|i| (format!("P{i}"), "X", "1")).collect();
    let rows: Vec<(&str, &str, &str)> = rows.iter().map(|r| (r.0.as_str(), r.1, r.2)).collect();
    let mut many = self::db(&rows);
    many.layouts[0].parts = l.parts.clone();
    let all: Vec<usize> = (0..60).collect();
    let pages = paginate(&many, &many.layouts[0], &all, &[], &Paper::letter());
    let bodies = |p: &Page| {
        p.bands
            .iter()
            .filter(|b| many.layouts[0].parts[b.part].kind == part::BODY)
            .count()
    };
    // (720 - 30 - 10 - 20) / 20 = 33 on page 1; (720 - 40 - 20) / 20 = 33.
    assert_eq!((bodies(&pages[0]), bodies(&pages[1])), (33, 27));

    let mut db = self::db(&PEOPLE);
    let l = &mut db.layouts[0];
    l.objects[3].options = fmp12::layouts::SLIDE_LEFT;
    l.objects[4].options = fmp12::layouts::SLIDE_LEFT;
    l.objects[5].options = fmp12::layouts::HIDE_WHEN_PRINTING;
    let l = &db.layouts[0];
    let body = l
        .objects
        .iter()
        .filter(|o| (60.0..80.0).contains(&o.bounds.top));
    let at = printed(
        l,
        body,
        |_| Some("Ada".into()),
        |_, s| 10.0 * s.len() as f64,
    );
    // Name shrinks to 30; Amount keeps its 80-point gap after it.
    assert_eq!((at[&4].left, at[&4].right), (0.0, 30.0));
    assert_eq!(at[&5].left, 110.0);
    let (bytes, _) = pdf(&db, &Charts::new(), 1, &[0], &[], &Paper::letter(), None).unwrap();
    assert!(has(&bytes, "(Ada) Tj"));
    assert!(!has(&bytes, "(Grand) Tj"));
}

/// PRN-01 v1.9 §2.8: « Numéroter les pages à partir de : 5 » numbers the
/// first page 5 (`{{PageNumber}}`); the page count is unchanged.
#[test]
fn first_page_number() {
    let db = db(&PEOPLE);
    let found = sorted(&db);
    let sort = [(CITY, Order::Ascending)];
    let paper = Paper::letter();
    let five = PrintOptions {
        first_page: 5,
        ..Default::default()
    };
    let (bytes, n) = pdf_from(&db, &Charts::new(), 1, &found, &sort, &paper, None, &five).unwrap();
    assert_eq!((n, page_count(&bytes)), (1, 1));
    let pages = page_views(&bytes);
    assert!(pages[0].contains("(Page 5 of 1) Tj"), "{}", pages[0]);
    // The default stays 1.
    let (bytes, _) = pdf(&db, &Charts::new(), 1, &found, &sort, &paper, None).unwrap();
    assert!(page_views(&bytes)[0].contains("(Page 1 of 1) Tj"));
}

/// LAY-09 v1.5 §2.5: a text object holding `data`, pasted as layout XML
/// with `<TextObj flags>` (none when `flags` is `None`) into a layout of
/// the blank file, as read back: its stored text and 7.1.
fn pasted_text(flags: Option<u64>, data: &str) -> LayoutObject {
    let mut file = include_bytes!("../../fmp12/assets/blank.fmp12").to_vec();
    let layout = fmstore::layouts::read_layouts(&file)
        .unwrap()
        .into_values()
        .find(|l| l.occurrence().is_some())
        .unwrap()
        .id;
    let tag = flags.map_or(String::new(), |f| format!("<TextObj flags=\"{f}\"/>"));
    let xml = format!(
        "<fmxmlsnippet type=\"LayoutObjectList\"><Layout><Object type=\"Text\" name=\"pasted\"><Bounds top=\"0\" left=\"0\" bottom=\"20\" right=\"120\"/><Text><StyledText><Data>{data}</Data></StyledText></Text>{tag}</Object></Layout></fmxmlsnippet>"
    );
    let who = fmstore::tables::Author {
        user: "u",
        account: "Admin",
    };
    let target = fmstore::clipboard::Target::Layout(layout);
    fmstore::clipboard::paste(&mut file, &xml, target, None, who, Default::default()).unwrap();
    let f = fmp12::File::from_bytes(file).unwrap();
    fmp12::layouts::layouts(&f)
        .unwrap()
        .into_iter()
        .flat_map(|l| l.objects)
        .find(|o| o.name == "pasted")
        .unwrap()
}

/// PRN-02 v1.3 F23: with « Numéroter les pages à partir de » 5, the
/// page-number symbol (`{{1015}}`, LAY-09) prints the page's position + 4
/// on every page: 5 on page 1, n + 4 on the last; the records are not
/// moved. LAY-09 v1.5 §2.5 (P06): pasted from layout XML with
/// `<TextObj flags="8">`, `{{NuméroPage}}` is stored as `{{1015}}` and
/// prints the number too; with `flags="0"` both print literally.
#[test]
fn f23_number_from_five_on_every_page() {
    let names: Vec<String> = (0..100).map(|i| format!("N{i:03}")).collect();
    let rows: Vec<(&str, &str, &str)> = names.iter().map(|n| (n.as_str(), "", "")).collect();
    let mut db = db(&rows);
    let live = pasted_text(Some(8), "P{{1015}} {{NuméroPage}}");
    assert_eq!(live.text.as_deref(), Some("P{{1015}} {{1015}}"));
    assert_eq!(live.text_flags, Some(8));
    let o = &mut db.layouts[0].objects[7];
    (o.text, o.text_flags) = (live.text, live.text_flags);
    let found: Vec<usize> = (0..100).collect();
    let paper = Paper::letter();
    let five = PrintOptions {
        first_page: 5,
        ..Default::default()
    };
    let (bytes, n) = pdf_from(&db, &Charts::new(), 1, &found, &[], &paper, None, &five).unwrap();
    assert!(n > 2, "{n} pages");
    let pages = page_views(&bytes);
    assert_eq!(pages.len(), n);
    let shown = |i: usize| format!("(P{} {}) Tj", i + 5, i + 5);
    for (i, p) in pages.iter().enumerate() {
        assert!(p.contains(&shown(i)), "page {}: {p}", i + 1);
    }
    // The same pages and records as numbered from 1.
    let (one, m) = pdf(&db, &Charts::new(), 1, &found, &[], &paper, None).unwrap();
    assert_eq!(m, n);
    let one = page_views(&one);
    assert!(one[0].contains("(P1 1) Tj"));
    assert!(pages[0].contains("(N000) Tj") && one[0].contains("(N000) Tj"));
    assert!(pages[n - 1].contains("(N099) Tj"));
    // `flags="0"` (and no `TextObj`): stored as given, printed literally.
    for flags in [Some(0), None] {
        let literal = pasted_text(flags, "P{{1015}} {{NuméroPage}}");
        assert_eq!(literal.text_flags, Some(0));
        let o = &mut db.layouts[0].objects[7];
        (o.text, o.text_flags) = (literal.text, literal.text_flags);
        let (bytes, _) =
            pdf_from(&db, &Charts::new(), 1, &found, &[], &paper, None, &five).unwrap();
        let p = &page_views(&bytes)[0];
        assert!(p.contains("(P{{1015}} {{NuméroPage}}) Tj"), "{p}");
    }
}

/// PRN-02 v1.2 F22: numbering from 5 keeps the page count (the cut
/// layout's two records on two pages).
#[test]
fn first_page_number_keeps_pages() {
    let db = cut_db();
    let five = PrintOptions {
        first_page: 5,
        ..Default::default()
    };
    let paper = Paper::letter();
    let (_, n) = pdf_from(&db, &Charts::new(), 1, &[0, 1], &[], &paper, None, &five).unwrap();
    assert_eq!(n, 2);
}

/// PRN-02 v1.5 §2.1b (F26, F29): numbering from 9 with pages 2 to 3:
/// only those two pages, which keep their numbers in the whole output
/// (10, 11); a range past the last page is refused.
#[test]
fn page_range_keeps_numbers() {
    let names: Vec<String> = (0..100).map(|i| format!("N{i:03}")).collect();
    let rows: Vec<(&str, &str, &str)> = names.iter().map(|n| (n.as_str(), "", "")).collect();
    let mut db = db(&rows);
    db.layouts[0].objects[7].text = Some("P{{1015}}".into());
    let found: Vec<usize> = (0..100).collect();
    let paper = Paper::letter();
    let (whole, n) = pdf(&db, &Charts::new(), 1, &found, &[], &paper, None).unwrap();
    assert!(n > 3, "{n} pages");
    let whole = page_views(&whole);
    let o = PrintOptions {
        first_page: 9,
        pages: Some((2, 3)),
        ..Default::default()
    };
    let (bytes, m) = pdf_from(&db, &Charts::new(), 1, &found, &[], &paper, None, &o).unwrap();
    let pages = page_views(&bytes);
    assert_eq!((m, pages.len()), (2, 2));
    assert!(
        pages[0].contains("(P10) Tj") && pages[1].contains("(P11) Tj"),
        "{pages:?}"
    );
    // The records of pages 2 and 3.
    let first = |p: &str| {
        p.split(") Tj")
            .find(|x| x.contains("(N"))
            .map(str::to_string)
    };
    assert_eq!(first(&pages[0]), first(&whole[1]));
    assert_eq!(first(&pages[1]), first(&whole[2]));
    let past = PrintOptions {
        pages: Some((n + 1, n + 2)),
        ..Default::default()
    };
    assert!(pdf_from(&db, &Charts::new(), 1, &found, &[], &paper, None, &past).is_err());
}

/// PRN-02 v1.2 §2.1a, F20: one blank record on one page, every field
/// empty; *formatées* draws the fields as on the layout (no box here),
/// *avec des cases* a white box with a thin dark border, *soulignées*
/// only a line under each field; the placeholder choice as formatted.
#[test]
fn blank_record_appearances() {
    let mut db = db(&[]);
    let r = db.tables[0].new_record();
    let paper = Paper::letter();
    let look = |a: Appearance| {
        let o = PrintOptions {
            appearance: a,
            ..Default::default()
        };
        let (out, _, n) = drawn(&db, &Charts::new(), 1, &[r], &[], &paper, &o).unwrap();
        assert_eq!(n, 1, "{a:?}");
        let shapes: Vec<&Shape> = out.pages[0].groups.iter().flat_map(|g| &g.shapes).collect();
        let wide = |s: &Shape| (s.bounds().right - s.bounds().left - 120.0).abs() < 1e-6;
        let boxes = shapes
            .iter()
            .filter(|s| wide(s))
            .filter(|s| matches!(s, Shape::Path { fill: Some(c), .. } | Shape::Fill { rgb: c, .. } if *c == [1.0; 3]))
            .count();
        let lines = shapes
            .iter()
            .filter(|s| wide(s) && s.bounds().top == s.bounds().bottom)
            .count();
        let (bytes, _) = pdf_from(&db, &Charts::new(), 1, &[r], &[], &paper, None, &o).unwrap();
        // The labels print; the fields are empty.
        assert!(has(&bytes, "(People \\(report\\)) Tj"), "{a:?}");
        (boxes, lines)
    };
    let (b, l) = look(Appearance::AsFormatted);
    assert_eq!((b, l), (0, 0));
    assert_eq!(look(Appearance::Placeholder), (b, l));
    let (b, _) = look(Appearance::Boxes);
    assert!(b > 0, "boxes");
    let (b, l) = look(Appearance::Underlines);
    assert!(b == 0 && l > 0, "underlines {b} {l}");
}

struct NoNames;
impl fmp12::calc::Resolve for NoNames {
    fn occurrences(&self) -> Vec<(u32, String)> {
        Vec::new()
    }
    fn fields(&self, _: u32) -> Vec<(u32, String)> {
        Vec::new()
    }
}

/// LAY-02 v1.21 §2.11.1, E08–E09: the placeholder is not printed. Name
/// (object 4) has the placeholder `"PHX"`; the PDF of a record whose Name
/// is empty, and of a blank record (default options), has no `PHX`.
#[test]
fn e08_e09_placeholder_not_printed() {
    let mut db = db(&[("", "Paris", "5")]);
    let ph = fmp12::calc::compile("\"PHX\"", 0, &NoNames).unwrap().tokens;
    let o = db.layouts[0]
        .objects
        .iter_mut()
        .find(|o| o.id == 4)
        .unwrap();
    o.set_placeholder(Some(ph));
    let blank = db.tables[0].new_record();
    let paper = Paper::letter();
    let o = PrintOptions::default();
    for (case, r) in [("E08", 0), ("E09", blank)] {
        let (bytes, _) = pdf_from(&db, &Charts::new(), 1, &[r], &[], &paper, None, &o).unwrap();
        assert!(has(&bytes, "(People \\(report\\)) Tj"), "{case}");
        assert!(!has(&bytes, "PHX"), "{case}: no placeholder");
    }
}

/// PRN-02 v1.6 §2.1a, F30; PRN-01 v1.10 §2.8; LAY-02 v1.22 E12: a blank
/// record *with placeholder text* draws each field's placeholder in light
/// grey (#CCCCCC), whatever its Find-mode setting, evaluated at output time
/// (`Get ( PageNumber )` = 1); fields without one are empty. The other
/// appearances draw no placeholder.
#[test]
fn f30_blank_record_with_placeholder_text() {
    let mut db = db(&[]);
    let ph = |s: &str| fmp12::calc::compile(s, 0, &NoNames).unwrap().tokens;
    for o in &mut db.layouts[0].objects {
        match o.id {
            4 => o.set_placeholder(Some(ph("\"PHX\""))),
            5 => {
                o.set_placeholder(Some(ph("\"PC \" & Get ( PageNumber )")));
                o.field_flags |= fmp12::layouts::field_flags::FO_PLACEHOLDER_NO_FIND;
                assert!(!o.placeholder_in_find());
            }
            _ => {}
        }
    }
    let r = db.tables[0].new_record();
    let paper = Paper::letter();
    let out = |a: Appearance| {
        let o = PrintOptions {
            appearance: a,
            ..Default::default()
        };
        pdf_from(&db, &Charts::new(), 1, &[r], &[], &paper, None, &o)
            .unwrap()
            .0
    };
    let bytes = out(Appearance::Placeholder);
    let v = view(&bytes);
    for tj in ["(PHX) Tj", "(PC 1) Tj"] {
        let end = v.find(tj).expect(tj);
        let start = v[..end].rfind("BT\n").unwrap();
        let object = &v[start..end];
        assert!(object.contains("0.8 0.8 0.8 rg\n"), "{tj}: {object}");
    }
    assert!(has(&bytes, r"(People \(report\)) Tj"));
    for a in [
        Appearance::AsFormatted,
        Appearance::Boxes,
        Appearance::Underlines,
    ] {
        let b = out(a);
        assert!(!has(&b, "PHX") && !has(&b, "PC 1"), "{a:?}");
    }
}

/// LAY-09 v1.6 §2.5, P07: a text read from a file (7.1 known) with bit
/// `08` merges only the identifier form; `<<People::Name>>` by name prints
/// as written. BaseCraft's own unwritten text (no 7.1) still merges names.
#[test]
fn p07_name_form_merge_field_stays_literal() {
    let mut db = db(&[("Ada", "Paris", "5")]);
    let text = |id: u64, left: f64, s: &str, flags: Option<u64>| {
        let mut o = obj(id, 61.0, left, None, Some(s));
        o.bounds.right = left + 150.0;
        o.text_flags = flags;
        o
    };
    let r = fmp12::layouts::merge_ref_text(T, NAME, true);
    let objs = &mut db.layouts[0].objects;
    objs.retain(|o| !matches!(o.id, 4 | 5));
    objs.extend([
        text(20, 0.0, "PZ <<People::Name>>", Some(8)),
        text(21, 160.0, &format!("PX <<{r}>>"), Some(8)),
        text(22, 320.0, "PB <<People::Name>>", None),
    ]);
    let paper = Paper::letter();
    let o = PrintOptions::default();
    let (bytes, _) = pdf_from(&db, &Charts::new(), 1, &[0], &[], &paper, None, &o).unwrap();
    for s in ["(PZ <<People::Name>>) Tj", "(PX Ada) Tj", "(PB Ada) Tj"] {
        assert!(has(&bytes, s), "{s}");
    }
}

/// The text blocks of the first page: (text, bounds, colour).
fn blocks(out: &Out) -> Vec<(String, PdfBounds, [f64; 3])> {
    out.pages[0]
        .groups
        .iter()
        .flat_map(|g| &g.shapes)
        .filter_map(|s| match s {
            Shape::Block(b) => Some((
                b.runs.iter().map(|r| r.text.as_str()).collect(),
                b.bounds,
                b.runs.first()?.rgb,
            )),
            _ => None,
        })
        .collect()
}

/// PRN-02 v1.7 §2.1a, F31–F32: the placeholder of a blank record with
/// placeholder text and the value of the current record are drawn in the
/// same block: same box, same clip (the field's text box: its bounds less
/// the padding, cut at the text box's bottom), same baseline (the block's
/// top + the font's ascent); only the colour differs.
#[test]
fn f31_f32_placeholder_placed_and_clipped_as_the_value() {
    let ph = fmp12::calc::compile("\"PHX\"", 0, &NoNames).unwrap().tokens;
    let paper = Paper::letter();
    let shown = |rows: &[(&str, &str, &str)], blank: bool| {
        let mut db = db(rows);
        db.layouts[0].objects.retain(|o| o.id == 4);
        db.layouts[0].objects[0].set_placeholder(Some(ph.clone()));
        let (r, a) = if blank {
            (db.tables[0].new_record(), Appearance::Placeholder)
        } else {
            (0, Appearance::AsFormatted)
        };
        let o = PrintOptions {
            appearance: a,
            ..Default::default()
        };
        let (out, _, _) = drawn(&db, &Charts::new(), 1, &[r], &[], &paper, &o).unwrap();
        let b = blocks(&out);
        assert_eq!(b.len(), 1, "{b:?}");
        b[0].clone()
    };
    let (pt, pb, pc) = shown(&[], true);
    let (vt, vb, vc) = shown(&[("PHX", "Paris", "5")], false);
    assert_eq!((pt.as_str(), vt.as_str()), ("PHX", "PHX"));
    assert_eq!(pb, vb, "F31/F32: same box, clip and baseline");
    assert!(pc.iter().all(|c| (c - 0.8).abs() < 1e-6), "F30 grey {pc:?}");
    assert_ne!(vc, pc);
    let lk = resolve(None, &ObjectStyle::default());
    let [t, r, bo, l] = lk.padding.map(f64::from);
    assert!(
        (pb.right - pb.left - (120.0 - l - r)).abs() < 1e-6,
        "inset across: {pb:?}"
    );
    // The clip ends at the text box's bottom (the field is 18 high), the
    // line placed in the text box as the look aligns it (v1.8 F33–F34:
    // a line box of the font's ascent and descent, rounded up).
    let ch = 18.0 - t - bo;
    let size = f64::from(lk.font_size.max(4.0));
    let mut out = Out::default();
    let run = out
        .run(
            lk.family.as_deref(),
            lk.bold,
            lk.italic,
            "PHX",
            size,
            lk.color,
            0,
        )
        .unwrap();
    let (a, d) = out.metrics(&(vec![run], Align::Left, size));
    let down = match lk.valign {
        0 => 0.0,
        2 => ch - a.ceil() - d.ceil() + a.ceil() - a,
        _ => (ch - a.ceil() - d.ceil()) / 2.0 + a.ceil() - a,
    };
    assert!(
        (pb.bottom - pb.top - (ch - down)).abs() < 1e-6,
        "clip at the text box: {pb:?}"
    );
}

/// PRN-02 v1.8 §2.1a, F33–F34: in a 160 × 60 field inset 9 / 7 / 9 / 6,
/// Arial 16 pt, the line box (19 = ascent 15 + descent 4, from the font)
/// is centred in the text box (baseline = field top + 36) or put at its
/// bottom (baseline = field bottom − 10); top stays at the text box's
/// top plus the ascent. The value and the placeholder go through the same
/// drawing (F31), so this holds for both.
#[test]
fn f33_f34_centre_and_bottom_baselines() {
    let baseline = |valign: u8| {
        let mut out = Out::default();
        out.page(&Paper::letter());
        let lk = look::Look {
            font_size: 16.0,
            family: Some("arial,sans-serif".into()),
            padding: [7.0, 9.0, 6.0, 9.0],
            valign,
            ..Default::default()
        };
        let (y, h) = (100.0, 60.0);
        out.text(&lk, (50.0, y, 160.0, h), "PHX");
        let g = out.pages[0].groups.last().unwrap();
        let b = g
            .shapes
            .iter()
            .find_map(|s| match s {
                Shape::Block(b) => Some(b),
                _ => None,
            })
            .unwrap();
        assert!((b.bounds.left - 59.0).abs() < 1e-6, "left edge field + 9");
        assert!(
            b.bounds.bottom <= y + h - 6.0 + 1e-6,
            "clip: {:?}",
            b.bounds
        );
        let r = &b.runs[0];
        let a = out.fonts[r.font].ascent * r.size;
        (b.bounds.top + a - y, a)
    };
    // Exact with Arial's metrics (15 / 4 once rounded up); another face
    // where Arial is missing is within a point.
    let (top, a) = baseline(0);
    assert!((top - (7.0 + a)).abs() < 1e-6, "top unchanged: {top}");
    let (centre, _) = baseline(1);
    assert!((centre - 36.0).abs() < 1.0, "F33 centre: {centre}");
    let (bottom, _) = baseline(2);
    assert!((bottom - 50.0).abs() < 1.0, "F34 bottom: {bottom}");
}

/// LAY-09 v1.7 §2.5, P09: a text with 7.1 = 2 wraps between words
/// inside the text box, starting at its top when it does not fit, and
/// the lines past its bottom are not drawn; with 7.1 = 0 it is one line,
/// clipped to the text box. A text with no 7.1 (BaseCraft's own) keeps
/// one line per paragraph.
#[test]
fn p09_bit_02_wraps_inside_the_object() {
    // Longer than the spec's text, so that it passes the box's bottom
    // whatever the installed fonts.
    let text = "W2 aaaa bbbb cccc dddd eeee ffff gggg hhhh iiii jjjj kkkk llll mmmm";
    let paper = Paper::letter();
    let rows = |flags: Option<u64>| {
        let mut db = db(&[]);
        let mut o = obj(30, 0.0, 300.0, None, Some(text));
        o.bounds.bottom = 60.0;
        o.bounds.right = 380.0;
        o.text_flags = flags;
        db.layouts[0].objects = vec![o];
        db.layouts[0].parts = vec![part(part::BODY, 0.0, 80.0)];
        let o = PrintOptions::default();
        let (out, _, _) = drawn(&db, &Charts::new(), 1, &[0], &[], &paper, &o).unwrap();
        blocks(&out)
    };
    let [t, r, bo, l] = resolve(None, &ObjectStyle::default())
        .padding
        .map(f64::from);
    let w2 = rows(Some(2));
    assert!(w2.len() >= 3, "P09 wrapped: {w2:?}");
    let joined: String = w2.iter().map(|b| b.0.as_str()).collect();
    assert!(text.starts_with(&joined), "{joined}");
    assert!(
        !joined.contains("mmmm"),
        "P09 lines past the bottom: {w2:?}"
    );
    let first = w2[0].1;
    let lh = w2[1].1.top - first.top;
    let bottom = first.top + (60.0 - t - bo);
    for (_, b, _) in &w2 {
        assert_eq!(
            (b.left, b.right, b.bottom),
            (first.left, first.right, bottom)
        );
        assert!(b.top + lh <= bottom + 1e-6, "inside the box: {b:?}");
    }
    for flags in [Some(0), None] {
        let w0 = rows(flags);
        assert_eq!(w0.len(), 1, "{flags:?}: one line {w0:?}");
        assert_eq!(w0[0].0, text, "{flags:?}");
        let b = w0[0].1;
        assert!(
            (b.right - b.left - (80.0 - r - l)).abs() < 1e-6,
            "{flags:?}: clipped to the text box {b:?}"
        );
    }
}

/// APP-11: a styled field value prints with its runs: « Ada » with « da »
/// bold, as the Browse-mode Format menu stores it.
#[test]
fn pdf_styled_field_value() {
    use fmstore::styled::{CharStyle, mask};
    let mut db = db(&PEOPLE);
    let r = db.tables[0]
        .records
        .iter()
        .position(|r| r.values.get(&NAME).map(String::as_str) == Some("Ada"))
        .unwrap();
    let mut s = engine::Styled::plain("Ada");
    s.apply_chars(1..3, CharStyle::plain(12, [0, 0, 0, 255]), |c| {
        c.set_face_attr(mask::BOLD, true);
    });
    db.tables[0].set_styled(r, NAME, Some(s));
    let found = sorted(&db);
    let (bytes, _) = pdf(&db, &Charts::new(), 1, &found, &[], &Paper::letter(), None).unwrap();
    let v = view(&bytes);
    let font_of = |tj: &str| {
        let end = v.find(tj).expect(tj);
        let start = v[..end].rfind("BT\n").unwrap();
        let font = v[start..end].rsplit_once("/").unwrap().1;
        base_font(&bytes, &font[..font.find(' ').unwrap()])
    };
    assert!(font_of("(da) Tj").ends_with("-Bold"));
    assert!(!font_of("(A) Tj").ends_with("-Bold"));
}

const FIVE: [&str; 5] = ["Un", "Deux", "Trois", "Quatre", "Cinq"];
const TWELVE: [&str; 12] = [
    "Janvier",
    "Février",
    "Mars",
    "Avril",
    "Mai",
    "Juin",
    "Juillet",
    "Août",
    "Septembre",
    "Octobre",
    "Novembre",
    "Décembre",
];

/// A set's items as drawn: per row, the texts in order, a cut one ending
/// in `…`, one whose text starts past the edge left out.
fn set_rows(w: f64, h: f64, values: &[&str]) -> Vec<Vec<String>> {
    let tw = |s: &str| f64::from(chart::text_width(s, 16.0, false));
    let widths: Vec<f64> = values.iter().map(|v| tw(v)).collect();
    let pitch = set_pitch(16.0);
    let mut rows: Vec<Vec<String>> = Vec::new();
    for (i, x, y) in set_cells(w, h, pitch, &widths) {
        let r = (y / pitch) as usize;
        if rows.len() <= r {
            rows.resize(r + 1, Vec::new());
        }
        let start = x + SET_BOX;
        if start >= w {
            rows[r].push("□".into());
        } else if start + widths[i] <= w {
            rows[r].push(values[i].into());
        } else {
            rows[r].push(format!("{}…", &values[i][..1]));
        }
    }
    rows
}

/// LAY-08 v1.2 §2.7, K01–K10: rows = height ÷ 24 pt (16 pt text), at
/// least one; down the columns first; each column as wide as its widest
/// item; cut at the right edge, no wrapping.
#[test]
fn lay08_value_set_vectors() {
    let s = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
    // K01: `Un  Deux  Trois  Qua` (cut).
    assert_eq!(
        set_rows(253.0, 21.0, &FIVE),
        [s(&["Un", "Deux", "Trois", "Q…"])]
    );
    // K02: all five.
    assert_eq!(set_rows(400.0, 21.0, &FIVE), [s(&FIVE)]);
    // K03: `Un  Deux`, then a cut item (its box at the edge).
    assert_eq!(set_rows(120.0, 21.0, &FIVE), [s(&["Un", "Deux", "□"])]);
    // K04, K09 (radio buttons: the same rule).
    for _ in 0..2 {
        assert_eq!(
            set_rows(253.0, 60.0, &FIVE),
            [s(&["Un", "Trois", "Cinq"]), s(&["Deux", "Quatre"])]
        );
    }
    // K05: one column of five.
    let col: Vec<Vec<String>> = FIVE.iter().map(|v| s(&[v])).collect();
    assert_eq!(set_rows(100.0, 120.0, &FIVE), col);
    // K06: `Janvier  Mars  Mai  J…` / `Février  Avril  Juin  …`.
    assert_eq!(
        set_rows(253.0, 60.0, &TWELVE),
        [
            s(&["Janvier", "Mars", "Mai", "J…"]),
            s(&["Février", "Avril", "Juin", "A…"])
        ]
    );
    // K07: five columns; Novembre and Décembre not drawn (with these
    // widths a sixth column's box starts just inside the edge, no text).
    let mut rows = set_rows(400.0, 60.0, &TWELVE);
    rows.iter_mut().for_each(|r| r.retain(|x| x != "□"));
    assert_eq!(
        rows,
        [
            s(&["Janvier", "Mars", "Mai", "Juillet", "Septembre"]),
            s(&["Février", "Avril", "Juin", "Août", "Octobre"])
        ]
    );
    // K08: one column of eight (the next one's text starts past the edge).
    let rows = set_rows(100.0, 200.0, &TWELVE);
    assert_eq!(rows.len(), 8);
    for (r, m) in rows.iter().zip(TWELVE) {
        assert_eq!(r[0], m);
        assert!(r[1..].iter().all(|x| x == "□"), "{r:?}");
    }
    // K10: radio, 400 × 80: three rows, four columns.
    assert_eq!(
        set_rows(400.0, 80.0, &TWELVE),
        [
            s(&["Janvier", "Avril", "Juillet", "Octobre"]),
            s(&["Février", "Mai", "Août", "Novembre"]),
            s(&["Mars", "Juin", "Septembre", "Décembre"])
        ]
    );
}

/// LAY-08 v1.2 §2.7 in print: a checkbox set prints its value list's
/// items, cut at its right edge (K01: `Qua`), not the field's text.
#[test]
fn pdf_checkbox_set_items() {
    let mut db = db(&PEOPLE);
    db.value_lists.push(fmp12::valuelists::ValueList {
        id: 1,
        name: "v5".into(),
        source: fmp12::valuelists::Source::Custom(FIVE.join("\r")),
        raw: Vec::new(),
    });
    let l = &mut db.layouts[0];
    let o = l.objects.iter_mut().find(|o| o.id == 4).unwrap();
    o.display = 3;
    o.value_list = Some(1);
    o.bounds.right = o.bounds.left + 253.0;
    o.bounds.bottom = o.bounds.top + 19.0;
    o.style_raw = Vec::new();
    let found = sorted(&db);
    let (bytes, _) = pdf(
        &db,
        &Charts::new(),
        1,
        &found,
        &[(CITY, Order::Ascending)],
        &Paper::letter(),
        None,
    )
    .unwrap();
    for t in ["(Un) Tj", "(Deux) Tj", "(Trois) Tj"] {
        assert!(has(&bytes, t), "{t}");
    }
    assert!(!has(&bytes, "(Ada) Tj") && !has(&bytes, "(Cinq) Tj"));
}

/// An account of a copy of [Read-Only Access] changed by `change`.
fn access(change: impl FnOnce(&mut fmp12::security::PrivilegeSet)) -> engine::Access {
    use fmp12::security::{Account, Security};
    let blank = include_bytes!("../../fmp12/assets/blank.fmp12").to_vec();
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

/// SEC-02 §2.5: a PDF holds no value the account cannot see, in a field
/// object nor in a merge field: `<No Access>`, as Browse mode.
#[test]
fn pdf_leaves_unseen_values_out() {
    use fmp12::security::{NO_ACCESS, TableAccess};
    let mut db = db(&PEOPLE);
    db.access = access(|s| {
        let mut t = TableAccess {
            access: fmp12::security::RecordAccess::ALL,
            ..Default::default()
        };
        t.fields.insert(NAME, NO_ACCESS);
        t.fields.insert(CITY, NO_ACCESS);
        s.tables.insert(T, t);
    });
    let sort = [(CITY, Order::Ascending)];
    let found = sorted(&db);
    let (bytes, _) = pdf(
        &db,
        &Charts::new(),
        1,
        &found,
        &sort,
        &Paper::letter(),
        None,
    )
    .unwrap();
    for (s, there) in [
        ("(Ada) Tj", false),
        ("Rome", false),
        ("(<No Access>) Tj", true),
        ("(City: <No Access>) Tj", true),
        ("(30) Tj", true),
    ] {
        assert_eq!(has(&bytes, s), there, "{s}");
    }
}
