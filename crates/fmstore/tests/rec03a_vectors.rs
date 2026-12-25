//! REC-03a v1.0 vectors (§2.2–§2.5, §3 K01–K13, §4 weights) and the
//! index-maintenance property test. Synthetic buffers only; names
//! "user1ab" / "Admin". Run with `--nocapture` for the summary.
#![allow(clippy::panic)]

mod common;

use std::collections::{BTreeMap, BTreeSet};

use common::{Rng, Tally};
use fmstore::fields::{DataType, NewField, create_field};
use fmstore::header::Header;
use fmstore::index::{
    IndexKey, KeyError, Lang, Sub, TRUNCATED, bitmap_ids, bitmap_words, build_index, index_key,
    read_index, read_set, set_entries, unmaintained_indexes, value_keys, verify_index, words,
};
use fmstore::options::{IndexLang, Options};
use fmstore::pages::check_links;
use fmstore::postings::Counters;
use fmstore::record::Record;
use fmstore::records::{
    FieldInfo, create_record, delete_record, duplicate_record, record_bitmap, record_ids,
    update_record,
};
use fmstore::stream::FullKey;
use fmstore::tables::{Author, collation_key, create_table};
use fmstore::tree::{ItemKey, build_items, scan_items};
use fmstore::update::{Layout, check_layout, put};

const WHO: Author<'static> = Author {
    user: "user1ab",
    account: "Admin",
};
const T: u32 = 129;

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

/// The keys of `text`, as bytes.
fn keys(text: &str, lang: Lang, sub: Sub) -> Vec<Vec<u8>> {
    ok(index_key(text, lang, sub))
        .into_iter()
        .map(|k| k.key)
        .collect()
}

fn one(text: &str, lang: Lang) -> Vec<u8> {
    keys(text, lang, Sub::Whole).concat()
}

fn hexs(v: &[&str]) -> Vec<Vec<u8>> {
    v.iter().map(|s| hex(s)).collect()
}

fn clean(f: &[u8]) -> Result<(), String> {
    Header::open(f).map_err(|e| format!("open: {e:?}"))?;
    check_links(f).map_err(|e| format!("links: {e:?}"))?;
    match check_layout(f) {
        Ok(v) if v.is_empty() => Ok(()),
        r => Err(format!("layout: {r:?}")),
    }
}

fn file_with_table() -> Vec<u8> {
    let mut f = ok(build_items(Header::new(0x1000), &[], Layout::default()));
    ok(create_table(&mut f, "rec3", WHO, Layout::default()));
    f
}

fn rec(vals: &[(u16, &str)]) -> Record {
    let mut r = Record::default();
    for &(f, t) in vals {
        r.fields.entry(f).or_default().insert(1, t.to_string());
    }
    r
}

fn items(f: &[u8]) -> BTreeMap<ItemKey, Vec<u8>> {
    ok(scan_items(f)).into_iter().collect()
}

fn set(ids: &[u32]) -> BTreeSet<u32> {
    ids.iter().copied().collect()
}

#[test]
fn rec03a_key_vectors() {
    let mut t = Tally::default();
    use Lang::*;

    // K01: the 20-odd `a` letters share one French key.
    let a_like = "aAàáâãäåÀÁÂÃÄÅªĀāĂăĄą";
    let all_a = a_like.chars().all(|c| {
        let s = c.to_string();
        one(&s, French) == hex("01 120F") && keys(&s, French, Sub::Words) == [hex("01 120F")]
    });
    t.check("K01", all_a, String::new);

    // K02, K03: Unicode is case- and form-sensitive.
    t.check(
        "K02",
        one("a", Unicode) == hex("01 0061") && one("A", Unicode) == hex("01 0041"),
        String::new,
    );
    t.check(
        "K03",
        one("é", Unicode) == hex("01 00E9") && one("e\u{301}", Unicode) == hex("01 0065 0301"),
        || format!("{:02X?}", one("e\u{301}", Unicode)),
    );
    // K04: canonical equivalence (REC-03c v1.1 §2.4a): the key of the NFC
    // text, *Par défaut* included (v1.0 keyed the mark on its own, `13`).
    let k04 = [French, English, German, Swedish]
        .iter()
        .all(|&l| one("é", l) == one("e\u{301}", l) && one("É", l) == one("E\u{301}", l));
    t.check(
        "K04",
        one("é", French) == hex("01 126B")
            && one("e\u{301}", French) == hex("01 126B")
            && one("e\u{301}", Default) == hex("01 126B 0000 0113")
            && k04,
        String::new,
    );
    // K05 and the expansions (§2.3), the same in every weighted language.
    let exp = [
        ("ß", "1410 1410"),
        ("ẞ", "1410 1410"),
        ("Æ", "120F 126B"),
        ("æ", "120F 126B"),
        ("Œ", "138E 126B"),
        ("œ", "138E 126B"),
        ("Ǆ", "1250 14AD"),
        ("ǆ", "1250 14AD"),
    ];
    let bad: Vec<_> = exp
        .iter()
        .flat_map(|&(c, w)| [French, English, German, Swedish].map(|l| (c, w, l)))
        .filter(|&(c, w, l)| one(c, l) != hex(&format!("01 {w}")))
        .collect();
    t.check(
        "K05 / expansions",
        one("ß", French) == hex("01 1410 1410") && bad.is_empty(),
        || format!("{bad:?}"),
    );
    // K06: ä in German / Swedish, precomposed and decomposed: the same key
    // since REC-03c v1.1 §2.4a (was the bare `a`).
    t.check(
        "K06",
        one("ä", German) == hex("01 120F 126B")
            && one("a\u{308}", German) == hex("01 120F 126B")
            && one("Ä", German) == hex("01 120F 126B")
            && one("ä", Swedish) == hex("01 14AF")
            && one("A\u{308}", Swedish) == hex("01 14AF")
            && one("ä", French) == hex("01 120F"),
        || format!("{:02X?}", one("a\u{308}", German)),
    );
    let de = [
        ("ö", "138E 126B"),
        ("ü", "1453 126B"),
        ("Ö", "138E 126B"),
        ("Ü", "1453 126B"),
    ];
    t.check(
        "German ö ü",
        de.iter()
            .all(|&(c, w)| one(c, German) == hex(&format!("01 {w}")))
            && one("é", German) == hex("01 126B"),
        String::new,
    );
    // K07 and the other Swedish letters.
    let sv = [
        ("w", "147B"),
        ("W", "147B"),
        ("v", "147B"),
        ("å", "14AE"),
        ("Å", "14AE"),
        ("ä", "14AF"),
        ("ö", "14B0"),
        ("ø", "14B0"),
        ("ő", "14B0"),
        ("Ő", "14B0"),
        ("ü", "149C"),
        ("ű", "149C"),
        ("y", "149C"),
        ("z", "14AD"),
        // REC-03c v1.1 §2.4a: = `å`, `ő` (were `a`, `o`).
        ("a\u{30A}", "14AE"),
        ("o\u{30B}", "14B0"),
    ];
    let bad: Vec<_> = sv
        .iter()
        .filter(|&&(c, w)| one(c, Swedish) != hex(&format!("01 {w}")))
        .collect();
    t.check(
        "K07 / Swedish",
        one("w", Swedish) == hex("01 147B") && one("w", French) == hex("01 148D") && bad.is_empty(),
        || format!("{bad:?}"),
    );
    // K08 and the Par défaut accent weights (§2.3).
    let acc = [
        ("É", "126B 0000 0113"),
        ("A", "120F 0000"),
        ("à", "120F 0000 0116"),
        ("á", "120F 0000 0113"),
        ("â", "120F 0000 011D"),
        ("ã", "120F 0000 012F"),
        ("ä", "120F 0000 0128"),
        ("å", "120F 0000 0124"),
        ("ç", "123D 0000 0137"),
        ("Æ", "120F 126B 0000 013A 01"),
        // REC-03c v1.1 §2.4–2.4a: = `ç` (was `123D 0000 37`).
        ("c\u{327}", "123D 0000 0137"),
        ("Ő", "138E 0000 012E"),
        ("č", "123D 0000 0122"),
        ("ł", "1330 0000 015E"),
        ("’", "02EE 0000 02"),
        ("ǆ", "1250 14AD 0000 0101 22"),
        // REC-03c v1.1 §2.4: the trailing `01` group is kept.
        ("éa", "126B 120F 0000 0113 01"),
    ];
    let bad: Vec<_> = acc
        .iter()
        .filter(|&&(c, w)| one(c, Default) != hex(&format!("01 {w}")))
        .map(|&(c, _)| (c, one(c, Default)))
        .collect();
    t.check(
        "K08 / accent weights",
        one("É", Default) == hex("01 126B 0000 0113") && bad.is_empty(),
        || format!("{bad:02X?}"),
    );
    // Français = Anglais on every observed character.
    let sample = "!\"#$%&'()*+,-./0123456789:;<=>?@AZaz[\\]^_`{|}~¡¢£¤¥¦§¨©ª«¬®¯°±²³´µ¶·¸¹º»¼½¾¿ÀÆÇÐ×ØÞßæðøþÿĀąĐĦıĲĸŁŉŊŒſΑωАяאתاخあア日한국ǆẞʒəɛ€₤™…–—‘’“”•";
    let fr_en = sample
        .chars()
        .all(|c| one(&c.to_string(), French) == one(&c.to_string(), English));
    t.check("Français = Anglais", fr_en, String::new);
    // §4 spot checks.
    let spot = [
        ("¼", "1206 035D 1209"),
        ("™", "1433 135F"),
        ("…", "0281 0281 0281"),
        ("ŉ", "150B 136D"),
        ("ı", "12F0"),
        ("Ĳ", "12EC 1305"),
        ("ς", "1563"),
        ("я", "177B"),
        ("한", "EF09"),
        ("日", "65E5"),
        ("ア", "2B15"),
        ("あ", "2B15"),
        ("©", "0354"),
        ("^", "0211"),
        ("_", "021D"),
        ("µ", "1557"),
        (" ", "020A"),
    ];
    let bad: Vec<_> = spot
        .iter()
        .filter(|&&(c, w)| one(c, French) != hex(&format!("01 {w}")))
        .collect();
    t.check("§4 weights", bad.is_empty(), || format!("{bad:?}"));

    // K09: hello world.
    let hw_whole = "01 12D3 126B 1330 1330 138E 020A 148D 138E 13DA 1330 1250";
    t.check(
        "K09",
        one("hello world", French) == hex(hw_whole)
            && keys("hello world", French, Sub::Words)
                == hexs(&["01 12D3 126B 1330 1330 138E", "01 148D 138E 13DA 1330 1250"])
            && keys("hello world", Unicode, Sub::Words).len() == 2,
        || format!("{:02X?}", one("hello world", French)),
    );
    // K10: a-b.
    t.check(
        "K10",
        one("a-b", French) == hex("01 120F 0223 1225")
            && keys("a-b", French, Sub::Words) == hexs(&["01 120F", "01 1225"])
            && one("a-b", Unicode) == hex("01 0061 002D 0062")
            && keys("a-b", Unicode, Sub::Words) == hexs(&["01 0061 002D 0062"]),
        String::new,
    );
    // K11 and the punctuation-only words (§2.4).
    let punct = [".", "-", "!"].iter().all(|s| {
        keys(s, French, Sub::Words).is_empty()
            && keys(s, French, Sub::Whole).len() == 1
            && keys(s, Unicode, Sub::Words).len() == 1
            && keys(s, Unicode, Sub::Whole).len() == 1
    });
    t.check(
        "K11",
        one("!", French) == hex("01 026E") && punct,
        String::new,
    );
    // §2.4 table.
    let w = words;
    let split = [
        (
            "hello world",
            vec!["hello", "world"],
            vec!["hello", "world"],
        ),
        ("a-b", vec!["a", "b"], vec!["a-b"]),
        ("l'été", vec!["l", "été"], vec!["l'été"]),
        ("C++", vec!["C"], vec!["C++"]),
        ("AB  CD", vec!["AB", "CD"], vec!["AB", "CD"]),
        ("1.5", vec!["1", "5"], vec!["1.5"]),
        ("123,45", vec!["123,45"], vec!["123,45"]),
        ("15/01/2024", vec!["15/01/2024"], vec!["15/01/2024"]),
        // Was `-3` in the spec; the index FileMaker 26 wrote holds `3`.
        ("-3", vec!["3"], vec!["-3"]),
        (
            "e\u{301}t\u{301}",
            vec!["e\u{301}t\u{301}"],
            vec!["e\u{301}t\u{301}"],
        ),
    ];
    let bad: Vec<_> = split
        .iter()
        .filter(|(s, fr, uni)| w(s, French) != *fr || w(s, Unicode) != *uni)
        .map(|(s, ..)| (s, w(s, French), w(s, Unicode)))
        .collect();
    t.check(
        "§2.4 words",
        bad.is_empty()
            && one("C++", French) == hex("01 123D 0550 0550")
            && one("AB  CD", French) == hex("01 120F 1225 020A 020A 123D 1250")
            && one("1.5", French) == hex("01 1206 0281 120A")
            && keys("-3", French, Sub::Words) == hexs(&["01 1208"])
            && keys("123,45", French, Sub::Words).len() == 1,
        || format!("{bad:?}"),
    );
    // K12: truncation at 219 bytes, FF80 in the weighted languages.
    let y200 = "y".repeat(200);
    let x120 = "x".repeat(120);
    let k12 = ok(index_key(&y200, French, Sub::Whole));
    let vk = ok(value_keys(&y200, French));
    let vu = ok(value_keys(&x120, Unicode));
    t.check(
        "K12",
        k12 == [IndexKey {
            key: [vec![1], [0x14, 0x9C].repeat(109)].concat(),
            truncated: true,
        }] && ok(index_key(&x120, French, Sub::Whole))[0].key.len() == 219
            && vk.contains(&(Sub::Whole, TRUNCATED.to_vec()))
            && vk.contains(&(Sub::Words, TRUNCATED.to_vec()))
            && vk.len() == 4
            && vu.len() == 2
            && vu.iter().all(|(_, k)| k.len() == 219)
            && !ok(index_key(&"y".repeat(109), French, Sub::Whole))[0].truncated
            && ok(index_key(&"y".repeat(110), French, Sub::Whole))[0].truncated,
        || format!("{vk:02X?}"),
    );
    // ﬁ = f i (REC-03c §2.2); ignorables only: no key; emoji are keyed
    // (REC-03c v1.1 §2.4b, was unknown); unknown: other characters above
    // U+FFFF only (🔸 REC-03c §5).
    t.check(
        "ﬁ / unknown",
        one("\u{FB01}", French) == hex("01 12A3 12EC")
            && one("\u{FB01}", Unicode) == hex("01 FB01")
            && one("♥", French) == hex("01 089B")
            && one("a😀", French) == hex("01 120F FFE1 F600")
            && index_key("a\u{20000}", French, Sub::Whole)
                == Err(KeyError::UnknownWeight('\u{20000}'))
            && index_key("\u{301}", French, Sub::Whole) == Ok(vec![])
            && keys("a \u{301}", French, Sub::Words) == hexs(&["01 120F"])
            && one("♥", Unicode) == hex("01 2665")
            && one("😀", Unicode) == hex("01 D83D DE00")
            && index_key("", French, Sub::Whole) == Ok(vec![]),
        String::new,
    );
    // §2.5: name keys use the same weights.
    t.check(
        "§2.5 cal03_test",
        collation_key("cal03_test")
            == (
                hex("123D 120F 1330 1205 1208 021D 1433 126B 1410 1433 000000"),
                true,
            )
            && collation_key("Élan").0 == collation_key("elan").0,
        String::new,
    );
    // §2.2 record sets.
    let s20 = read_set([(
        &vec![0x20],
        &hex("00000002 00000002 E0000100 E0000007 02000000"),
    )]);
    let s512 = read_set([(&vec![0x81, 0x80], &hex("F8000007"))]);
    let single = read_set([(&vec![0x0D], &vec![])]);
    let mixed: BTreeSet<u32> = set(&[3, 40, 41, 700]);
    t.check(
        "§2.2 record sets",
        s20 == Some(set(&[
            33, 65, 104, 125, 126, 127, 128, 129, 130, 157, 158, 159, 185,
        ])) && s512 == Some(set(&[512, 513, 514, 539, 540, 541, 542, 543]))
            && single == Some(set(&[13]))
            && read_set([(&vec![0x21], &hex("00000001"))]).is_none()
            && read_set([(&vec![0x20], &hex("000001"))]).is_none()
            && set_entries(&set(&[13])) == [(vec![0x0D], vec![])]
            && set_entries(&set(&[512, 513])) == [(hex("8180"), hex("00000003"))]
            && read_set(set_entries(&mixed).iter().map(|(k, v)| (k, v))) == Some(mixed.clone())
            && bitmap_ids(0, &bitmap_words(0, &mixed)) == Some(mixed.into_iter().collect()),
        || format!("{s20:?} {s512:?}"),
    );
    t.report("REC-03a keys");
}

#[test]
fn rec03a_file_vectors() {
    let mut t = Tally::default();
    let lay = Layout::default();
    let none = FieldInfo::default();
    let mut f = file_with_table();
    // Field 6 French, 7 Unicode, 8 Swedish: K01 records, K09, K12.
    let values = ["a", "A", "à", "ª", "hello world", &"y".repeat(200), "ä"];
    for v in values {
        ok(create_record(
            &mut f,
            T,
            &rec(&[(6, v), (7, v), (8, v)]),
            &none,
            lay,
        ));
    }
    ok(build_index(&mut f, T, 6, Lang::French, lay));
    ok(build_index(&mut f, T, 7, Lang::Unicode, lay));
    ok(build_index(&mut f, T, 8, Lang::Swedish, lay));
    let fr = ok(read_index(&f, T, 6));
    let uni = ok(read_index(&f, T, 7));
    let sv = ok(read_index(&f, T, 8));
    let m = items(&f);
    // K01 on disk: one node `8001/01/06/00/01120F`, a bitmap from base 0.
    let node = p("8001/01/06/00/01120F");
    let entries: Vec<_> = m
        .iter()
        .filter(|(k, _)| k.full.len() == 6 && k.full.starts_with(&node))
        .map(|(k, v)| (k.full[5].clone(), v.clone()))
        .collect();
    t.check(
        "K01 on disk",
        fr[&(Sub::Whole, hex("01 120F"))] == set(&[1, 2, 3, 4, 7])
            && entries == [(vec![0x00], hex("0000009E"))]
            && m.contains_key(&ItemKey::marker(node.clone()))
            && sv[&(Sub::Whole, hex("01 120F"))] == set(&[1, 2, 3, 4])
            && sv[&(Sub::Whole, hex("01 14AF"))] == set(&[7]),
        || format!("{entries:02X?}"),
    );
    t.check(
        "K02 on disk",
        uni[&(Sub::Whole, hex("01 0061"))] == set(&[1])
            && uni[&(Sub::Whole, hex("01 0041"))] == set(&[2])
            && m.contains_key(&ItemKey::value(p("8001/01/07/00/010061/01"))),
        String::new,
    );
    t.check(
        "K09 on disk",
        fr[&(Sub::Words, hex("01 12D3 126B 1330 1330 138E"))] == set(&[5])
            && fr[&(Sub::Words, hex("01 148D 138E 13DA 1330 1250"))] == set(&[5])
            && fr.contains_key(&(
                Sub::Whole,
                hex("01 12D3 126B 1330 1330 138E 020A 148D 138E 13DA 1330 1250"),
            )),
        String::new,
    );
    t.check(
        "K12 on disk",
        fr[&(Sub::Whole, TRUNCATED.to_vec())] == set(&[6])
            && fr[&(Sub::Words, TRUNCATED.to_vec())] == set(&[6])
            && !uni.contains_key(&(Sub::Whole, TRUNCATED.to_vec()))
            && m.contains_key(&ItemKey::value(p("8001/01/06/01/FF80/06"))),
        String::new,
    );

    // REC-05 v1.1: the headers 10 / 11 are the counters and `00/01` is the
    // empty key (records with an empty value), both rewritten by a
    // rebuild; no record of this file has field 6 empty, so it goes.
    let hdr = [
        (p("8001/01/06/10"), vec![0u8; 16]),
        (p("8001/01/06/11"), vec![1u8; 16]),
        (
            p("8001/01/06/00/01/8020"),
            hex(&"A8AAAAAD00000AAA".repeat(4)),
        ),
    ];
    ok(put(
        &mut f,
        ItemKey::marker(p("8001/01/06/00/01")),
        vec![],
        lay,
    ));
    for (k, v) in &hdr {
        ok(put(&mut f, ItemKey::value(k.clone()), v.clone(), lay));
    }
    let before = ok(read_index(&f, T, 6));
    ok(build_index(&mut f, T, 6, Lang::French, lay));
    let m = items(&f);
    let counted = [Sub::Whole, Sub::Words].map(|s| Counters::of(&fr, s).to_bytes());
    let planted = read_set([(&hex("8020"), &hdr[2].1)]).unwrap_or_default();
    t.check(
        "empty key 01 rewritten (REC-05 v1.1)",
        before.get(&(Sub::Whole, vec![0x01])) == Some(&planted)
            && !m.keys().any(|k| k.full.starts_with(&p("8001/01/06/00/01")))
            && m.get(&ItemKey::value(hdr[0].0.clone())) == Some(&counted[0])
            && m.get(&ItemKey::value(hdr[1].0.clone())) == Some(&counted[1])
            && ok(read_index(&f, T, 6)) == fr,
        String::new,
    );

    // Writer policy (REC-03b): 7 (Unicode) and 6 (French, every weight
    // known) follow exactly; delete and duplicate touch every index.
    let info = FieldInfo {
        langs: [(6, Lang::French), (7, Lang::Unicode)].into(),
        ..FieldInfo::default()
    };
    let unm = ok(unmaintained_indexes(&f, T, &info.langs));
    let fr0 = ok(read_index(&f, T, 6)).len();
    let id = ok(create_record(
        &mut f,
        T,
        &rec(&[(6, "b c"), (7, "b c")]),
        &info,
        lay,
    ));
    ok(update_record(
        &mut f,
        T,
        1,
        &rec(&[(6, "z"), (7, "z")]),
        &info,
        lay,
    ));
    let uni = ok(read_index(&f, T, 7));
    let mut rebuilt = f.clone();
    ok(build_index(&mut rebuilt, T, 7, Lang::Unicode, lay));
    t.check(
        "writer: Unicode in sync",
        unm == [8]
            && uni == ok(read_index(&rebuilt, T, 7))
            && uni[&(Sub::Words, hex("01 0062"))] == set(&[id])
            && uni[&(Sub::Whole, hex("01 007A"))] == set(&[1])
            && !uni.contains_key(&(Sub::Whole, hex("01 0061"))),
        || format!("{unm:?}"),
    );
    t.check(
        "writer: French exact",
        ok(fmstore::index::verify_index(&f, T, 6, Lang::French)).is_empty() && fr0 > 0,
        String::new,
    );
    let dup = ok(duplicate_record(&mut f, T, 5, lay));
    ok(delete_record(&mut f, T, 2, lay));
    let fr1 = ok(read_index(&f, T, 6));
    let uni = ok(read_index(&f, T, 7));
    let mut rebuilt = f.clone();
    ok(build_index(&mut rebuilt, T, 7, Lang::Unicode, lay));
    t.check(
        "writer: delete / duplicate",
        uni == ok(read_index(&rebuilt, T, 7))
            && fr1[&(Sub::Words, hex("01 12D3 126B 1330 1330 138E"))] == set(&[5, dup])
            && fr1[&(Sub::Whole, hex("01 120F"))] == set(&[3, 4, 7])
            // 8 has no language in `info`: dropped when record 1 lost its value.
            && ok(read_index(&f, T, 8)).is_empty(),
        || format!("{fr1:02X?}"),
    );
    // Every Unicode value has a key now (REC-03c §2.5): ﬁ is indexed.
    let r = create_record(&mut f, T, &rec(&[(7, "\u{FB01}")]), &info, lay);
    let mut rebuilt = f.clone();
    ok(build_index(&mut rebuilt, T, 7, Lang::Unicode, lay));
    t.check(
        "writer: ﬁ indexed",
        r.is_ok() && ok(read_index(&f, T, 7)) == ok(read_index(&rebuilt, T, 7)),
        || format!("{r:?}"),
    );
    let r = clean(&f);
    t.check("clean", r.is_ok(), || format!("{r:?}"));
    t.report("REC-03a file");
}

/// Characters of the §4 table (space included).
const ALPHABET: &str = "aAbBcCeEéÉèçàäöüßÆœxyzw  -.,'!?/12305ΑωЖя日本あ한€™…’ĳŁőű";

fn random_text(rng: &mut Rng) -> String {
    let cs: Vec<char> = ALPHABET.chars().collect();
    let n = match rng.below(12) {
        0 => 0,
        1 => 100 + rng.below(30),
        _ => 1 + rng.below(8),
    };
    (0..n).map(|_| cs[rng.below(cs.len())]).collect()
}

fn random_rec(rng: &mut Rng) -> Record {
    let mut r = Record::default();
    for f in 6..=9u16 {
        if rng.below(4) != 0 {
            let rep = if f == 7 && rng.below(3) == 0 { 2 } else { 1 };
            let s = random_text(rng);
            if !s.is_empty() {
                r.fields.entry(f).or_default().insert(rep, s);
            }
        }
    }
    r
}

#[test]
fn index_property() {
    let lay = Layout::default();
    let info = FieldInfo {
        globals: BTreeSet::new(),
        langs: [(6, Lang::Unicode), (7, Lang::Unicode), (8, Lang::French)].into(),
    };
    let mut rng = Rng(0x5EED_03A0_1234_5678);
    let mut f = file_with_table();
    // REC-05 V8: an index emptied by deletions leaves no subtree, so the
    // fields carry W4 *Toutes* to stay indexed (REC-03b).
    for (field, lang) in [(6, Lang::Unicode), (7, Lang::Unicode), (8, Lang::French)] {
        let options = Options::PLAIN
            .with_value_index(true)
            .with_word_index(true)
            .with_index_lang(IndexLang::Known(lang));
        let spec = NewField {
            options,
            ..NewField::standard(DataType::Text)
        };
        let (id, _) = ok(create_field(
            &mut f,
            T,
            &format!("f{field}"),
            &spec,
            WHO,
            lay,
        ));
        assert_eq!(id, u32::from(field));
        ok(build_index(&mut f, T, field, lang, lay));
    }
    let mut live: BTreeSet<u32> = BTreeSet::new();
    let mut counter = 0u32;
    let mut peak = 0usize;
    for step in 0..420 {
        let ids: Vec<u32> = live.iter().copied().collect();
        let pick = |rng: &mut Rng| ids[rng.below(ids.len())];
        let op = rng.below(10);
        match op {
            0..=5 if live.len() < 200 => {
                let id = ok(create_record(&mut f, T, &random_rec(&mut rng), &info, lay));
                assert_eq!(id, counter + 1);
                counter = id;
                live.insert(id);
            }
            6 if !ids.is_empty() && live.len() < 200 => {
                let id = ok(duplicate_record(&mut f, T, pick(&mut rng), lay));
                assert_eq!(id, counter + 1);
                counter = id;
                live.insert(id);
            }
            7 if !ids.is_empty() => {
                let id = pick(&mut rng);
                ok(delete_record(&mut f, T, id, lay));
                live.remove(&id);
            }
            _ if !ids.is_empty() => {
                let id = pick(&mut rng);
                ok(update_record(
                    &mut f,
                    T,
                    id,
                    &random_rec(&mut rng),
                    &info,
                    lay,
                ));
            }
            _ => continue,
        }
        peak = peak.max(live.len());
        for field in [6, 7] {
            // The stored index against a rebuild from the records (no
            // flagged sub-index: every key is compared), one file scan.
            let diff = ok(verify_index(&f, T, field, Lang::Unicode));
            assert!(
                diff.is_empty(),
                "step {step} op {op}: field {field} index differs from a rebuild: {diff:?}"
            );
            let got = ok(read_index(&f, T, field));
            let listed: BTreeSet<u32> = got.values().flatten().copied().collect();
            assert!(listed.is_subset(&live), "step {step}: stale id in {field}");
        }
        // The French index never lists a deleted record (REC-03b: exact or
        // dropped, checked in rec03b_vectors).
        let fr: BTreeSet<u32> = ok(read_index(&f, T, 8))
            .values()
            .flatten()
            .copied()
            .collect();
        assert!(
            fr.is_subset(&live),
            "step {step}: deleted id in the French index"
        );
        assert_eq!(
            ok(record_ids(&f, T)),
            live.iter().copied().collect::<Vec<_>>()
        );
        let words = ok(record_bitmap(&f, T));
        let mut bits: BTreeSet<u32> = BTreeSet::new();
        for (j, w) in words.iter().enumerate() {
            bits.extend(
                (0..32)
                    .filter(|i| w >> i & 1 == 1)
                    .map(|i| 32 * j as u32 + i),
            );
        }
        assert_eq!(bits, live, "step {step}: bitmap");
        let last = live.last().map_or(0, |&i| i / 32 + 1);
        assert_eq!(words.len() as u32, last, "step {step}: words");
        if let Err(e) = clean(&f) {
            panic!("step {step}: {e}");
        }
    }
    assert!(peak >= 150, "peak {peak}");
}
