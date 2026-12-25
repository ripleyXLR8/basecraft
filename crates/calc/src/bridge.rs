//! calc's [`Context`] seen as cal01's: cal01 evaluates the formula (its
//! operators, error values, `If`, `Let`, `Evaluate`, …, CAL-04), and this
//! bridge supplies the record, the variables, `Get` and the functions
//! calc evaluates itself ([`crate::functions`]), which cal01 hands back
//! through [`cal01::Context::call_host`].

use crate::ast::Expr;
use crate::error::{EvalError, code};
use crate::eval::{Context, Evaluator};
use crate::functions;
use crate::value::{Container, Locale, LocaleScope, Value, from_cal};
use std::cell::RefCell;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};

pub(crate) struct Bridge<'a> {
    ctx: RefCell<&'a mut dyn Context>,
    loc: Locale,
    /// calc values cal01 only carries as text (a container by reference),
    /// restored when that text comes back.
    // ponytail: matched by text, so an equal text made elsewhere in the
    // same formula comes back as the richer value.
    rich: RefCell<Vec<(String, Value)>>,
    /// The same for JSON: its parsed state by the hash of its text, not
    /// the text, which a loop building a document would keep every time.
    json: RefCell<HashMap<u64, i64>>,
}

fn text_hash(s: &str) -> u64 {
    let mut h = std::hash::DefaultHasher::new();
    s.hash(&mut h);
    h.finish()
}

/// A calc value as cal01's.
pub(crate) fn to_cal01(v: &Value) -> cal01::Value {
    functions::to_cal01(v)
}

impl<'a> Bridge<'a> {
    pub(crate) fn new(ctx: &'a mut dyn Context) -> Self {
        let loc = ctx.locale();
        Bridge {
            ctx: RefCell::new(ctx),
            loc,
            rich: RefCell::new(Vec::new()),
            json: RefCell::default(),
        }
    }

    /// `v` for cal01, remembering what its text loses.
    fn out(&self, v: Value) -> cal01::Value {
        let c = to_cal01(&v);
        match &v {
            Value::Json { text, state } => {
                self.json.borrow_mut().insert(text_hash(text), *state);
            }
            Value::Container(c) if !c.path.is_empty() || !c.remote.is_empty() => {
                self.rich.borrow_mut().push((v.to_text(), v));
            }
            _ => {}
        }
        c
    }

    /// A cal01 value as calc's.
    fn back(&self, v: cal01::Value) -> Value {
        match v {
            cal01::Value::Text(t) => {
                let json = self.json.borrow();
                let known = (!json.is_empty()).then(|| json.get(&text_hash(&t)));
                if let Some(&state) = known.flatten() {
                    return Value::Json { text: t, state };
                }
                let rich = self.rich.borrow();
                match rich.iter().rev().find(|(k, _)| *k == t) {
                    Some((_, v)) => v.clone(),
                    None => Value::Text(t),
                }
            }
            cal01::Value::Number(Some(n)) => Value::Number(n),
            cal01::Value::Number(None) => Value::empty(),
            cal01::Value::Temporal(t) => {
                from_cal(t, self.loc).unwrap_or_else(|e| Value::Text(e.message))
            }
            // A date field's unreadable text (V74) keeps it.
            cal01::Value::Invalid {
                text: Some(text), ..
            } => Value::Shown {
                value: Box::new(Value::text("?")),
                text,
            },
            cal01::Value::Invalid { .. } => Value::text("?"),
            // A field's container passed through keeps its reference or
            // remote text (cal01 carries its text as the name).
            cal01::Value::Container { name, bytes } => {
                let rich = self.rich.borrow();
                let same = |v: &Value| matches!(v, Value::Container(c) if c.data == bytes);
                match rich.iter().rev().find(|(k, v)| *k == name && same(v)) {
                    Some((_, v)) => v.clone(),
                    None => Value::Container(Container {
                        name,
                        data: bytes,
                        ..Default::default()
                    }),
                }
            }
            cal01::Value::Styled(runs) => Value::Styled {
                text: runs.iter().map(|r| r.text.as_str()).collect(),
                runs,
            },
        }
    }
}

/// A cal01 error code as calc reports it.
fn error(c: u32) -> EvalError {
    let c = match c {
        cal01::UNCATCHABLE => code::GENERIC,
        cal01::MISSING_FIELD => code::FIELD_MISSING,
        c => c,
    };
    EvalError::new(c, format!("error {c}"))
}

/// Evaluates `e` (parsed by [`crate::parser::parse_tree`]) on `ctx`: the
/// result and the code `EvaluationError` would give.
pub(crate) fn run(e: &cal01::Expr, ctx: &mut dyn Context) -> Result<(Value, u32), EvalError> {
    let loc = ctx.locale();
    let _scope = LocaleScope::enter(loc);
    let mut b = Bridge::new(ctx);
    let mut out = None;
    grow(&mut || out = Some(cal01::eval(e, loc, &mut b)));
    let out = out.unwrap_or(cal01::Outcome {
        result: Err(cal01::UNCATCHABLE),
        error: 0,
    });
    let v = out.result.map_err(error)?;
    Ok((b.back(v).number_shown(loc), out.error))
}

/// Runs `f` with stack to spare: nested `Evaluate`s (283 levels, CAL-04
/// §2.4) grow it instead of overflowing. Not on wasm, where stacker does
/// not build.
fn grow(f: &mut dyn FnMut()) {
    #[cfg(not(target_arch = "wasm32"))]
    stacker::maybe_grow(256 * 1024, 16 * 1024 * 1024, f);
    #[cfg(target_arch = "wasm32")]
    f();
}

/// Runs one nested `Evaluate`. On wasm there is no stacker, so the
/// nesting is capped: past [`WASM_EVALUATE_DEPTH`] the text is not
/// evaluated, and cal01 gives the error of its own limit (the whole
/// expression `?`, `UNCATCHABLE`) instead of overflowing the stack.
fn nested(f: &mut dyn FnMut()) {
    #[cfg(not(target_arch = "wasm32"))]
    grow(f);
    #[cfg(target_arch = "wasm32")]
    {
        thread_local! {
            static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
        }
        let d = DEPTH.with(std::cell::Cell::get);
        if d >= WASM_EVALUATE_DEPTH {
            return;
        }
        DEPTH.with(|c| c.set(d + 1));
        f();
        DEPTH.with(|c| c.set(d));
    }
}

/// Nested `Evaluate`s allowed in the browser, where FileMaker allows 283
/// (CAL-04 §2.4).
// ponytail: 32, the limit calc's own evaluator ran with on wasm before.
// wasm32-unknown-unknown gets the linker's 1 MiB stack; one nesting level
// is the evaluator's `eval → call → Evaluate → parse → eval` frames, a few
// KiB in a release build, so 32 levels stay far below it (283 might not).
// Raise it if the stack is made larger or the frames measured.
#[cfg(target_arch = "wasm32")]
const WASM_EVALUATE_DEPTH: u32 = 32;

impl cal01::Context for Bridge<'_> {
    fn nested(&self) -> Option<fn(&mut dyn FnMut())> {
        Some(nested)
    }

    fn field(&self, table: Option<&str>, name: &str) -> Result<cal01::Value, u32> {
        self.field_rep(table, name, 1)
    }

    fn field_rep(&self, table: Option<&str>, name: &str, rep: i64) -> Result<cal01::Value, u32> {
        match self.named_field(table, name, rep) {
            // A constant written bare (`True`, `Bold`, `PosixPath`).
            Err(code::FIELD_MISSING) if table.is_none() => crate::eval::constant(name)
                .map(|v| to_cal01(&v))
                .ok_or(code::FIELD_MISSING),
            r => r,
        }
    }

    fn named_field(&self, table: Option<&str>, name: &str, rep: i64) -> Result<cal01::Value, u32> {
        let mut ctx = self.ctx.borrow_mut();
        let r = ctx.field(table, name, rep.max(0) as usize);
        drop(ctx);
        r.map(|v| self.out(v)).map_err(|e| e.code)
    }

    fn denied(&self, table: Option<&str>, name: &str, n: Option<usize>) -> bool {
        self.ctx.borrow_mut().denied(table, name, n)
    }

    fn variable(&self, name: &str, rep: i64) -> cal01::Value {
        let v = self.ctx.borrow_mut().variable(name, rep.max(0) as usize);
        self.out(v)
    }

    fn set_variable(&mut self, name: &str, rep: i64, value: cal01::Value) {
        let v = self.back(value);
        self.ctx
            .get_mut()
            .set_variable(name, rep.max(0) as usize, v);
    }

    /// The host's value (the record, the window, the script, the machine's
    /// clock and folders), else cal01's value outside a script. cal01 gives
    /// it its result type (CAL-31, 33, 35, 36, 38, 39).
    fn get(&self, param: &str) -> cal01::Value {
        let v = functions::get_value(&mut **self.ctx.borrow_mut(), param);
        v.map_or_else(|| cal01::get_default(param), |v| self.out(v))
    }

    /// UUIDNumber is cal01's digits as a number (CAL-39 §2.2; cal01 gives
    /// text).
    fn host_gets(&self, param: &str) -> bool {
        param == "UUIDNumber"
    }

    fn host_get(&self, param: &str) -> Result<cal01::Value, u32> {
        if param != "UUIDNumber" {
            return Ok(self.get(param));
        }
        let mut bits = functions::random_u64;
        let digits = cal01::uuid_number(bits().to_be_bytes(), &cal01::uuid_bytes(&mut bits));
        Ok(cal01::Value::Number(crate::num::parse(&digits)))
    }

    /// `Get ( UUID )` and `Get ( UUIDNumber )`'s bits (REC-06), which the
    /// web build has too.
    fn random(&mut self) -> u64 {
        functions::random_u64()
    }

    fn custom_function(&self, name: &str) -> Option<cal01::CustomFunction> {
        let f = self.ctx.borrow().custom_function(name)?;
        Some(cal01::CustomFunction {
            name: f.name.clone(),
            params: f.params.clone(),
            body: f.formula.clone(),
        })
    }

    fn body_locale(&self) -> Option<&'static cal01::LocaleElements> {
        Some(self.ctx.borrow().formula_locale())
    }

    fn current_year(&self) -> i32 {
        crate::value::current_year()
    }

    fn self_value(&self) -> Option<cal01::Value> {
        let v = self.ctx.borrow_mut().self_value().ok()?;
        Some(self.out(v))
    }

    fn is_related(&self, table: &str) -> bool {
        self.ctx.borrow_mut().is_related(table)
    }

    fn repetitions(&self, table: Option<&str>, name: &str) -> usize {
        self.ctx.borrow_mut().repetitions(table, name)
    }

    fn record_count(&self, table: Option<&str>) -> Result<usize, u32> {
        self.ctx
            .borrow_mut()
            .record_count(table)
            .map_err(|e| e.code)
    }

    fn lookup_next(&self, table: &str, name: &str, higher: bool) -> Result<cal01::Value, u32> {
        let v = self.ctx.borrow_mut().lookup_next(Some(table), name, higher);
        v.map(|v| self.out(v)).map_err(|e| e.code)
    }

    fn record_field(
        &self,
        table: Option<&str>,
        name: &str,
        n: usize,
        rep: i64,
    ) -> Result<cal01::Value, u32> {
        let v = self
            .ctx
            .borrow_mut()
            .nth_record(table, name, rep.max(0) as usize, n);
        v.map(|v| self.out(v)).map_err(|e| e.code)
    }

    fn is_number_field(&self, table: Option<&str>, name: &str) -> bool {
        self.ctx.borrow_mut().is_number_field(table, name)
    }

    fn found_ids(&self) -> Vec<u64> {
        self.ctx.borrow_mut().record_ids(None).unwrap_or_default()
    }

    /// The context occurrence's found set, or a related occurrence's
    /// records (CAL-21 v1.1.2 §2.3).
    fn occurrence_ids(&self, name: &str) -> Option<Vec<u64>> {
        let mut c = self.ctx.borrow_mut();
        let own = c
            .current_occurrence()
            .is_some_and(|o| o.eq_ignore_ascii_case(name));
        if own {
            c.record_ids(None).ok()
        } else if !name.is_empty() && c.is_related(name) {
            c.record_ids(Some(name)).ok()
        } else {
            None
        }
    }

    fn extra_function(&self, name: &str) -> Option<(&'static str, usize, usize)> {
        functions::signature(name)
    }

    fn extra_get(&self, param: &str) -> Option<&'static str> {
        functions::get_parameter(param)
    }

    /// `Evaluate` text is checked as at entry (`Left ( "a" ; 1 ; )` is
    /// 1202). Custom function formulas were accepted when saved.
    fn deferred_checks(&self) -> bool {
        false
    }

    /// Everything but the registry's [`functions::Imp::Native`] ones; those
    /// too with a parameter count out of range, for calc's checks (the
    /// formula was read with [`cal01::Context::deferred_checks`]).
    ///
    /// The value functions calc already ran on cal01 ([`functions::Imp::Cal01`])
    /// are cal01's directly, but the design ones (calc's schema),
    /// UniqueValues and SortValues (the file's language by default).
    fn host_function(&self, name: &str, args: &[cal01::Expr]) -> bool {
        let native = |f: &functions::Func| match f.imp {
            functions::Imp::Native(_) => true,
            functions::Imp::Cal01 => {
                !matches!(name, "UniqueValues" | "SortValues")
                    && !cal01::design::FUNCTIONS.iter().any(|(n, _)| *n == name)
            }
            _ => false,
        };
        match functions::lookup(name) {
            Some(f) if native(f) => args.len() < f.min.max(1) || args.len() > f.max,
            _ => true,
        }
    }

    fn call_host(
        &mut self,
        name: &str,
        args: Vec<cal01::Arg<'_>>,
        prec: &cal02::Context,
    ) -> cal01::Outcome {
        let field = |table: Option<&str>, name: &str, rep| Expr::Field {
            table: table.map(str::to_string),
            name: name.to_string(),
            rep,
        };
        let mut locals = std::collections::HashMap::new();
        let args: Vec<Expr> = args
            .into_iter()
            .map(|a| match a {
                cal01::Arg::Field(table, name) => field(table, name, None),
                cal01::Arg::Repetition(table, name, n) => {
                    let n = Expr::Value(n.map(|v| self.back(v)).map_err(error));
                    field(table, name, Some(Box::new(n)))
                }
                // A bare name calc's aggregates read as one value.
                cal01::Arg::Local(name, Ok(v)) => {
                    locals.insert(name.to_lowercase(), self.back(v));
                    field(None, name, None)
                }
                cal01::Arg::Local(_, r) | cal01::Arg::Value(r) => {
                    Expr::Value(r.map(|v| self.back(v)).map_err(error))
                }
            })
            .collect();
        let args = regroup(name, args);
        let mut ev = Evaluator::new(&mut **self.ctx.get_mut());
        ev.prec = *prec;
        if !locals.is_empty() {
            ev.push_scope(locals);
        }
        let r = functions::call(&mut ev, name, &args);
        let error = ev.sticky.take().map_or(0, |e| e.code);
        drop(ev);
        cal01::Outcome {
            result: r.map(|v| self.out(v)).map_err(|e| e.code),
            error,
        }
    }
}

/// The `[search ; replace]` and `[key ; value ; type]` groups calc's
/// JSONSetElement and Substitute take, from cal01's flat arguments.
fn regroup(name: &str, mut args: Vec<Expr>) -> Vec<Expr> {
    let n = match name {
        "Substitute" if args.len() > 3 => 2,
        "JSONSetElement" if args.len() > 4 => 3,
        "Evaluate" if args.len() > 2 => {
            let triggers = args.split_off(1);
            args.push(Expr::List(triggers));
            return args;
        }
        _ => return args,
    };
    let rest = args.split_off(1);
    args.extend(rest.chunks(n).map(|c| Expr::List(c.to_vec())));
    args
}
