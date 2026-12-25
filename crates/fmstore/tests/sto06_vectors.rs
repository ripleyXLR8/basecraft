//! STO-06 §3 (R01–R16) and §2.2–2.5, through [`fmstore::recover`], on a
//! synthetic file (a table with records, a real index, a layout and
//! cached settings) and its damaged copies K00–K13 made as STO-02 §3.1
//! describes, the "page 10" being the middle page of the leaf chain.
//! Page counts the spec gives for its own 54-page file are checked as
//! rules (N − 1 blocks, one page fewer, …). Run with `--nocapture` for
//! the summary.
#![allow(clippy::panic)]

mod common;

use std::path::Path;

use common::Tally;
use fmstore::fields::{DataType, NewField, create_field};
use fmstore::header::{Header, PAGE_SIZE, max_page_stamp};
use fmstore::index::{Lang, build_index};
use fmstore::layouts::{NewKind, create_layout};
use fmstore::occurrences::read_occurrences;
use fmstore::pages::{KIND_LEAF, Page, chain, page_count};
use fmstore::record::{Record, read_record};
use fmstore::records::{FieldInfo, create_record, record_ids, record_path};
use fmstore::recover::{
    self, ACCESS_DAMAGED, CHECK_OK, CONFIRM_NO_ANALYSIS, IndexTiming, LOCKED, LOG_HEADER, Locks,
    LogLine, LogTime, Mode, Options, RECOVER_OK, RECOVER_PARTIAL, RECOVER_WARNING, check,
    output_name,
};
use fmstore::runtime::{FileSystem, MemFs};
use fmstore::stream::{Event, decode};
use fmstore::tables::{Author, create_table, key_number};
use fmstore::tree::{ItemKey, scan_items};
use fmstore::update::{Layout, put};

const WHO: Author<'static> = Author {
    user: "user1ab",
    account: "Admin",
};
const T: u32 = 129;
const RECS: usize = 330;
const LOOSE: Layout = Layout {
    leaf: 3000,
    index: 3000,
};

fn ok<T, E: std::fmt::Debug>(r: Result<T, E>) -> T {
    match r {
        Ok(v) => v,
        Err(e) => panic!("unexpected error: {e:?}"),
    }
}

fn base() -> Vec<u8> {
    let mut f = ok(fmstore::tree::build_items(Header::new(0x0400), &[], LOOSE));
    ok(create_table(&mut f, "loc", WHO, LOOSE));
    let mut fields = vec![];
    for n in ["a", "b"] {
        let spec = NewField::standard(DataType::Text);
        fields.push(ok(create_field(&mut f, T, n, &spec, WHO, LOOSE)).0);
    }
    let info = ok(FieldInfo::from_catalog(&f, T));
    for i in 0..RECS {
        let mut r = Record::default();
        for (j, &fid) in fields.iter().enumerate() {
            let text = format!("enreg {i} rubrique {j} {}", "y".repeat(20 + i % 25));
            r.fields
                .entry(ok(u16::try_from(fid)))
                .or_default()
                .insert(1, text);
        }
        ok(create_record(&mut f, T, &r, &info, LOOSE));
    }
    ok(build_index(
        &mut f,
        T,
        ok(u16::try_from(fields[0])),
        Lang::Unicode,
        LOOSE,
    ));
    let occ = ok(read_occurrences(&f))
        .into_iter()
        .find(|(_, o)| o.def.as_ref().is_some_and(|d| d.table == T))
        .map(|(id, _)| id)
        .unwrap_or_else(|| panic!("no occurrence"));
    ok(create_layout(
        &mut f,
        "Formulaire",
        occ,
        NewKind::Form,
        true,
        None,
        WHO,
        LOOSE,
    ));
    // Cached settings: remembered find, import / export orders, recent finds.
    let o = key_number(occ).unwrap_or_default();
    for sub in [0x07u8, 0x84, 0x85] {
        ok(put(
            &mut f,
            ItemKey::value(vec![o.clone(), vec![sub]]),
            b"TABS".to_vec(),
            LOOSE,
        ));
    }
    ok(put(
        &mut f,
        ItemKey::value(vec![vec![2], vec![0x5D], vec![1]]),
        b"crit".to_vec(),
        LOOSE,
    ));
    f
}

fn page(f: &[u8], p: u32) -> Page<'_> {
    Page::at(f, p).unwrap_or_else(|| panic!("no page {p}"))
}

fn set_u32(f: &mut [u8], p: u32, at: usize, v: u32) {
    let o = p as usize * PAGE_SIZE + at;
    f[o..o + 4].copy_from_slice(&v.to_be_bytes());
}

/// The damaged copies of STO-02 §3.1 used by STO-06, and the pages
/// involved: `mid` (page "10"), its next `z` and next-but-one `z2`, and
/// the swapped pair `x` → `y` (pages "13" → "12").
struct Copies {
    k: Vec<(&'static str, Vec<u8>)>,
    mid: u32,
    z2: u32,
    x: u32,
    y: u32,
}

fn copies(b: &[u8]) -> Copies {
    let desc: Vec<u32> = chain(b, KIND_LEAF).map(|p| p.number()).collect();
    let i = desc.len() / 2;
    let (mid, z2) = (desc[i], desc[i + 2]);
    let (x, y) = (desc[i - 3], desc[i - 2]);
    let mut k01 = b.to_vec();
    set_u32(&mut k01, mid, 4, z2);
    let mut k05 = b.to_vec();
    let free = page(b, mid).free() + 8;
    let o = mid as usize * PAGE_SIZE + 0x0E;
    k05[o..o + 2].copy_from_slice(&free.to_be_bytes());
    let mut k10 = b.to_vec();
    k10[mid as usize * PAGE_SIZE..(mid as usize + 1) * PAGE_SIZE].fill(0);
    // K11: the last byte of a value in the middle of the page.
    let mut k11 = b.to_vec();
    let instrs = ok(decode(page(b, mid).data()));
    let at = (1..instrs.len() - 1)
        .find(|&j| matches!(&instrs[j].event, Event::Value { value, .. } if value.len() > 4))
        .map(|j| instrs[j + 1].offset - 1)
        .unwrap_or_else(|| panic!("no value"));
    k11[mid as usize * PAGE_SIZE + 0x14 + at] ^= 0xFF;
    let mut k12 = b.to_vec();
    let (xs, ys) = (x as usize * PAGE_SIZE, y as usize * PAGE_SIZE);
    let px = b[xs..xs + PAGE_SIZE].to_vec();
    k12.copy_within(ys..ys + PAGE_SIZE, xs);
    k12[ys..ys + PAGE_SIZE].copy_from_slice(&px);
    let k13 = b[..b.len() - PAGE_SIZE].to_vec();
    Copies {
        k: vec![
            ("k00_none.fmp12", b.to_vec()),
            ("k01_next_wrong.fmp12", k01),
            ("k05_free_plus8.fmp12", k05),
            ("k10_zeroed.fmp12", k10),
            ("k11_flipped.fmp12", k11),
            ("k12_swapped.fmp12", k12),
            ("k13_last_removed.fmp12", k13),
        ],
        mid,
        z2,
        x,
        y,
    }
}

/// The records whose data is in the file (distinct ids under `t/05`),
/// after checking that the file opens and every listed record reads.
fn record_count(f: &[u8]) -> Option<usize> {
    Header::open(f).ok()?;
    for id in record_ids(f, T).ok()? {
        read_record(f, &record_path(T, id)?).ok()?;
    }
    let t = key_number(T)?;
    let ids: std::collections::BTreeSet<Vec<u8>> = scan_items(f)
        .ok()?
        .into_iter()
        .filter(|(k, _)| k.full.len() > 3 && k.full[0] == t && k.full[1] == [5])
        .map(|(k, _)| k.full[2].clone())
        .collect();
    Some(ids.len())
}

fn msgs(lines: &[LogLine]) -> Vec<&str> {
    lines.iter().map(|l| l.message.as_str()).collect()
}

fn has(lines: &[LogLine], code: u16, msg: &str) -> bool {
    lines.iter().any(|l| l.code == code && l.message == msg)
}

const AT: LogTime = LogTime {
    year: 2026,
    month: 12,
    day: 1,
    hour: 14,
    minute: 57,
    second: 58,
    millis: 592,
    offset_minutes: 60,
};

#[test]
fn sto06_check_and_recover() {
    let mut t = Tally::default();
    let b = base();
    let n = page_count(&b) as u32;
    let records = record_count(&b).unwrap_or(0);
    let c = copies(&b);
    let k = |name: &str| -> &[u8] {
        &c.k.iter()
            .find(|(n, _)| n.starts_with(name))
            .unwrap_or_else(|| panic!("{name}"))
            .1
    };
    let before: Vec<Vec<u8>> = c.k.iter().map(|(_, f)| f.clone()).collect();
    println!(
        "base: {n} pages, {records} records; mid page {}, swapped {} → {}",
        c.mid, c.x, c.y
    );
    let (mid, x, y) = (c.mid, c.x, c.y);

    // ---- §2.2 consistency check (R01–R07).
    let r = check(k("k00"));
    t.check(
        "R01 K00: N−1 blocks, 0 bad",
        r.total == n - 1 && r.bad == 0 && r.errors.is_empty() && r.reset_counter.is_none(),
        || format!("{r:?}"),
    );
    let log = r.log_lines(false);
    t.check(
        "R01 log + alert",
        log.len() == 2
            && log[0].message
                == format!("*** Contrôle de cohérence démarré, {} bloc(s) à contrôler au total", n - 1)
            && log[1].code == 0
            && log[1].message
                == format!("*** Contrôle de cohérence terminé, {} bloc(s) contrôlé(s)", n - 1)
            && r.alert()
                == format!(
                    "{CHECK_OK}\n\nRécapitulatif du contrôle de cohérence:\n  {0} blocs au total.\n  {0} blocs traités.\n  0 blocs incorrects.",
                    n - 1
                ),
        || format!("{log:?}"),
    );
    let r = check(k("k01"));
    t.check(
        "R02 K01: 1 bad, 8437 « page 10, lien de page précédente 8 incorrect »",
        r.bad == 1
            && r.codes() == [8437]
            && r.errors[0].message
                == format!(
                    "ERREUR : page {mid}, lien de page précédente {} incorrect",
                    c.z2
                ),
        || format!("{r:?}"),
    );
    let log = r.log_lines(false);
    t.check(
        "R02 log: closing 805",
        log.last().is_some_and(|l| {
            l.code == 805
                && l.message
                    == format!(
                        "ECHEC du contrôle de cohérence ; 1 bloc(s) incorrect(s) trouvé(s) sur {} contrôlé(s)",
                        n - 1
                    )
        }) && r.alert().starts_with("Avertissement : le contrôle de cohérence a détecté"),
        || format!("{log:?}"),
    );
    let r = check(k("k05"));
    t.check(
        "R03 K05: 1 bad, 8440 « page 10, structure incorrecte »",
        r.bad == 1
            && r.codes() == [8440]
            && r.errors[0].message == format!("ERREUR : page {mid}, structure incorrecte"),
        || format!("{r:?}"),
    );
    let r = check(k("k10"));
    t.check(
        "R04 K10: 2 bad, 8444, 8437, 8433 with the spec's texts",
        r.bad == 2
            && r.codes() == [8444, 8437, 8433]
            && msgs(&r.errors)
                == [
                    format!("ERREUR : l'entrée d'index de la page 1 ne correspond pas à la première feuille de la page de données {mid}"),
                    format!("ERREUR : page {mid}, lien de page précédente {mid} incorrect"),
                    format!("ERREUR : l'index ne mène pas à la première entrée de la page {mid}, mais à la page 0"),
                ],
        || format!("{r:?}"),
    );
    let r = check(k("k11"));
    t.check(
        "R05 K11: flipped data byte not detected",
        r.bad == 0,
        || format!("{r:?}"),
    );
    let r = check(k("k12"));
    t.check(
        "R06 K12: 3 bad; 8444 ×2, 8437, 8438, 8433 ×2",
        r.bad == 3
            && r.codes() == [8444, 8444, 8437, 8438, 8433, 8433]
            && r.errors[2].message
                == format!("ERREUR : page {y}, lien de page précédente {y} incorrect")
            && r.errors[3].message
                == format!("ERREUR : page {x}, lien de page suivante {x} incorrect")
            && r.errors[0].message.ends_with(&format!("données {y}"))
            && r.errors[1].message.ends_with(&format!("données {x}")),
        || format!("{r:?}"),
    );
    let r = check(k("k13"));
    // 8433 for every index entry after the missing page (spec: pages 3 … 51).
    let order: Vec<u32> = {
        let mut v: Vec<u32> = chain(&b, KIND_LEAF).map(|p| p.number()).collect();
        v.reverse();
        v
    };
    let after = order.len() - 1 - order.iter().position(|&p| p == n - 1).unwrap_or(0);
    t.check(
        "R07 K13: N−2 blocks, 1 bad, 8430, 8441, then 8433 per later entry",
        r.total == n - 2
            && r.bad == 1
            && r.codes()[..2] == [8430, 8441]
            && r.errors[0].message
                == format!(
                    "ERREUR : la dernière page {} ne correspond pas à la page de fin de fichier {}",
                    n - 1,
                    n - 2
                )
            && r.errors[1].message
                == format!(
                    "ERREUR : la page d'index 1 pointe vers des données manquantes page {}",
                    n - 1
                )
            && r.codes()[2..].iter().all(|&c| c == 8433)
            && r.codes().len() - 2 == after,
        || format!("{r:?} (expected {after} × 8433)"),
    );

    // ---- §2.3 default recovery (R08–R11).
    let d = Options::default();
    t.check(
        "§2.1 defaults: rebuild, schema, structure, indexes now, cache, no bypass",
        d.mode == Mode::Rebuild
            && d.schema
            && d.structure
            && d.indexes
            && d.index_timing == IndexTiming::Now
            && d.clear_cache
            && !d.bypass_startup
            && !d.needs_confirmation()
            && Options::all_off(Mode::Rebuild).needs_confirmation()
            && CONFIRM_NO_ANALYSIS.starts_with("Vous avez choisi"),
        || format!("{d:?}"),
    );
    t.check(
        "§2.1 default output name",
        output_name("k00_none.fmp12") == "k00_none Récupéré.fmp12",
        || output_name("k00_none.fmp12"),
    );
    let mut outputs = Vec::new();
    let (r00, rep00) = ok(recover::recover("k00_none.fmp12", k("k00"), &d));
    let p00 = page_count(&r00);
    let logical = recover::logical_copy(k("k00")).unwrap_or_default();
    let h = ok(Header::open(&r00));
    t.check(
        "R08 K00: compacted, N−2 data pages read, no problem",
        p00 <= n as usize
            && rep00.compacted
            && rep00.pages == n as usize - 2
            && rep00.skipped.total() == 0
            && rep00.alert().starts_with(RECOVER_OK)
            && rep00.alert().contains(&format!(
                "Résultats de la récupération :\n  Blocs de fichier : {} blocs analysés et reconstitués, 0 blocs de données incorrects ignorés.\n  Schéma : rubriques et tables analysées, 0 éléments modifiés.\n  Structure : analysée ; 0 éléments modifiés.\n  Index de rubrique : reconstitués.",
                n - 2
            )),
        || format!("{p00} pages, {rep00:?}"),
    );
    t.check(
        "§2.3 output: counter = largest stamp, page 1 0x08 = N−1, flag AC",
        h.counter() == u128::from(max_page_stamp(&r00))
            && h.closed_cleanly()
            && page(&r00, 1).last_page() == p00 as u32 - 1
            && h.counter() < 0x8000,
        || format!("counter {:X}", h.counter()),
    );
    t.check(
        "R08 records all kept; reopens",
        record_count(&r00) == Some(records),
        || format!("{:?}", record_count(&r00)),
    );
    let items: Vec<_> = ok(scan_items(&r00));
    t.check(
        "§2.3 cached settings removed (07/84/85, 02/5D)",
        !items.iter().any(|(k, _)| {
            k.full.first() == Some(&vec![2]) && k.full.get(1) == Some(&vec![0x5D])
                || k.full.len() == 2 && [[0x07], [0x84], [0x85]].iter().any(|s| k.full[1] == s[..])
        }),
        || "still there".into(),
    );
    outputs.push(("R08", r00.clone()));
    for name in ["k01", "k11", "k12"] {
        let (o, rep) = ok(recover::recover(name, k(name), &d));
        t.check(
            &format!("R09 {name}: repaired, same pages as K00's output, no problem"),
            page_count(&o) == p00
                && rep.skipped.total() == 0
                && rep.alert().starts_with(RECOVER_OK)
                && record_count(&o) == Some(records)
                && check(&o).ok(),
            || format!("{} pages, {rep:?}", page_count(&o)),
        );
    }
    for (name, code, what) in [
        ("k05", 8452u16, "structure incorrecte"),
        ("k10", 8451, "en-tête rempli de zéros incorrect"),
    ] {
        let (o, rep) = ok(recover::recover(name, k(name), &d));
        let i = rep
            .lines
            .iter()
            .position(|l| l.code == code)
            .unwrap_or(usize::MAX);
        t.check(
            &format!("R10 {name}: 1 block left out ({code}), N−3 read, AVERTISSEMENT"),
            rep.skipped.total() == 1
                && rep.pages == n as usize - 3
                && page_count(&o) <= p00
                && rep.alert().starts_with(RECOVER_WARNING)
                && rep.lines[i].message == format!("ERREUR : page {mid}, {what}, élément ignoré")
                && rep.lines[i + 1]
                    .message
                    .starts_with("La page ignorée commence par des données du type : ")
                && has(&rep.lines, 8495, RECOVER_WARNING)
                && record_count(&o).is_some_and(|r| r <= records && r > 0)
                && check(&o).ok(),
            || {
                format!(
                    "{} pages (K00 {p00}), records {:?}, check {:?}",
                    page_count(&o),
                    record_count(&o),
                    check(&o).ok()
                )
            },
        );
        outputs.push(("R10", o));
    }
    let e = recover::recover("k13_last_removed.fmp12", k("k13"), &d);
    t.check(
        "R11 K13: failure 808, no file",
        e.as_ref().is_err_and(|e| {
            e.code == 808
                && e.alert == ACCESS_DAMAGED
                && e.lines.last().is_some_and(|l| {
                    l.code == 808
                        && l.message
                            == "ERREUR : la récupération de 'k13_last_removed.fmp12' a échoué"
                })
        }),
        || format!("{e:?}"),
    );

    // ---- §2.4 advanced options (R12–R14).
    let mut locks = Locks::default();
    let asis = Options {
        mode: Mode::AsIs,
        ..d
    };
    let r = locks.recover("r00_asis.fmp12", k("k00"), &asis);
    t.check(
        "R12 as-is K00: success, « copiés tels quels »",
        r.as_ref().is_ok_and(|(o, rep)| {
            page_count(o) == p00
                && rep.alert().starts_with(RECOVER_PARTIAL)
                && rep.blocks_line() == "Blocs de fichier : copiés tels quels."
        }),
        || format!("{:?}", r.as_ref().map(|x| &x.1)),
    );
    if let Ok((o, _)) = r {
        outputs.push(("R12", o));
    }
    let e = locks.recover("r10_asis.fmp12", k("k10"), &asis);
    let e2 = locks.recover("r10_asis.fmp12", k("k10"), &asis);
    t.check(
        "R12 as-is K10: 807, no file, then the source is locked (300)",
        e.as_ref().is_err_and(|e| {
            e.code == 807
                && e.alert
                    .starts_with("“r10_asis Récupéré.fmp12” n'est pas un document FileMaker")
        }) && e2
            .as_ref()
            .is_err_and(|e| e.code == 300 && e.alert == LOCKED)
            && locks.is_locked("r10_asis.fmp12"),
        || format!("{e:?} / {e2:?}"),
    );
    let logical_opts = Options {
        mode: Mode::Logical,
        ..d
    };
    let r = recover::recover("r00_logical.fmp12", k("k00"), &logical_opts);
    t.check(
        "R13 logical K00: the compacted copy's page count, « structure logique copiée »",
        r.as_ref().is_ok_and(|(o, rep)| {
            page_count(o) == page_count(&logical)
                && page_count(o) <= p00
                && rep.blocks_line() == "Blocs de fichier : structure logique copiée."
                && record_count(o) == Some(records)
        }),
        || {
            format!(
                "{:?} vs {}",
                r.as_ref().map(|x| page_count(&x.0)),
                page_count(&logical)
            )
        },
    );
    if let Ok((o, _)) = r {
        outputs.push(("R13", o));
    }
    let e = recover::recover("r10_logical.fmp12", k("k10"), &logical_opts);
    t.check(
        "R13 logical K10: 20404 then 300, « verrouillé », no file",
        e.as_ref().is_err_and(|e| {
            let codes: Vec<u16> = e.lines.iter().map(|l| l.code).filter(|&c| c != 0).collect();
            codes == [20404, 300] && e.alert == LOCKED && e.code == 300
        }),
        || format!("{e:?}"),
    );
    let off = Options::all_off(Mode::Rebuild);
    let r = recover::recover("r10_off.fmp12", k("k10"), &off);
    match r {
        Ok((o, rep)) => {
            let h = ok(Header::open(&o));
            let stamp = max_page_stamp(&o);
            let rc = check(&o);
            t.check(
                "R14 all boxes off K10: N−1 pages, not compacted, counter below the stamps",
                page_count(&o) == n as usize - 1
                    && !rep.compacted
                    && h.counter() < u128::from(stamp)
                    && rep.alert().starts_with(RECOVER_WARNING)
                    && rep.alert().contains("Schéma : non analysé.\n  Structure : non analysée.\n  Index de rubrique : non modifiés.")
                    && rep.alert().ends_with("le schéma et la structure.")
                    && ["Récupération du schéma omise", "Récupération des index omise", "Récupération de catalogue de thèmes omise"]
                        .iter()
                        .all(|m| has(&rep.lines, 0, m)),
                || format!("{} pages, counter {:X}, stamp {stamp:X}", page_count(&o), h.counter()),
            );
            let log = rc.log_lines(false);
            let before = o.clone();
            t.check(
                "R14 check: « Réinitialiser numéro de séquence … » and no problem, nothing written",
                rc.ok()
                    && rc.reset_counter == Some(stamp)
                    && has(
                        &log,
                        0,
                        &format!("Réinitialiser numéro de séquence de bloc maximum à {stamp}"),
                    )
                    && before == o
                    && record_count(&o).is_some_and(|r| r <= records),
                || format!("{rc:?}"),
            );
            outputs.push(("R14", o));
        }
        Err(e) => t.check("R14 all boxes off K10", false, || format!("{e:?}")),
    }
    // 🔸 one box at a time and *Plus tard*: marked, not observed.
    for (what, o) in [
        (
            "schema only",
            Options {
                structure: false,
                ..d
            },
        ),
        ("structure only", Options { schema: false, ..d }),
        (
            "indexes later",
            Options {
                index_timing: IndexTiming::Later,
                ..d
            },
        ),
        (
            "indexes off",
            Options {
                indexes: false,
                ..d
            },
        ),
    ] {
        let r = recover::recover("k00", k("k00"), &o);
        t.check(
            &format!("🔸 {what}: a readable file with every record"),
            r.as_ref()
                .is_ok_and(|(f, _)| record_count(f) == Some(records) && check(f).ok()),
            || format!("{:?}", r.map(|x| x.1.lines)),
        );
    }

    // ---- R15: the outputs pass the check with fewer blocks.
    for (id, o) in &outputs {
        let r = check(o);
        t.check(
            &format!("R15 {id} output passes the check"),
            r.ok() && r.total == page_count(o) as u32 - 1 && r.total < n - 1,
            || format!("{r:?}"),
        );
    }
    // ---- R16: sources unchanged.
    t.check(
        "R16 sources byte-identical after the runs",
        c.k.iter().map(|(_, f)| f).eq(before.iter()),
        || "changed".into(),
    );

    // ---- §2.5 the log.
    let mut fs = MemFs::default();
    let src = Path::new("/db/k01_next_wrong.fmp12");
    let cr = check(k("k01"));
    let (_, rep) = ok(recover::recover("k01_next_wrong.fmp12", k("k01"), &d));
    let w1 = recover::append_log(&mut fs, src, AT, &cr.log_lines(false));
    let w2 = recover::append_log(&mut fs, src, AT, &rep.lines);
    let bytes = fs.read(Path::new("/db/Recuperer.log")).unwrap_or_default();
    let text = String::from_utf8(bytes.clone()).unwrap_or_default();
    let lines: Vec<&str> = text.split_terminator("\r\n").collect();
    let n_lines = cr.log_lines(false).len() + rep.lines.len();
    t.check(
        "§2.5 BOM + header once, CR LF, appended, TSV",
        w1 && w2
            && bytes.starts_with(&[0xEF, 0xBB, 0xBF])
            && text.matches('\u{FEFF}').count() == 1
            && lines[0] == format!("\u{FEFF}{LOG_HEADER}")
            && text.matches(LOG_HEADER).count() == 1
            && !text.replace("\r\n", "").contains('\n')
            && lines.len() == 1 + n_lines
            && lines[1..].iter().all(|l| l.split('\t').count() == 4),
        || text.clone(),
    );
    t.check(
        "§2.5 line format: « 2026-12-01 14:57:58.592 +0100 → 8437 ERREUR : page 10, lien … »",
        lines.contains(
            &format!(
                "2026-12-01 14:57:58.592 +0100\tk01_next_wrong.fmp12\t8437\tERREUR : page {mid}, lien de page précédente {} incorrect",
                c.z2
            )
            .as_str(),
        ) && LogTime { offset_minutes: -330, ..AT }.to_string() == "2026-12-01 14:57:58.592 -0530",
        || text.clone(),
    );
    let m = msgs(&rep.lines);
    let pos = |s: &str| {
        m.iter()
            .position(|x| x.starts_with(s))
            .unwrap_or(usize::MAX)
    };
    let seq = [
        "*** Récupération de 'k01_next_wrong.fmp12' démarrée",
        "Analyse des blocs et reconstitution du fichier...",
        "Analyse terminée, ",
        "Reconstitution de ",
        "Copie ou reconstitution des blocs de fichier terminée",
        "Récupération : catalogue de polices",
        "Récupération : catalogue de tables",
        "Récupération : catalogue de alias de table",
        "Dépendances relationnelles supprimées",
        "Récupération : catalogue de rubriques",
        "Récupération des données pour la table 'loc'",
        "Evaluation de la bibliothèque (129)",
        "Index de valeurs reconstitué pour la rubrique 'a' ; ",
        "Récupération : catalogue de listes de valeurs",
        "Récupération : catalogue de thèmes",
        "Récupération : catalogue de modèles",
        "Évaluation de la bibliothèque pour les modèles",
        "Récupération : catalogue de scripts",
        "Récupération : catalogue de menus personnalisés",
        "Récupération : catalogue de jeux de menus personnalisés",
        "Dernier format de page utilisé supprimé",
        "Derniers jeux trouvés utilisés supprimés",
        "La fonction de récupération a constitué",
        "Remarque : la fonction de récupération",
        "Schéma : ",
        "Structure : ",
        "La taille du fichier après la récupération est de ",
        "*** Récupération de 'k01_next_wrong Récupéré.fmp12' terminée",
    ];
    let ps: Vec<usize> = seq.iter().map(|s| pos(s)).collect();
    t.check(
        "§2.5 recovery log sequence",
        ps.windows(2).all(|w| w[0] < w[1] && w[1] != usize::MAX)
            && has(&rep.lines, 0, "Récupération : modèle 'Formulaire' (1)")
            && has(&rep.lines, 0, "Récupération : menu personnalisé '[Format]' (1)")
            && has(&rep.lines, 0, "Récupération : table 'loc' (129)")
            && has(&rep.lines, 0, "Reconstitution de la liste d'ordre catalogue de tables : nom | personnalisé | type | référence rapide"),
        || format!("{ps:?}\n{m:#?}"),
    );
    let (_, rep10) = ok(recover::recover("k10_zeroed.fmp12", k("k10"), &d));
    let m10 = msgs(&rep10.lines);
    t.check(
        "§2.5 warning conclusion: 8495, blocks line, the four counts",
        m10.contains(&"  blocs avec en-tête rempli de zéros : 1")
            && m10.contains(&"  blocs avec structure incorrecte : 0")
            && m10.contains(&"  blocs avec données se chevauchant : 0")
            && m10.contains(&"  blocs avec en-tête impossible à charger : 0")
            && m10.iter().any(|l| l.starts_with("Blocs de fichier : ")),
        || format!("{m10:#?}"),
    );
    t.report("STO-06");
}

/// What FileMaker 26 leaves in a sound file: an index entry kept as it was
/// after its page's first item was deleted, and a last page marked free
/// that no list names (its check notes 8432 and ends without a problem).
#[test]
fn stale_index_entries_and_free_pages_are_sound() {
    let mut f = base();
    let (p, cut) = chain(&f, KIND_LEAF)
        .find_map(|p| {
            let v = ok(decode(p.data()));
            let i = v
                .iter()
                .position(|i| matches!(i.event, Event::Value { .. } | Event::Marker))?;
            let two = matches!(v[i].event, Event::Value { .. })
                && matches!(v.get(i + 1)?.event, Event::Value { .. })
                && v[i].path == v[i + 1].path;
            (two && p.number() != 2).then(|| (p.number(), v[i].offset..v[i + 1].offset))
        })
        .unwrap_or_else(|| panic!("no page"));
    let o = p as usize * PAGE_SIZE;
    let free = page(&f, p).free() + cut.len() as u16;
    let data = o + 0x14;
    f.copy_within(data + cut.end..o + PAGE_SIZE, data + cut.start);
    f[o + PAGE_SIZE - cut.len()..o + PAGE_SIZE].fill(0);
    f[o + 0x0E..o + 0x10].copy_from_slice(&free.to_be_bytes());
    let last = page_count(&f) as u32;
    set_u32(&mut f, 1, 8, last);
    let mut freed = vec![0; PAGE_SIZE];
    freed[0x0C..0x10].copy_from_slice(&[0xFF, 0xFF, 0x0F, 0xEC]);
    f.extend(freed);
    let r = check(&f);
    assert!(r.ok(), "{r:?}");
    // A free page with something in it is damaged.
    let at = f.len() - 1;
    f[at] = 1;
    assert_eq!(check(&f).codes(), [8440]);
}
