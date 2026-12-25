//! Words and punctuation in text finds: how many of the texts FileMaker Pro
//! 26 found for each criterion, in a field indexed in English and in one
//! indexed in French (criterion, English, French). Left out: `*-b`,
//! `a-*` and `@-b`, whose wildcard matches punctuation in FileMaker only.

#![allow(clippy::panic)]

use fmfind::{FieldType, Language, MemTable, Request, Scope, find};

#[rustfmt::skip]
const TEXTS: &[&str] = &[
    "06-01-22-33-44", "BE11-77E", "AE-33", "33-AE", "a-b", "12.50", "1.5", "x.y", "a.b.c", "12:30", "a:b", "7,5", "a,b", "7/8", "c/d", "l'eau", "9'9", "l’air", "3'4", "-3", "m-3", "8--9", "a_b", "5_6", "a@b.fr", "6&7", "p+q", "$45", "100%", "#12", "5 - 6", "1.2.3.4", "v1.5", "2a.3b", "9.x", "x.9", "(12)", "é-1", "1-é", "12 345,67", "2024-01-15T10:30", "zz1",
];

#[rustfmt::skip]
const FOUND: &[(&str, usize, usize)] = &[
    ("33", 2, 2), ("33-44", 0, 0), ("06-01", 1, 1), ("01", 0, 0), ("06", 1, 1), ("0601", 0, 0), ("06-01-22-33-44", 1, 1), ("=06-01", 0, 0), ("=01", 0, 0), ("BE11", 1, 1), ("77E", 0, 0), ("11-77", 0, 0), ("33-A", 1, 1), ("-3", 3, 3), ("=-3", 2, 2), ("3", 7, 8), ("-33", 1, 1), ("m-3", 1, 1), ("12.50", 1, 1), ("12.5", 1, 1), ("50", 0, 1), ("1.5", 1, 1), ("5", 2, 5), ("=5", 2, 4), ("x.y", 1, 1), ("y", 0, 0), ("a.b", 1, 1), ("b", 6, 6), ("=b", 4, 4), ("a.b.c", 1, 1), ("c", 1, 1), ("12:30", 1, 1), ("30", 0, 0), ("12:3", 1, 1), ("7,5", 1, 1), ("7", 3, 3), ("=7", 1, 1), ("7/8", 1, 1), ("8", 1, 1), ("l'eau", 1, 1), ("eau", 0, 1), ("l", 2, 2), ("=l", 0, 2), ("air", 0, 1), ("l'air", 1, 1), ("3'4", 1, 1), ("4", 2, 3), ("v1.5", 1, 1), ("1", 10, 10), ("=1", 2, 4), ("2a.3b", 1, 1), ("3b", 1, 1), ("a_b", 1, 1), ("5_6", 1, 1), ("6", 3, 3), ("345,67", 1, 1), ("67", 0, 0), ("2024-01-15", 1, 1), ("2024", 1, 1), ("10:30", 0, 0), ("T10", 0, 0), ("15T10", 0, 0), ("fr", 0, 0), ("b.fr", 1, 1), ("é-1", 1, 1), ("45", 1, 1), ("100", 1, 1), ("1.2.3.4", 1, 1), ("1.2", 1, 1), ("2.3", 0, 1), ("a-b", 1, 1), ("p+q", 1, 1),
];

#[rustfmt::skip]
const TEXTS_2: &[&str] = &[
    "45", "$45", "100", "100%", "12", "(12)", "C++", "C", "a-b", "a--b", "a - b", "a b", "a-b c", "c a-b", "xa-b", "a-bc", "b-a", "a:b", "Jean-Pierre", "Jean Pierre", "jean-paul", "Pierre-Jean", "l'eau", "l eau", "aujourd'hui", "06-01-22", "06 01 22", "a&b", "a, b", "a,b", "%", "zz1",
];

#[rustfmt::skip]
const FOUND_2: &[(&str, usize, usize)] = &[
    ("$45", 1, 1), ("45", 2, 2), ("100%", 1, 1), ("100", 2, 2), ("(12)", 1, 1), ("12", 2, 2), ("12)", 1, 1), ("C++", 1, 1), ("C", 4, 4), ("a-", 5, 5), ("a--b", 1, 1), ("a-b", 4, 4), ("a - b", 7, 7), ("a b", 12, 12), ("\"a-b\"", 4, 4), ("\"a b\"", 1, 1), ("a-b c", 2, 2), ("c a-b", 2, 2), ("=a-b", 3, 3), ("==a-b", 1, 1), ("==a b", 1, 1), ("a-b*", 4, 4), ("*a-b", 4, 4), ("jean-p", 2, 2), ("jean-pierre", 1, 1), ("=jean-pierre", 1, 1), ("pierre", 3, 3), ("jean pierre", 3, 3), ("l'e", 1, 1), ("d'a", 0, 0), ("aujourd'hui", 1, 1), ("06 01", 1, 1), ("&", 1, 1), ("%", 2, 2), ("-", 11, 11), ("a&b", 1, 1), ("a, b", 2, 2), ("a,b", 1, 1),
];

#[test]
fn words_and_punctuation() {
    let mut wrong = Vec::new();
    for (lang, french) in [(Language::English, false), (Language::French, true)] {
        for (texts, found) in [(TEXTS, FOUND), (TEXTS_2, FOUND_2)] {
            let mut t = MemTable::new(fmlocale::fr_fr());
            t.add_field("w", FieldType::Text, lang);
            for (id, text) in (1..).zip(texts) {
                t.add_record(id, &[("w", text)]);
            }
            for &(c, en, fr) in found {
                let r = Request {
                    omit: false,
                    criteria: vec![("w".into(), c.into())],
                };
                let got = find(&t, &[r], Scope::New, 1).map_or(0, |ids| ids.len());
                let want = if french { fr } else { en };
                if got != want {
                    wrong.push(format!("{lang:?} `{c}`: want {want}, got {got}"));
                }
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{}",
        wrong.join(
            "
"
        )
    );
}
