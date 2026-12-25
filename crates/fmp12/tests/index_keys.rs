//! Index keys FileMaker Pro 26 built (French file: `,` decimal, DMY
//! dates), formerly checked against `fmp12`'s own index writer, now
//! against fmstore's (REC-03a, REC-04), which every save uses.

// Helpers outside #[test] functions may unwrap, expect and panic too.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use fmstore::fields::DataType;
use fmstore::index::{Lang, Sub, index_key, typed_keys, words};

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[test]
fn keys_match_filemaker() {
    let loc = cal02::Locale::FR_FR;
    let typed = |s, ty| {
        typed_keys(s, ty, &loc)
            .iter()
            .map(|k| hex(k))
            .collect::<Vec<_>>()
    };
    for (s, k) in [
        ("3", "800140"),
        ("-2,5", "7ffec9ff"),
        ("10", "800221"),
        ("0", "8000"),
        ("1000000", "800721111110"),
        (",001", "80001120"),
        ("-7", "7ffe7f"),
        ("123456789012", "800c23456789a123"),
    ] {
        assert_eq!(typed(s, DataType::Number), [k], "{s}");
    }
    for (s, k) in [
        ("02/01/2024", "9fa0428000"),
        ("31/12/1999", "9f3f1f8000"),
        ("01/01/0001", "8004418000"),
        ("29/02/2000", "9f409d8000"),
    ] {
        assert_eq!(typed(s, DataType::Date), [k], "{s}");
    }
    let t = |s| hex(&index_key(s, Lang::French, Sub::Whole).unwrap()[0].key);
    assert_eq!(
        t("Café — crème"),
        "01123d120f12a3126b020a022c020a123d13da126b135f126b"
    );
    assert_eq!(t("ABC-12"), "01120f1225123d022312061207");
    assert_eq!(
        t("Straße Ölçü"),
        "011410143313da120f14101410126b020a138e1330123d1453"
    );
    assert_eq!(t("x1,yE+12y"), "01149712060234149c126b055012061207149c");
    // A multi-line value: one value key per line, as FileMaker builds it
    // (fmstore, REC-05 v1.2 §2.6).
    assert_eq!(t("Line"), "01133012ec136d126b");
    assert_eq!(t("two"), "011433148d138e");
    // Words as FileMaker split them.
    assert_eq!(
        words("x1,yE+12y ABC-12 Café — crème", Lang::French),
        ["x1", "yE", "12y", "ABC", "12", "Café", "crème"]
    );
    // Read from the indexes FileMaker wrote, in English and in French.
    let w = |s| (words(s, Lang::English), words(s, Lang::French));
    for (s, en, fr) in [
        (
            "06-01-22-33-44",
            &["06-01-22-33-44"][..],
            &["06-01-22-33-44"][..],
        ),
        ("BE11-77E", &["BE11-77E"], &["BE11-77E"]),
        ("a.b.c", &["a.b.c"], &["a.b.c"]),
        ("12:30", &["12:30"], &["12:30"]),
        ("-3", &["3"], &["3"]),
        ("33-AE", &["33", "AE"], &["33", "AE"]),
        ("9.x", &["9", "x"], &["9", "x"]),
        ("v1.5", &["v1.5"], &["v1", "5"]),
        ("l'eau", &["l'eau"], &["l", "eau"]),
    ] {
        assert_eq!(w(s), (en.to_vec(), fr.to_vec()), "{s}");
    }
}
