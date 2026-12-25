//! Relationship matching through an index, so that following a
//! relationship from many records (a find or sort on a related field, an
//! export, a lookup on import) does not read the whole other table for
//! each of them. The index only proposes records, in record order;
//! [`Database::hop`] then checks each one as it checks a whole table, so
//! the answer is the same.

use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, Mutex, PoisonError};

use calc::Value;
use fmp12::graph::JoinOp;
use fmp12::schema::FieldKind;

use crate::{Database, Table};

/// Per (table, field), its index and the records' stamp
/// ([`crate::Tracked`]) it was built for; no index yet after a first
/// lookup (records written between lookups would have it built each time).
#[derive(Default)]
pub struct JoinIndexes(Mutex<BTreeMap<(u32, u32), Slot>>);
type Slot = (u64, Option<Option<Arc<Index>>>);

impl Clone for JoinIndexes {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl std::fmt::Debug for JoinIndexes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("JoinIndexes")
    }
}

/// The records holding each key of a match field.
#[derive(Default)]
struct Index {
    /// By compared text: every key.
    text: HashMap<String, Vec<usize>>,
    /// By value: keys that are exact numbers.
    number: HashMap<String, Vec<usize>>,
    /// Records with a key of another kind: proposed for any value.
    other: Vec<usize>,
}

/// The keys of a match value: one per line (a multi-key).
pub(crate) fn key_lines(v: &Value) -> Vec<Value> {
    let t = v.to_text();
    if t.contains(['\r', '\n']) {
        t.split(['\r', '\n'])
            .filter(|l| !l.is_empty())
            .map(Value::text)
            .collect()
    } else {
        vec![v.clone()]
    }
}

enum Key {
    Text(String),
    /// Compared text, and value.
    Number(String, String),
    Other,
}

/// How [`calc::eval::compare`] finds `v` equal to another value: by text
/// when either is one, else by number. Numbers known to some decimals
/// only, dates and containers have no key.
fn key(v: &Value) -> Key {
    let v = v.plain_ref();
    let text = || calc::eval::base_key(&v.to_text());
    match v {
        Value::Text(_) | Value::Json { .. } | Value::Styled { .. } => Key::Text(text()),
        Value::Number(n) if n.is_exact() => {
            let d = n.value();
            let exact = if d.is_zero() {
                String::new()
            } else {
                let (digits, exp) = d.digits();
                let sign = if d.is_negative() { "-" } else { "" };
                format!("{sign}{digits}e{exp}")
            };
            Key::Number(text(), exact)
        }
        _ => Key::Other,
    }
}

impl Index {
    fn build(db: &Database, t: &Table, field: u32) -> Index {
        let mut x = Index::default();
        // A record once per key, whatever its lines repeat.
        let put = |l: &mut Vec<usize>, r| {
            if l.last() != Some(&r) {
                l.push(r);
            }
        };
        for r in 0..t.records.len() {
            for line in key_lines(&db.open_value(t.id, r, field, 1, None)) {
                match key(&line) {
                    Key::Text(t) => put(x.text.entry(t).or_default(), r),
                    Key::Number(t, n) => {
                        put(x.text.entry(t).or_default(), r);
                        put(x.number.entry(n).or_default(), r);
                    }
                    Key::Other => put(&mut x.other, r),
                }
            }
        }
        x
    }

    /// Adds the records that may equal `v`; `None` when only reading them
    /// all can tell.
    fn propose(&self, v: &Value, out: &mut Vec<usize>) -> Option<()> {
        for line in key_lines(v) {
            let (text, number) = match key(&line) {
                Key::Text(t) => (t, None),
                Key::Number(t, n) => (t, Some(n)),
                Key::Other => return None,
            };
            out.extend(self.text.get(&text).into_iter().flatten());
            if let Some(n) = number {
                out.extend(self.number.get(&n).into_iter().flatten());
            }
        }
        Some(())
    }
}

impl Database {
    /// The records of `tb` that may match one of `values` (this side's
    /// `=` match values) in `field`, in record order. `None`: read them all.
    pub(crate) fn proposed<'a>(
        &self,
        tb: &Table,
        field: u32,
        values: impl ExactSizeIterator<Item = &'a Value>,
    ) -> Option<Vec<usize>> {
        let index = self.join_index(tb, field, values.len() > 1)?;
        let mut out = index.other.clone();
        for v in values {
            index.propose(v, &mut out)?;
        }
        out.sort_unstable();
        out.dedup();
        Some(out)
    }

    fn join_index(&self, tb: &Table, field: u32, many: bool) -> Option<Arc<Index>> {
        let slots = || self.joins.0.lock().unwrap_or_else(PoisonError::into_inner);
        let (at, stamp) = ((tb.id, field), tb.records.stamp());
        let known = slots().get(&at).filter(|s| s.0 == stamp).cloned();
        match known {
            Some((_, Some(x))) => return x,
            None if !many => {
                slots().insert(at, (stamp, None));
                return None;
            }
            _ => {}
        }
        // A calculation evaluated when read may change with no record
        // changing; only values the records hold are indexed. The lock is
        // not held meanwhile.
        let owner = self.foreign(tb.id).unwrap_or(self);
        let held = tb.field(field).is_some_and(|f| match f.kind {
            FieldKind::Normal => true,
            FieldKind::Calculated => (0..tb.records.len()).all(|r| owner.holds(tb.id, r, field)),
            _ => false,
        });
        let x = held.then(|| Arc::new(Index::build(self, tb, field)));
        slots().insert(at, (stamp, Some(x.clone())));
        x
    }
}

/// Whether a predicate `left op right` holds, as FileMaker matches
/// relationships: an empty value matches nothing, except through ×. A
/// value of several lines is a multi-key: each line is a key (as the
/// field's index has it), and the predicate holds when one line of the
/// left holds with one line of the right (each predicate on its own: the
/// "type-ahead" range `low¶high ≥ x` and `low¶high ≤ x`).
pub(crate) fn joins(op: JoinOp, left: &Value, right: &Value) -> bool {
    if op == JoinOp::Cartesian {
        return true;
    }
    let rights = key_lines(right);
    key_lines(left)
        .iter()
        .any(|l| rights.iter().any(|r| joins_key(op, l, r)))
}

fn joins_key(op: JoinOp, left: &Value, right: &Value) -> bool {
    use JoinOp as J;
    use std::cmp::Ordering as O;
    if left.is_empty() || right.is_empty() {
        return false;
    }
    let c = calc::eval::compare(left, right);
    match op {
        J::Equal => c == O::Equal,
        J::NotEqual => c != O::Equal,
        J::Less => c == O::Less,
        J::LessOrEqual => c != O::Greater,
        J::Greater => c == O::Greater,
        J::GreaterOrEqual => c != O::Less,
        J::Cartesian => true,
        J::Unknown(_) => false,
    }
}
