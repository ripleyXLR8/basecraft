//! FND-06: summary fields over a found set.
//!
//! - [`Summary`]: a summary field's definition (operation, options, the
//!   summarised field and the second field), by field name.
//! - [`over`]: the value over the found set; [`per_record`]: the field's
//!   value on each record of the found set (running summaries, fractions);
//!   [`sub_summaries`] and [`summary_by`] (`GetSummary`): the value per
//!   sort group.
//! - [`groups`]: the sort groups of a found set by a break field, nested in
//!   the sort keys before it; [`crate::sort::group_key`] says what makes a
//!   group.
//! - A fraction of total over a part of the found set (a record, a group,
//!   the found set) is the part's total over its base: the found set's
//!   total, or, subtotaled, the total of the break group holding the part
//!   (§2.4). 🔸 Empty when the part spans several break groups, when the
//!   break field is not a sort key (so always for [`over`], which has no
//!   sort), and when the base is 0. Over the whole found set, a plain
//!   fraction is 1.
//!
//! Each function gives one [`Value`] per result: one, or one per
//! repetition of the summarised field when it is summarised individually.

use std::ops::Range;

use cal02::{Context, Number};

use crate::sort::{FoundSet, GroupKey, SortKey, SortState, group_key};
use crate::{Env, RecordId, Table};

/// Byte 0 of the summary options (FND-06 §2.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Operation {
    Total,
    Average,
    Count,
    Minimum,
    Maximum,
    StdDev,
    /// « Part dans le total de ».
    Fraction,
    List,
}

/// A summary field (FND-06 §2.1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Summary {
    pub operation: Operation,
    /// The summarised field.
    pub field: String,
    /// « Progressif » (Total and Count only).
    pub running: bool,
    /// « Recommencer les statistiques pour chaque groupe trié », by
    /// [`Summary::second`] (running Total and Count only).
    pub restart: bool,
    /// The operation's variant: weighted average (by [`Summary::second`]),
    /// standard deviation by population, subtotaled fraction (by
    /// [`Summary::second`]).
    pub variant: bool,
    /// « Récapituler les répétitions » individually.
    pub individual: bool,
    /// The weight or break field. Used only when the options call for it.
    pub second: Option<String>,
}

impl Summary {
    pub fn new(operation: Operation, field: &str) -> Self {
        Summary {
            operation,
            field: field.to_string(),
            running: false,
            restart: false,
            variant: false,
            individual: false,
            second: None,
        }
    }
}

/// A summary result. A list (§2.3) is its entries joined by `\r` (¶).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    Empty,
    /// `?`: no defined result (the sample standard deviation of one value,
    /// §2.3).
    Error,
    Number(Number),
    Text(String),
}

/// The sort keys of a found set, none when it is unsorted.
pub fn sort_keys(fs: &FoundSet) -> &[SortKey] {
    match (&fs.spec, fs.state) {
        (Some(s), SortState::Sorted | SortState::PartlySorted) => &s.keys,
        _ => &[],
    }
}

/// The groups of `records` (found-set order, sorted by `keys`) by field
/// `by`: runs of records equal on every key up to and including `by`'s
/// (nested groups, §2.5), as index ranges. `None` when `by` is not a sort
/// key. Related keys (`occurrence::field`) do not split groups (🔸).
///
/// 🔸 A field listed more than once in `keys` groups at its **first**
/// position: a later key on the same field cannot reorder records already
/// equal on it, so the groups are the runs of that first key (nested in the
/// keys before it), whatever follows.
pub fn groups<T: Table + ?Sized>(
    table: &T,
    records: &[RecordId],
    keys: &[SortKey],
    by: &str,
) -> Option<Vec<Range<usize>>> {
    let level = keys.iter().position(|k| k.field == by)?;
    let cols: Vec<Vec<Option<GroupKey>>> = keys[..=level]
        .iter()
        .map(|k| {
            records
                .iter()
                .map(|&r| group_key(table, &k.field, &table.value(r, &k.field)))
                .collect()
        })
        .collect();
    let mut out = Vec::new();
    let mut start = 0;
    for i in 1..=records.len() {
        if i == records.len() || cols.iter().any(|c| c[i] != c[i - 1]) {
            out.push(start..i);
            start = i;
        }
    }
    Some(out)
}

/// The number of results: the repetitions of the summarised field when it
/// is summarised individually, else 1.
fn width<T: Table + ?Sized>(table: &T, s: &Summary) -> usize {
    if s.individual {
        table.repetitions(&s.field).max(1)
    } else {
        1
    }
}

/// The entries of record `r` for result `col`: its repetition `col + 1`
/// individually, else every repetition.
fn entries<T: Table + ?Sized>(table: &T, s: &Summary, r: RecordId, col: usize) -> Vec<String> {
    if s.individual {
        vec![table.repetition(r, &s.field, col + 1)]
    } else {
        (1..=table.repetitions(&s.field))
            .map(|rep| table.repetition(r, &s.field, rep))
            .collect()
    }
}

fn num(env: &Env, raw: &str) -> Option<Number> {
    cal02::text_to_number(raw, &env.num).ok().flatten()
}

fn int(n: usize) -> Number {
    Number::from_i64(i64::try_from(n).unwrap_or(i64::MAX))
}

fn sum<'a>(it: impl IntoIterator<Item = &'a Number>) -> Option<Number> {
    it.into_iter()
        .try_fold(None::<Number>, |acc, n| match acc {
            None => Some(Some(n.clone())),
            Some(a) => a.add(n).ok().map(Some),
        })
        .flatten()
}

fn div(a: &Number, b: &Number) -> Value {
    a.div(b, &Context::default())
        .map_or(Value::Empty, Value::Number)
}

fn number(n: Option<Number>) -> Value {
    n.map_or(Value::Empty, Value::Number)
}

/// The weighted average of §2.3: Σ(x × w) / Σ w over the numeric values
/// with a numeric weight.
fn weighted(xs: &[(Number, Option<Number>)]) -> Value {
    let pairs: Vec<(&Number, &Number)> = xs
        .iter()
        .filter_map(|(x, w)| Some((x, w.as_ref()?)))
        .collect();
    let products: Option<Vec<Number>> = pairs.iter().map(|(x, w)| x.mul(w).ok()).collect();
    match (
        products.and_then(|p| sum(&p)),
        sum(pairs.iter().map(|(_, w)| *w)),
    ) {
        (Some(p), Some(w)) => div(&p, &w),
        _ => Value::Empty,
    }
}

/// The standard deviation: √((nΣx² − (Σx)²) / (n(n − 1))), or n² by
/// population, so that only one division is inexact. One value: `?`, or 0
/// by population (§2.3).
fn std_dev(xs: &[Number], population: bool) -> Value {
    if xs.len() == 1 {
        return if population {
            Value::Number(Number::zero())
        } else {
            Value::Error
        };
    }
    number(std_dev_n(xs, population))
}

fn std_dev_n(xs: &[Number], population: bool) -> Option<Number> {
    let n = int(xs.len());
    let sq: Option<Vec<Number>> = xs.iter().map(|x| x.mul(x).ok()).collect();
    let (s1, s2) = (sum(xs)?, sum(&sq?)?);
    let top = n.mul(&s2).ok()?.sub(&s1.mul(&s1).ok()?).ok()?;
    let m = if population {
        n.clone()
    } else {
        n.sub(&Number::from_i64(1)).ok()?
    };
    let var = top.div(&n.mul(&m).ok()?, &Context::default()).ok()?;
    var.sqrt(&Context::default()).ok()
}

/// The value of `s` over `records`, for result `col`. Count counts the
/// non-empty entries, invalid ones included; List keeps them as entered;
/// the other operations take the numeric values only. A running summary
/// gives its plain total or count; a fraction its total (the numerator or
/// base of [`values`]).
fn aggregate<T: Table + ?Sized>(
    table: &T,
    env: &Env,
    s: &Summary,
    records: &[RecordId],
    col: usize,
) -> Value {
    let weight_field = match s.operation {
        Operation::Average if s.variant => s.second.as_deref(),
        _ => None,
    };
    let mut texts = Vec::new();
    let mut xs: Vec<(Number, Option<Number>)> = Vec::new();
    for &r in records {
        let w = weight_field.and_then(|f| num(env, &table.value(r, f)));
        for e in entries(table, s, r, col) {
            if e.is_empty() {
                continue;
            }
            if let Some(x) = num(env, &e) {
                xs.push((x, w.clone()));
            }
            texts.push(e);
        }
    }
    let nums: Vec<Number> = xs.iter().map(|(x, _)| x.clone()).collect();
    let pick = |greater: bool| {
        nums.iter().cloned().reduce(|a, b| {
            if b.compare(&a).is_gt() == greater {
                b
            } else {
                a
            }
        })
    };
    match s.operation {
        Operation::Count => Value::Number(int(texts.len())),
        Operation::List if texts.is_empty() => Value::Empty,
        Operation::List => Value::Text(texts.join("\r")),
        Operation::Total | Operation::Fraction => number(sum(&nums)),
        // Weighted with no weight field: a plain average (§2.3, v1.1).
        Operation::Average if weight_field.is_some() => weighted(&xs),
        Operation::Average => match sum(&nums) {
            Some(t) => div(&t, &int(nums.len())),
            None => Value::Empty,
        },
        Operation::Minimum => number(pick(false)),
        Operation::Maximum => number(pick(true)),
        Operation::StdDev if nums.is_empty() => Value::Empty,
        Operation::StdDev => std_dev(&nums, s.variant),
    }
}

/// The value of `s` over each part of the found set `found` (sorted by
/// `keys`), one `Vec` per part: its plain aggregate, or for a fraction, the
/// part's total over its base (module doc).
fn values<T: Table + ?Sized>(
    table: &T,
    s: &Summary,
    found: &[RecordId],
    keys: &[SortKey],
    parts: &[Range<usize>],
) -> Vec<Vec<Value>> {
    let env = Env::new(table, 0);
    let w = width(table, s);
    // Per result: the base groups and their totals.
    let bases: Vec<Vec<(Range<usize>, Value)>> = if s.operation == Operation::Fraction {
        let gs = if s.variant {
            s.second
                .as_deref()
                .and_then(|b| groups(table, found, keys, b))
                .unwrap_or_default()
        } else {
            std::iter::once(0..found.len()).collect()
        };
        (0..w)
            .map(|c| {
                gs.iter()
                    .map(|g| (g.clone(), aggregate(table, &env, s, &found[g.clone()], c)))
                    .collect()
            })
            .collect()
    } else {
        Vec::new()
    };
    parts
        .iter()
        .map(|p| {
            (0..w)
                .map(|c| {
                    let v = aggregate(table, &env, s, &found[p.clone()], c);
                    let Some(bs) = bases.get(c) else {
                        return v;
                    };
                    // The groups are in order, apart from each other.
                    let base = bs
                        .get(bs.partition_point(|(g, _)| g.end < p.end))
                        .filter(|(g, _)| g.start <= p.start);
                    match (v, base) {
                        (Value::Number(x), Some((_, Value::Number(t)))) => div(&x, t),
                        _ => Value::Empty,
                    }
                })
                .collect()
        })
        .collect()
}

/// The value of `s` over the found set `records`.
pub fn over<T: Table + ?Sized>(table: &T, s: &Summary, records: &[RecordId]) -> Vec<Value> {
    values(
        table,
        s,
        records,
        &[],
        std::slice::from_ref(&(0..records.len())),
    )
    .remove(0)
}

/// The value of `s` over each group of `records` by `by` ([`groups`]):
/// sub-summaries. `None` when `by` is not a sort key.
pub fn sub_summaries<T: Table + ?Sized>(
    table: &T,
    s: &Summary,
    records: &[RecordId],
    keys: &[SortKey],
    by: &str,
) -> Option<Vec<(Range<usize>, Vec<Value>)>> {
    let gs = groups(table, records, keys, by)?;
    let vs = values(table, s, records, keys, &gs);
    Some(gs.into_iter().zip(vs).collect())
}

/// `GetSummary ( s ; by )` on the record at index `at` of the found set:
/// `s` over its group by `by`; empty when `by` is not a sort key.
pub fn summary_by<T: Table + ?Sized>(
    table: &T,
    s: &Summary,
    records: &[RecordId],
    keys: &[SortKey],
    by: &str,
    at: usize,
) -> Vec<Value> {
    groups(table, records, keys, by)
        .and_then(|gs| gs.into_iter().find(|g| g.contains(&at)))
        .map(|g| values(table, s, records, keys, &[g]).remove(0))
        .unwrap_or_else(|| vec![Value::Empty; width(table, s)])
}

/// The value of `s` on each record of the found set `records` (sorted by
/// `keys`, none when unsorted), in order (§2.4):
/// - running Total and Count: from the first record up to this one; before
///   any value, an empty total and a count of 0. With the restart, they
///   start again at each group of the break field, when it is a sort key;
/// - Fraction: the record's value over the found set's total, or over its
///   group's total when subtotaled (empty when the break field is not a
///   sort key). Empty for an empty or invalid value, or a total of 0;
/// - the others: their value over the found set, on every record.
pub fn per_record<T: Table + ?Sized>(
    table: &T,
    s: &Summary,
    records: &[RecordId],
    keys: &[SortKey],
) -> Vec<Vec<Value>> {
    let env = Env::new(table, 0);
    let w = width(table, s);
    let by = |on: bool| {
        s.second
            .as_deref()
            .filter(|_| on)
            .and_then(|b| groups(table, records, keys, b))
    };
    let whole = || std::iter::once(0..records.len()).collect::<Vec<_>>();
    let mut out = vec![Vec::with_capacity(w); records.len()];
    match s.operation {
        Operation::Total | Operation::Count if s.running => {
            for g in by(s.restart).unwrap_or_else(whole) {
                for c in 0..w {
                    let (mut total, mut count) = (None::<Number>, 0);
                    for i in g.clone() {
                        for e in entries(table, s, records[i], c) {
                            if e.is_empty() {
                                continue;
                            }
                            count += 1;
                            if let Some(x) = num(&env, &e) {
                                total = sum([&x].into_iter().chain(total.as_ref()));
                            }
                        }
                        out[i].push(match s.operation {
                            Operation::Count => Value::Number(int(count)),
                            _ => number(total.clone()),
                        });
                    }
                }
            }
        }
        Operation::Fraction => {
            let parts: Vec<_> = (0..records.len()).map(|i| i..i + 1).collect();
            out = values(table, s, records, keys, &parts);
        }
        _ => {
            let v = over(table, s, records);
            out.fill(v);
        }
    }
    for o in &mut out {
        o.resize(w, Value::Empty);
    }
    out
}
