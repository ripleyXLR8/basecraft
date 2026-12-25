//! Stored calculation fields (CAL-03): which calculations keep their
//! result in the record, and their recalculation, by the rules of
//! [`cal01::recalc`] applied to the engine's records through
//! [`cal01::recalc::Slots`].
//!
//! Each table gets a model of its schema (a [`cal01::recalc::Db`] without
//! records): its fields, with the references of each calculation, and one
//! table per other occurrence a calculation names, so that a related
//! reference makes it unstored (§2.2). The model decides what is stored,
//! the dependencies, the order, cycles and repetitions; the engine
//! evaluates and keeps the values (as text, in [`crate::Record::values`],
//! as the file stores them).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use cal01::recalc::{self, Node, Ref, Slots, Why};
use calc::Value;
use fmp12::schema::{DataType, FieldKind};

use crate::{Database, RecordContext, Scope, rep_key, repetitions, split_rep_key, values_print};

/// The recalculation models of a database's tables, built when first
/// needed. A schema change loads a new [`Database`], with none.
#[derive(Default)]
pub struct Recalc(Mutex<HashMap<u32, Arc<Plan>>>);

impl Clone for Recalc {
    fn clone(&self) -> Self {
        Recalc(Mutex::new(self.lock().clone()))
    }
}

impl std::fmt::Debug for Recalc {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Recalc")
    }
}

impl Recalc {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<u32, Arc<Plan>>> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One table's model.
pub(crate) struct Plan {
    /// Table 0: the table's fields, in the engine's order; then one table
    /// per other occurrence its calculations name.
    model: Mutex<recalc::Db>,
    /// Engine field id of each field of table 0.
    ids: Vec<u32>,
    /// The calculations whose result each record keeps.
    stored: HashSet<u32>,
    /// Every stored calculation, in evaluation order (a new record).
    all: Vec<usize>,
    /// Position of each calculation in the evaluation order.
    rank: HashMap<usize, usize>,
    /// The stored calculations depending on a field, by field.
    deps: Mutex<HashMap<usize, Vec<usize>>>,
}

/// [`crate::Record::calc_basis`] of a record read from a file: FileMaker
/// stored its results.
pub const FROM_FILE: u64 = 0;

/// The name of table 0 in a model: no occurrence's.
const OWN: &str = "\u{1}";

impl Plan {
    fn build(db: &Database, table: u32) -> Plan {
        let loc = fmlocale::en_us();
        let mut m = recalc::Db::new(loc);
        m.add_table(OWN);
        let Some(t) = db.table(table) else {
            return Plan::from(m, Vec::new());
        };
        let custom = |n: &str| {
            let f = db.custom_functions.by_name.get(&n.to_lowercase())?;
            Some((f.params.clone(), f.formula.clone()))
        };
        // Related references: occurrence → field names.
        let mut related: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for f in &t.fields {
            let calc = f.calc.as_ref().filter(|_| f.kind == FieldKind::Calculated);
            let calc = calc.map(|src| {
                let refs = calc::parser::references(src, &custom)
                    .into_iter()
                    .map(|(to, name)| {
                        // The calculation's own occurrence is its record.
                        let to = to.filter(|o| {
                            db.to_named(o).is_none_or(|x| {
                                !(x.id == f.context || (f.context == 0 && x.base_table == table))
                            })
                        });
                        if let Some(o) = &to {
                            related.entry(o.clone()).or_default().push(name.clone());
                        }
                        Ref { table: to, name }
                    })
                    .collect();
                recalc::Calc {
                    formula: String::new(),
                    // The engine evaluates the formula itself.
                    expr: cal01::Expr::Lit(cal01::Value::empty()),
                    refs,
                    store: f.def.stored(),
                    skip_empty: f.def.store_options().skip_if_refs_empty(),
                    listed_unstored: false,
                }
            });
            m.tables[0].fields.push(recalc::Field {
                name: f.name.clone(),
                reps: repetitions(f) as usize,
                // ponytail: a summary field is modelled as a global one:
                // a calculation reading it is unstored, as in FileMaker.
                global: f.def.global() || f.kind == FieldKind::Summary,
                calc,
                number: f.data_type == DataType::Number,
            });
        }
        for (o, names) in related {
            let x = m.add_table(&o);
            for name in names {
                m.tables[x].fields.push(recalc::Field {
                    name,
                    reps: 1,
                    global: false,
                    calc: None,
                    number: false,
                });
            }
        }
        Plan::from(m, t.fields.iter().map(|f| f.id).collect())
    }

    fn from(m: recalc::Db, ids: Vec<u32>) -> Plan {
        let held = |n: Node| m.stored(n) && !m.tables[0].fields[n.1].global;
        let stored = (0..ids.len())
            .filter(|&i| held((0, i)))
            .map(|i| ids[i])
            .collect();
        let rank = m
            .order()
            .into_iter()
            .filter(|n| n.0 == 0)
            .enumerate()
            .map(|(r, n)| (n.1, r))
            .collect();
        let every: Vec<Node> = (0..ids.len()).map(|i| (0, i)).collect();
        let all = m.stored_order(0, &every);
        let all = all.into_iter().filter(|&i| held((0, i))).collect();
        Plan {
            model: Mutex::new(m),
            ids,
            stored,
            all,
            rank,
            deps: Mutex::new(HashMap::new()),
        }
    }

    /// The stored calculations depending on any of `fields` (engine ids),
    /// in evaluation order.
    fn order(&self, fields: impl IntoIterator<Item = u32>) -> Vec<usize> {
        let mut cache = self.deps.lock().unwrap_or_else(PoisonError::into_inner);
        let mut out: Vec<usize> = Vec::new();
        for id in fields {
            let Some(i) = self.ids.iter().position(|x| *x == id) else {
                continue;
            };
            let deps = cache.entry(i).or_insert_with(|| {
                let m = self.model.lock().unwrap_or_else(PoisonError::into_inner);
                let order = m.stored_order(0, &m.dependents((0, i)));
                order
                    .into_iter()
                    .filter(|c| self.stored.contains(&self.ids[*c]))
                    .collect()
            });
            out.extend(deps.iter().copied());
        }
        out.sort_by_key(|c| self.rank.get(c).copied().unwrap_or(usize::MAX));
        out.dedup();
        out
    }
}

/// A record of the engine, as the model's rules see it.
struct Rec<'a> {
    db: &'a mut Database,
    ids: &'a [u32],
    table: u32,
    record: usize,
}

impl Rec<'_> {
    fn ctx(&self, to: u32, rep: usize, pending: &[usize]) -> RecordContext<'_, 'static> {
        let scope = Scope::default();
        let mut ctx = RecordContext::new(self.db, self.table, to, Some(self.record), &scope, None);
        ctx.rep = rep as u32;
        ctx.pending = pending.iter().map(|i| self.ids[*i]).collect();
        ctx
    }

    fn field(&self, f: usize) -> Option<&crate::Field> {
        self.db.table(self.table)?.field(self.ids[f])
    }
}

impl Slots for Rec<'_> {
    type Value = Value;

    fn field(&self, r: &Ref, rep: usize, pending: &[usize]) -> Option<Value> {
        use calc::Context;
        self.ctx(0, rep, pending)
            .field(r.table.as_deref(), &r.name, 1)
            .ok()
    }

    fn eval(&self, f: usize, rep: usize, pending: &[usize]) -> Value {
        let Some((src, to)) = self
            .field(f)
            .and_then(|x| Some((x.calc.as_ref()?, x.context)))
        else {
            return Value::empty();
        };
        // CAL-04 §2.5: a failed formula holds `?`.
        calc::evaluate(src, &mut self.ctx(to, rep, pending))
            .map(Value::plain)
            .unwrap_or_else(|_| Value::text("?"))
    }

    fn held(&self, f: usize, rep: usize) -> Value {
        self.db
            .raw_value(self.table, self.record, self.ids[f], rep as u32)
    }

    fn hold(&mut self, f: usize, values: Vec<Value>) {
        let id = self.ids[f];
        for (i, v) in values.iter().enumerate() {
            let text = self.db.store_value(self.table, id, v);
            let key = rep_key(id, i as u32 + 1);
            if let Some(r) = self
                .db
                .tables
                .iter_mut()
                .find(|t| t.id == self.table)
                .and_then(|t| t.records.get_mut(self.record))
            {
                if text.is_empty() {
                    r.values.remove(&key);
                } else {
                    r.values.insert(key, text);
                }
            }
            // CAL-11: a styled result keeps its runs (APP-11 §2.4).
            self.db.store_styles(self.table, self.record, key, v);
        }
    }

    fn is_empty(&self, v: &Value) -> bool {
        v.is_empty()
    }

    fn empty(&self) -> Value {
        Value::empty()
    }
}

impl Database {
    /// The model of `table`, built on first use.
    fn plan(&self, table: u32) -> Arc<Plan> {
        let mut plans = self.recalc.lock();
        plans
            .entry(table)
            .or_insert_with(|| Arc::new(Plan::build(self, table)))
            .clone()
    }

    /// Whether calculation `field` has « Ne pas évaluer si toutes les
    /// rubriques référencées sont vides » (W5 `0020`) and every field it
    /// references is empty in `record`: then it has no value, in every
    /// context (REC-02 v1.3 §2.4, K01–K06; the stored ones are
    /// `cal01::recalc`'s).
    pub(crate) fn refs_all_empty(&self, table: u32, record: usize, field: u32, rep: u32) -> bool {
        use calc::Context;
        let plan = self.plan(table);
        let Some(i) = plan.ids.iter().position(|x| *x == field) else {
            return false;
        };
        // Out of the lock: reading a reference may come back here.
        let refs = {
            let m = plan.model.lock().unwrap_or_else(PoisonError::into_inner);
            match m.tables[0].fields[i].calc.as_ref() {
                Some(c) if c.skip_empty && !c.refs.is_empty() => c.refs.clone(),
                _ => return false,
            }
        };
        // Related references are read from the calculation's own
        // occurrence, as when it is evaluated.
        let to = self
            .table(table)
            .and_then(|t| t.field(field))
            .map_or(0, |f| f.context);
        let scope = Scope::default();
        let mut ctx = RecordContext::new(self, table, to, Some(record), &scope, None);
        ctx.rep = rep;
        refs.iter().all(|r| {
            ctx.field(r.table.as_deref(), &r.name, 1)
                .is_ok_and(|v| v.is_empty())
        })
    }

    /// Whether a record keeps results (`Some`), and whether they are
    /// those of its values (`Some(true)`, see [`crate::Record::calc_basis`]).
    fn kept(&self, table: u32, record: usize) -> Option<bool> {
        let r = self.table(table)?.records.get(record)?;
        let basis = r.calc_basis?;
        Some(basis == FROM_FILE || basis == values_print(&r.values))
    }

    /// Whether record `record` keeps the result of calculation `field`
    /// (read, not evaluated: CAL-03 §2.2).
    pub(crate) fn holds(&self, table: u32, record: usize, field: u32) -> bool {
        self.kept(table, record) == Some(true) && self.is_stored(table, field)
    }

    /// Whether records keep the results of calculation `field`.
    pub(crate) fn is_stored(&self, table: u32, field: u32) -> bool {
        self.plan(table).stored.contains(&field)
    }

    /// Evaluates the stored calculations `order` of a record, which from
    /// now on keeps their results.
    fn run(&mut self, plan: &Plan, table: u32, record: usize, order: &[usize], why: Why) {
        // Never what the account sees: the results are the file's.
        let _file = crate::access::ForFile::enter();
        let basis = |db: &mut Self, b: fn(&crate::Record) -> u64| {
            if let Some(r) = db
                .tables
                .iter_mut()
                .find(|t| t.id == table)
                .and_then(|t| t.records.get_mut(record))
            {
                r.calc_basis = Some(b(r));
            }
        };
        // Meanwhile its results are read as they are (a cycle evaluated
        // on read would not end).
        basis(self, |_| FROM_FILE);
        if !order.is_empty() {
            let m = plan.model.lock().unwrap_or_else(PoisonError::into_inner);
            let mut rec = Rec {
                db: self,
                ids: &plan.ids,
                table,
                record,
            };
            m.recompute_in(0, order, why, &mut rec);
        }
        basis(self, |r| values_print(&r.values));
    }

    /// The value keys `keys` of a record changed: the stored calculations
    /// depending on them are evaluated again, in order (CAL-03 §2.1); all
    /// of them when the record changed otherwise since. A record that
    /// keeps no results (built in code) has nothing to do.
    pub(crate) fn recalc(&mut self, table: u32, record: usize, keys: &[u32]) {
        let Some(current) = self.kept(table, record) else {
            return;
        };
        if keys.is_empty() {
            return;
        }
        let plan = self.plan(table);
        if plan.stored.is_empty() {
            return;
        }
        if !current {
            return self.run(&plan, table, record, &plan.all, Why::Change);
        }
        let order = plan.order(keys.iter().map(|k| split_rep_key(*k).0));
        self.run(&plan, table, record, &order, Why::Change);
    }

    /// The stored calculations of `table` depending on any of `fields`
    /// (field ids): `Get ( ModifiedFields )` lists them with the fields
    /// (CAL-33 v1.2 §2.3).
    pub fn stored_dependents(&self, table: u32, fields: &[u32]) -> Vec<u32> {
        let plan = self.plan(table);
        plan.order(fields.iter().copied())
            .into_iter()
            .map(|i| plan.ids[i])
            .collect()
    }

    /// A new record: every stored calculation evaluated once (§2.1); from
    /// now on the record keeps their results.
    pub(crate) fn settle(&mut self, table: u32, record: usize) {
        let plan = self.plan(table);
        self.run(&plan, table, record, &plan.all, Why::Create);
    }

    /// Calculations `fields` of `table` were defined or changed: they and
    /// the stored calculations depending on them are evaluated in every
    /// record that keeps results (§2.1).
    pub(crate) fn redefine(&mut self, table: u32, fields: &[u32]) {
        if fields.is_empty() {
            return;
        }
        let plan = self.plan(table);
        let order = plan.order(fields.iter().copied());
        let n = self.table(table).map_or(0, |t| t.records.len());
        for record in 0..n {
            match self.kept(table, record) {
                Some(true) => self.run(&plan, table, record, &order, Why::Define),
                Some(false) => self.run(&plan, table, record, &plan.all, Why::Define),
                None => {}
            }
        }
    }
}

/// The keys whose value differs between two states of a record.
pub(crate) fn changed_keys(
    before: &BTreeMap<u32, String>,
    after: &BTreeMap<u32, String>,
) -> Vec<u32> {
    let empty = String::new();
    let mut keys: Vec<u32> = after
        .iter()
        .filter(|(k, v)| before.get(k).unwrap_or(&empty) != *v)
        .map(|(k, _)| *k)
        .collect();
    keys.extend(
        before
            .iter()
            .filter(|(k, v)| !v.is_empty() && !after.contains_key(k))
            .map(|(k, _)| *k),
    );
    keys
}
