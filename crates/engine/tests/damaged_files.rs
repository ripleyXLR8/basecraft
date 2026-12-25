//! Whole damaged files through the full reader: thousands of variants of a
//! file built here (fixed seed), then hand-made damage. Each gives an error
//! or opens; none panics, hangs or overflows the stack.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::time::Duration;

use engine::Database;
use fmp12::File;
use fmp12::layouts::{Bounds, LayoutObject};
use fmp12::schema::DataType;
use fmp12::schema_edit::{Editor, FieldSpec, RelationshipSpec};
use fmp12::scripts::{Calc, Script, Step, StepParams, id};
use fmstore::tree::ItemKey;
use fmstore::update::{Layout as Pages, put};

const PAGE: usize = 4096;

struct NoNames;
impl fmp12::calc::Resolve for NoNames {
    fn occurrences(&self) -> Vec<(u32, String)> {
        vec![]
    }
    fn fields(&self, _: u32) -> Vec<(u32, String)> {
        vec![]
    }
}

/// Tables, a calculation, a relationship, records,
/// a layout with nested objects and a script.
fn sample() -> Vec<u8> {
    let f = File::from_bytes(fmp12::schema_edit::new_file("Shop").unwrap()).unwrap();
    let t = fmp12::schema::tables(&f).unwrap()[0].id;
    let mut ed = Editor::open(&f).unwrap();
    let name = ed
        .add_field(t, &FieldSpec::new("Name", DataType::Text))
        .unwrap();
    let price = ed
        .add_field(t, &FieldSpec::new("Price", DataType::Number))
        .unwrap();
    ed.add_field(
        t,
        &FieldSpec::calculated("Twice", DataType::Number, "Price * 2 + Length ( Name )"),
    )
    .unwrap();
    let (t2, to2, _) = ed.add_table("Lines").unwrap();
    let key = ed
        .add_field(t2, &FieldSpec::new("Key", DataType::Number))
        .unwrap();
    let to1 = ed.occurrence_id("Shop").unwrap();
    ed.add_relationship(&RelationshipSpec::equal(to1, price, to2, key))
        .unwrap();
    let f = f.replaced(ed.finish().unwrap()).unwrap();
    let mut db = Database::load(&f).unwrap();
    for i in 0..40 {
        let r = db.new_record(t).unwrap();
        let v = [
            (name, format!("item {i} {}", "x".repeat(i))),
            (price, i.to_string()),
        ];
        db.set_values(t, r, &v);
        db.new_record(t2).unwrap();
    }
    let f = f.replaced(db.save(&f).unwrap()).unwrap();
    let mut ls = fmp12::layouts::layouts(&f).unwrap();
    let l = ls.iter_mut().find(|l| l.is_layout()).unwrap();
    let first = l.objects.iter().map(|o| o.id).max().unwrap_or(0) + 1;
    let box_at = |k: u64, kind, parent, text: Option<&str>| LayoutObject {
        id: first + k,
        kind,
        parent,
        bounds: Bounds {
            top: 1.0,
            left: 1.0,
            bottom: 90.0 - 20.0 * k as f64,
            right: 90.0 - 20.0 * k as f64,
        },
        text: text.map(Into::into),
        ..Default::default()
    };
    l.objects.extend([
        box_at(0, 8, None, None),
        box_at(1, 8, Some(first), None),
        box_at(2, 2, Some(first + 1), Some("Hello")),
    ]);
    let f = f
        .replaced(fmp12::save::save_layouts(&f, &ls).unwrap())
        .unwrap();
    let tokens = fmp12::calc::compile("1 + 2", 0, &NoNames).unwrap().tokens;
    let mut step = Step::new(id::SET_VARIABLE);
    step.params = StepParams::SetVariable {
        name: "$x".into(),
        value: Some(Calc(tokens)),
        repetition: None,
    };
    let script = Script {
        id: 1,
        name: "Go".into(),
        options: 0,
        steps: vec![step],
    };
    fmp12::scripts_save::save_scripts(&f, &[script]).unwrap()
}

/// Everything the app reads when it opens and shows a file, then a `save`.
fn exercise(bytes: Vec<u8>, save: bool) {
    let _ = fmstore::recover::check(&bytes);
    let _ = fmstore::session::Session::open(fmstore::session::MemIo::new(bytes.clone()));
    let Ok(f) = File::from_bytes(bytes) else {
        return;
    };
    for l in fmp12::layouts::layouts(&f).unwrap_or_default() {
        for o in &l.objects {
            l.absolute(o);
        }
    }
    let _ = fmp12::scripts::scripts(&f);
    let _ = fmp12::triggers::triggers(&f);
    let _ = fmp12::security::accounts(&f);
    let Ok(mut db) = Database::load(&f) else {
        return;
    };
    let fields: Vec<(u32, usize, Vec<u32>)> = db
        .tables
        .iter()
        .map(|t| {
            let ids = t.fields.iter().map(|f| f.id).collect();
            (t.id, t.records.len().min(3), ids)
        })
        .collect();
    for (t, n, ids) in fields {
        for (r, &f) in (0..n).flat_map(|r| ids.iter().map(move |f| (r, f))) {
            db.value(t, r, f);
        }
        db.new_record(t);
    }
    if save {
        let _ = db.save(&f);
    }
}

/// xorshift, as `fmstore/tests/common`.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as usize
    }
}

/// Variant `n` of `good`: the damage kinds in turn.
fn damage(good: &[u8], n: u64) -> Vec<u8> {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15 ^ n.wrapping_mul(0x2545_F491_4F6C_DD1D));
    r.below(2);
    let mut f = good.to_vec();
    let pages = f.len() / PAGE;
    // An offset in the data of a page, not in its free end.
    let in_data = |r: &mut Rng| {
        let p = 1 + r.below(pages - 1);
        let free = usize::from(u16::from_be_bytes([
            good[p * PAGE + 14],
            good[p * PAGE + 15],
        ]));
        p * PAGE + 20 + r.below((PAGE - 20).saturating_sub(free).max(1))
    };
    match n % 8 {
        0..=3 => {
            for _ in 0..1 + r.below(3) {
                let at = in_data(&mut r);
                f[at] = match r.below(4) {
                    0 => 0,
                    1 => 0xFF,
                    2 => f[at] ^ (1 << r.below(8)),
                    _ => r.below(256) as u8,
                };
            }
        }
        // A page header: links, kind, free count.
        4 => {
            let at = r.below(pages) * PAGE + r.below(20);
            f[at] = r.below(256) as u8;
        }
        // A link or a child page number changed.
        5 => {
            let at = in_data(&mut r).min(f.len() - 4);
            f[at..at + 4].copy_from_slice(&(r.below(pages + 2) as u32).to_be_bytes());
        }
        6 => f.truncate(r.below(f.len())),
        _ => {
            let (a, b) = (r.below(pages) * PAGE, (1 + r.below(pages - 1)) * PAGE);
            match r.below(2) {
                0 => f[b..b + PAGE].fill(0),
                _ => f.copy_within(a..a + PAGE, b),
            }
        }
    }
    f
}

/// Runs `jobs` on another thread, and fails on a panic or when one variant
/// takes over 20 seconds. Saving takes most of the time: one numbered
/// variant in `saved` is.
fn run(jobs: Vec<(String, Vec<u8>)>, saved: u64) {
    let (send, done) = std::sync::mpsc::channel();
    let names: Vec<String> = jobs.iter().map(|j| j.0.clone()).collect();
    std::thread::spawn(move || {
        for (n, bytes) in jobs {
            let save = n.parse::<u64>().map_or(true, |n| n % saved == 0);
            let r = catch_unwind(AssertUnwindSafe(|| exercise(bytes, save)));
            if send.send(r.is_ok()).is_err() {
                return;
            }
        }
    });
    let bad: Vec<String> = names
        .into_iter()
        .filter(|n| match done.recv_timeout(Duration::from_secs(20)) {
            Ok(ok) => !ok,
            Err(_) => panic!("{n}: no end"),
        })
        .collect();
    assert!(bad.is_empty(), "panicked: {bad:?}");
}

/// `DAMAGED_FROM` and `DAMAGED_COUNT` widen the search.
#[test]
fn mutations_never_panic_or_hang() {
    let var = |n: &str| std::env::var(n).ok().and_then(|v| v.parse::<u64>().ok());
    let (from, count) = (
        var("DAMAGED_FROM").unwrap_or(0),
        var("DAMAGED_COUNT").unwrap_or(2000),
    );
    let good = sample();
    let start = std::time::Instant::now();
    std::thread::scope(|s| {
        for k in 0..4 {
            let good = &good;
            s.spawn(move || {
                for chunk in (from..from + count)
                    .filter(|n| n / 8 % 4 == k)
                    .collect::<Vec<_>>()
                    .chunks(64)
                {
                    let one = |n: &u64| (n.to_string(), damage(good, *n));
                    run(
                        chunk.iter().map(one).collect(),
                        if count == 1 { 1 } else { 5 },
                    );
                }
            });
        }
    });
    println!("{count} variants in {:?}", start.elapsed());
}

/// `value` put at `path` / `key`.
fn with(file: &[u8], path: &[&[u8]], value: &[u8]) -> Vec<u8> {
    let mut f = file.to_vec();
    let key = ItemKey::value(path.iter().map(|k| k.to_vec()).collect());
    put(&mut f, key, value.to_vec(), Pages::default()).unwrap();
    f
}

#[test]
fn hand_made_damage() {
    let good = sample();
    // The privilege flags (key 0A) of a set, empty.
    let flags = with(&good, &[&[23], &[2], &[5], &[1], &[0x0A]], &[]);
    // A group that holds itself, and two that hold each other.
    let f = File::from_bytes(good.clone()).unwrap();
    let ls = fmp12::layouts::layouts(&f).unwrap();
    let l = ls.iter().find(|l| l.objects.len() >= 3).unwrap();
    let ids: Vec<u64> = {
        let nested = l.objects.iter().find(|o| o.kind == 2 && o.parent.is_some());
        let inner = nested.unwrap().parent.unwrap();
        let outer = l.objects.iter().find(|o| o.id == inner).unwrap().parent;
        vec![inner, outer.unwrap()]
    };
    let cycle = |list: &[(u64, u64)]| {
        use fmstore::layouts::{Block, Value};
        let mut block = fmstore::layouts::read_objects(&good, l.id).unwrap().block;
        let items = fmstore::tree::scan_items(&good).unwrap();
        let (key, _) = items.iter().find(|i| i.1 == block.encode()).unwrap();
        for (_, v) in block.0.iter_mut().filter(|(n, _)| *n == 2) {
            let Value::Bytes(b) = v else { continue };
            let mut o = Block::decode(b).unwrap();
            for &(id, child) in list {
                if o.0.contains(&(1, Value::Int(id))) {
                    o.0.retain(|(n, _)| *n != 6);
                    o.0.push((6, Value::Int(child)));
                }
            }
            *b = o.encode();
        }
        let mut b = good.clone();
        put(&mut b, key.clone(), block.encode(), Pages::default()).unwrap();
        let ls = fmp12::layouts::layouts(&File::from_bytes(b.clone()).unwrap()).unwrap();
        let l = ls.iter().find(|x| x.id == l.id).unwrap();
        // One link of the cycle is cut; the group stays on the layout.
        assert!(l.objects.iter().any(|o| o.id == list[0].0));
        b
    };
    let own = cycle(&[(ids[1], ids[1])]);
    let two = cycle(&[(ids[1], ids[0]), (ids[0], ids[1])]);
    // A calculation of 60 000 repetitions, all with a value.
    let mut ed = Editor::open(&f).unwrap();
    let t = ed.table_id("Shop").unwrap();
    let mut spec = FieldSpec::calculated("Many", DataType::Number, "1");
    spec.storage.repetitions = 60_000;
    ed.add_field(t, &spec).unwrap();
    let many = ed.finish().unwrap();
    run(
        vec![
            ("many".into(), many),
            ("flags".into(), flags),
            ("own".into(), own),
            ("two".into(), two),
            ("good".into(), good),
        ],
        1,
    );
}

/// A chain of 15 000 terms, or nesting without end, is refused rather than
/// overflow the stack; 1 900 terms still evaluate.
#[test]
fn endless_formulas() {
    let sum = |n: usize| vec!["1"; n].join("+");
    for (src, want) in [
        (sum(1_900), Some("1900")),
        (sum(15_000), None),
        ("(".repeat(30_000), None),
        (format!("{}1", "-".repeat(30_000)), None),
    ] {
        // The debug build's frames are large; 2 MB as any thread has.
        let r = std::thread::spawn(move || {
            calc::evaluate(&src, &mut calc::MemoryContext::default()).map(|v| v.to_text())
        });
        assert_eq!(r.join().unwrap().ok().as_deref(), want);
    }
}
