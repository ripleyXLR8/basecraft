//! Core evaluator (CAL-01 §2.4, CAL-04): lazy `If`/`Case`/`Choose`/`and`/
//! `or`, `Let` and `While` scoping, error values and recorded codes,
//! `Evaluate`, `EvaluationError` and `IsValid`; the CAL-17 logical functions.
//! Numbers, text and booleans delegate to cal02; dates and times to cal15.
//!
//! An error value is an `Err(code)`. It propagates through numbers; the
//! places that read it as text (`?`), as a test (true) or as an index (1)
//! say so. Every code met is recorded, the first one kept (CAL-04 §2.2).

use crate::collate;
use crate::json::{self, Json};
use crate::lex::Cmp;
use crate::misc;
use crate::parse::{BinOp, Expr, Target, UnOp, parse_function, parse_in};
use crate::style;
use crate::text;
use crate::values;
use crate::{Context, MISSING_FIELD, UNCATCHABLE, Value};
use cal02::{ArithOp, CalcError, Context as Precision, Number, decimal_to_text};
use fmcollate::Language;
use fmlocale::LocaleElements;
use std::cmp::Ordering;
use std::collections::HashMap;
use std::rc::Rc;

mod machine;
use machine::Body;

pub(crate) type R = Result<Value, u32>;

pub(crate) fn c02_locale(loc: &LocaleElements) -> cal02::Locale {
    cal02::Locale {
        decimal: loc.decimal_sep,
        // Only cal02's date stand-ins use it; dates come from cal15 here.
        month_first: false,
    }
}

fn code(e: CalcError) -> u32 {
    e.code()
}

/// cal15 numbers → cal02 numbers, through their exact text.
fn n15_to_02(n: cal15::Num) -> Option<Number> {
    cal02::text_to_number(&n.render(fmlocale::en_us()), &cal02::Locale::EN_US)
        .ok()
        .flatten()
}

/// cal02 numbers → cal15 numbers (12 fixed decimals).
// ponytail: E-notation texts (|x| >= 1e9 round, < 1e-9) go through
// cal15's lenient text parse; exact conversion when cal15 needs big values.
fn n02_to_15(n: &Number) -> cal15::Num {
    // Plain digits: from 10^9 the shown text is in E-notation, which the
    // lenient parse reads wrong (`Date ( 1 ; 2 ; 2003 ) + 1000000000`).
    let v = n.visible();
    let (digits, e) = v.digits();
    let sign = if v.is_negative() { "-" } else { "" };
    let s = if e >= 0 && digits.len() as i64 + e <= 30 {
        format!("{sign}{digits}{}", "0".repeat(e as usize))
    } else {
        decimal_to_text(&v, '.')
    };
    cal15::Num::parse_exact(&s, '.')
        .or_else(|| cal15::Num::from_text(&s, fmlocale::en_us()))
        .unwrap_or(cal15::Num::ZERO)
}

impl Value {
    pub(crate) fn to_c02(&self) -> cal02::Value {
        match self {
            Value::Text(t) => cal02::Value::Text(t.clone()),
            Value::Styled(r) => cal02::Value::Text(style::plain(r)),
            Value::Invalid { .. } => cal02::Value::Text("?".into()),
            Value::Container { name, .. } => cal02::Value::Text(name.clone()),
            Value::Number(n) => cal02::Value::Number(n.clone()),
            Value::Temporal(v) => {
                let num = match v {
                    cal15::Value::Date { serial, .. } => cal15::Num::from_int(i128::from(*serial)),
                    cal15::Value::Time { micros, .. } | cal15::Value::Timestamp(micros, _) => {
                        cal15::Num::from_micros(*micros)
                    }
                    _ => cal15::Num::ZERO,
                };
                cal02::Value::Number(n15_to_02(num))
            }
        }
    }

    pub(crate) fn to_c15(&self) -> cal15::Value {
        match self {
            Value::Text(t) => cal15::Value::Text(t.clone()),
            Value::Styled(r) => cal15::Value::Text(style::plain(r)),
            Value::Invalid { .. } => cal15::Value::Text("?".into()),
            Value::Container { name, .. } => cal15::Value::Text(name.clone()),
            Value::Number(None) => cal15::Value::empty(),
            Value::Number(Some(n)) => cal15::Value::Number(n02_to_15(n)),
            Value::Temporal(v) => v.clone(),
        }
    }

    fn from_c15(v: cal15::Value) -> R {
        Ok(match v {
            cal15::Value::Error(c) => return Err(if c == cal15::ERR_UNSPECIFIED { 0 } else { c }),
            cal15::Value::Text(t) => Value::Text(t),
            cal15::Value::Number(n) => Value::Number(n15_to_02(n)),
            v => Value::Temporal(v),
        })
    }

    fn from_c02(v: cal02::Value, loc: &cal02::Locale) -> Value {
        match v {
            cal02::Value::Number(n) => Value::Number(n),
            v => Value::Text(v.to_text(loc)),
        }
    }

    fn is_temporal(&self) -> bool {
        matches!(self, Value::Temporal(_))
    }
}

/// `While` runs at most this many iterations (CAL-04 §2.4), unless
/// `SetRecursion` says otherwise (CAL-17 §2.5).
const MAX_ITERATIONS: i64 = 50_000;
/// Nested `Evaluate` calls allowed (CAL-04 §2.4): the 282 recursions of
/// the §3.2 construction are 283 nested `Evaluate`s.
const MAX_EVALUATE_DEPTH: u32 = 283;

/// What `EvaluationError` reports: the result's code, else the first code
/// met (the order between two codes is unobserved, CAL-04 §4).
pub(crate) fn code_of(r: &R, recorded: Option<u32>) -> u32 {
    match r {
        Err(c) if *c != 0 => *c,
        _ => recorded.unwrap_or(0),
    }
}

/// A failure of the whole expression (CAL-04 §2.4, CAL-17 §2.7).
fn fatal(c: u32) -> bool {
    c == UNCATCHABLE || c == MISSING_FIELD
}

/// `Self` outside a definition (CAL-17 §2.6): its error is the result
/// even through `IsEmpty` and `&`. 🔸 Through `IsValid` and
/// `EvaluationError` too (unobserved).
const NOT_SUPPORTED: u32 = 1225;

/// Stops on the uncatchable failures (and `Self`'s error); any other error
/// value stays a value.
fn catchable(r: R) -> Result<R, u32> {
    match r {
        Err(c) if fatal(c) || c == NOT_SUPPORTED => Err(c),
        r => Ok(r),
    }
}

/// An error value read as text: `?` (CAL-04 §2.2).
fn or_q(r: R) -> Value {
    r.unwrap_or_else(|_| Value::Text("?".into()))
}

fn into_text(v: Value, loc: &'static LocaleElements) -> String {
    match v {
        Value::Text(t) => t,
        v => v.to_text(loc),
    }
}

/// Truncated integer, saturating.
fn to_i64(n: &Number) -> i64 {
    let v = n.visible();
    v.to_i64()
        .unwrap_or(if v.is_negative() { i64::MIN } else { i64::MAX })
}

/// 2^63: from there a sine, cosine or tangent argument is first reduced
/// modulo 2π in decimal (CAL-13 §2.2: `Sin(1E20)` = `,993720817727796`
/// is the sine of 1E20 mod 2·Pi; `Sin(1000)` is not reduced, CAL-02 QC17).
/// 🔸 The threshold lies between 1000 and 1E20.
const REDUCE_FROM: f64 = 9.223_372_036_854_776e18;

/// A double-family argument (CAL-13 §2.1): beyond the double range it is 0
/// (🔸 §2.2: `Atan(-1E400)` = 0); otherwise its stored value rounded to
/// D + 1 decimals. 🔸 D + 1 is the one rounding that gives all of
/// `Sin(Pi/6)`, `Cos(Pi/3)` and `Tan(Pi/4)` = `,…9999`: from the stored
/// S = D + 2 decimals `Sin(Pi/6)` is `,5`.
fn finite(n: Number) -> Number {
    if !n.to_f64().is_finite() {
        return Number::zero();
    }
    let d = i64::from(n.display_decimals()) + 1;
    n.round(d)
}

/// A sine, cosine or tangent argument, reduced modulo 2·Pi from
/// [`REDUCE_FROM`].
fn reduce(n: &Number, p: &Precision) -> Result<Number, CalcError> {
    let n = finite(n.clone());
    if n.to_f64().abs() < REDUCE_FROM {
        return Ok(n);
    }
    Ok(finite(n.modulo(&Number::pi(p).mul(&Number::from_i64(2))?)?))
}

/// `Combination(n; k)` (CAL-12 §2.5), exact: `c ← c·(n−i)/(i+1)`, each
/// step an integer. Error 14 when n or k (stored values) is negative or not
/// an integer, or k > n. 🔸 Error 14 too from 10^405 up, as `Factorial`.
fn combination(n: &Number, k: &Number, p: &Precision) -> Result<Number, u32> {
    let int = |x: &Number| {
        (x.value().is_integer() && !x.value().is_negative())
            .then(|| x.to_i64())
            .flatten()
            .ok_or(14u32)
    };
    let (n, k) = (int(n)?, int(k)?);
    if k > n {
        return Err(14);
    }
    let mut c = Number::from_i64(1);
    for i in 0..k.min(n - k) {
        let q = c
            .mul(&Number::from_i64(n - i))
            .and_then(|x| x.div(&Number::from_i64(i + 1), p))
            .map_err(code)?;
        c = Number::exact(q.value().clone()).map_err(code)?;
        let (digits, e) = c.value().digits();
        if digits.len() as i64 + e > 405 {
            return Err(14);
        }
    }
    Ok(c)
}

pub(crate) struct Eval<'c> {
    pub ctx: &'c mut dyn Context,
    pub loc: &'static LocaleElements,
    lets: Vec<(String, R)>,
    /// Where the running custom function's names start in `lets`: a
    /// function sees its parameters and own Let names only.
    frame: usize,
    /// Nested custom function calls.
    cf_depth: u32,
    /// 🔸 Parameters that received a bare field argument: (frame, name,
    /// field). An aggregate whose lone argument is one reads the field
    /// (CAL-16 v1.2 §2.1).
    field_params: Vec<(usize, String, Expr)>,
    /// Error 102 was met inside a custom function body (CAL-40 §2.4).
    cf_missing: bool,
    /// Custom function calls made by the whole evaluation, `Evaluate`
    /// texts included ([`crate::MAX_CUSTOM_CALLS`]).
    cf_calls: u32,
    /// Parsed custom function formulas, by lower-cased name.
    bodies: HashMap<String, Rc<Body>>,
    /// The first error code met, shown by `EvaluationError` (CAL-04 §2.2).
    pub recorded: Option<u32>,
    /// Nested `Evaluate` calls.
    depth: u32,
    /// The message of the first failed `ExecuteSQL`, which the Data Viewer
    /// shows for the whole expression (CAL-41a §2.7).
    pub sql_message: Option<String>,
    /// The `While` iteration limit (`SetRecursion`).
    max_iterations: i64,
    /// The minimum D, raised inside `SetPrecision` (CAL-02 §2.2).
    prec: Precision,
}

impl<'c> Eval<'c> {
    pub fn new(ctx: &'c mut dyn Context, loc: &'static LocaleElements) -> Self {
        Eval {
            ctx,
            loc,
            lets: Vec::new(),
            frame: 0,
            cf_depth: 0,
            field_params: Vec::new(),
            cf_missing: false,
            cf_calls: 0,
            bodies: HashMap::new(),
            recorded: None,
            depth: 0,
            sql_message: None,
            max_iterations: MAX_ITERATIONS,
            prec: Precision::default(),
        }
    }

    /// [`crate::call`]: `f` on evaluated arguments at precision `prec`;
    /// `NPV` takes its payments then the rate.
    pub(crate) fn call_values(&mut self, f: &str, v: &[Value], prec: Precision) -> R {
        self.prec = prec;
        match (f, v.split_last()) {
            ("NPV", Some((rate, pays))) => self.npv(pays, rate),
            ("NPV", None) => Err(1201),
            _ => match crate::parse::arity_error(f, v.len()) {
                Some(c) => Err(c),
                None => self.function(f, v.iter().cloned().map(Ok).collect()),
            },
        }
    }

    fn uuid(&mut self) -> [u8; 16] {
        crate::uuid_bytes(&mut || self.ctx.random())
    }

    /// A CAL-12 number argument (§2.1): empty stays empty, a text without a
    /// digit is 0.
    fn num_arg(&self, v: &Value) -> Result<Option<Number>, u32> {
        if v.to_c02().is_empty() {
            return Ok(None);
        }
        Ok(Some(self.number(v)?.unwrap_or_else(Number::zero)))
    }

    /// `Random` (CAL-12 §2.7): uniform in [0, 1), 20 significant digits.
    /// 128 random bits `v` give `v / 2^128 = v · 5^128 / 10^128` exactly,
    /// cut to its first 20 significant digits (so it stays below 1).
    fn random(&mut self) -> Number {
        let v = (u128::from(self.ctx.random()) << 64) | u128::from(self.ctx.random());
        let five = (0..128).fold(cal02::Decimal::from_i64(1), |a, _| {
            a.mul(&cal02::Decimal::from_i64(5))
        });
        let (digits, e) = cal02::Decimal::from_digits(false, &v.to_string(), 0)
            .mul(&five)
            .digits();
        let keep = digits.len().min(20);
        let cut = (digits.len() - keep) as i64;
        let r = cal02::Decimal::from_digits(false, &digits[..keep], e - 128 + cut);
        // 🔸 D is its decimals (at least the context's): the text shows them all.
        let decimals = u32::try_from(-r.digits().1).unwrap_or(0);
        let d = decimals.max(self.prec.text_decimals).max(16);
        Number::new_inexact(r, d, d)
    }

    fn l02(&self) -> cal02::Locale {
        c02_locale(self.loc)
    }

    /// A value as a number. A stored `?` (CAL-04 §2.5) is `?` without a
    /// code, or 0 for a temporal field.
    fn number(&self, v: &Value) -> Result<Option<Number>, u32> {
        match v {
            Value::Invalid { temporal: true, .. } => Ok(Some(Number::zero())),
            Value::Invalid { .. } => Err(0),
            v => v.to_c02().to_number(&self.l02()).map_err(code),
        }
    }

    /// A stored `?` as its number; other values as they are.
    fn plain(&self, v: &Value) -> R {
        match v {
            Value::Invalid { .. } => Ok(Value::Number(self.number(v)?)),
            v => Ok(v.clone()),
        }
    }

    /// Boolean conversion (CAL-02 §2.8): the stored value, so `1/10^17`
    /// is true (CAL-02 vectors QA19, QB42).
    pub(crate) fn truth(&self, v: &Value) -> Result<bool, u32> {
        Ok(self.number(v)?.is_some_and(|n| !n.is_zero()))
    }

    /// A test: an error value is true (CAL-04 §2.2).
    fn truth_r(&self, r: R) -> Result<bool, u32> {
        match catchable(r)? {
            Ok(v) => self.truth(&v),
            Err(_) => Ok(true),
        }
    }

    fn test(&mut self, e: &Expr) -> Result<bool, u32> {
        let r = self.eval(e);
        self.truth_r(r)
    }

    /// Truncated integer, empty as 0.
    fn int(&self, v: &Value) -> Result<i64, u32> {
        Ok(self.number(v)?.map_or(0, |n| to_i64(&n)))
    }

    /// A CAL-10a count or position: truncated, an error value or a
    /// non-number as 0.
    fn count(&self, r: &R) -> i64 {
        r.as_ref().ok().and_then(|v| self.int(v).ok()).unwrap_or(0)
    }

    /// Evaluates `e`, recording the code of an error value.
    pub fn eval(&mut self, e: &Expr) -> R {
        let r = self.node(e);
        self.record(&r);
        r
    }

    /// `a op b`, with `a` evaluated; `and` and `or` short-circuit (§2.4).
    fn apply(&mut self, op: BinOp, a: R, b: &Expr) -> R {
        match op {
            BinOp::And => Ok(Value::boolean(self.truth_r(a)? && self.test(b)?)),
            BinOp::Or => Ok(Value::boolean(self.truth_r(a)? || self.test(b)?)),
            _ => {
                let b = self.eval(b);
                self.binary(op, a, b)
            }
        }
    }

    /// Records the code of an error value: the first one met stays.
    fn record(&mut self, r: &R) {
        if let Err(c) = *r
            && c != 0
            && !fatal(c)
        {
            self.recorded.get_or_insert(c);
            self.cf_missing |= c == 102 && self.cf_depth > 0;
        }
    }

    fn node(&mut self, e: &Expr) -> R {
        match e {
            // `Pi` is the literal of the default precision (no written
            // number is inexact); inside `SetPrecision` it has the raised
            // precision (CAL-13 §2.1).
            Expr::Lit(Value::Number(Some(n)))
                if self.prec != Precision::default() && *n == Number::pi(&Precision::default()) =>
            {
                Ok(Value::number(Number::pi(&self.prec)))
            }
            Expr::Lit(v) => Ok(v.clone()),
            // FileMaker 26: 102 through `Evaluate`, empty elsewhere.
            Expr::Field { table, name }
                if self.depth > 0 && self.ctx.denied(table.as_deref(), name, None) =>
            {
                Err(102)
            }
            Expr::Field { table, name } => self.ctx.field(table.as_deref(), name),
            Expr::LetRef(n) => self.lets[self.frame..]
                .iter()
                .rev()
                .find(|(k, _)| k == n)
                .map_or(Err(102), |(_, v)| v.clone()),
            Expr::Var { name, rep } => {
                let r = self.rep(rep)?;
                Ok(self.ctx.variable(name, r))
            }
            Expr::Get(p) if self.ctx.host_gets(p) => self.ctx.host_get(p),
            // REC-06 §2.4–§2.5: a new value on every call.
            Expr::Get("UUID") => Ok(Value::Text(crate::uuid_text(&self.uuid()))),
            Expr::Get("UUIDNumber") => {
                let prefix = self.ctx.random().to_be_bytes();
                Ok(Value::Text(crate::uuid_number(prefix, &self.uuid())))
            }
            // CAL-39 §2.3: the file's locale as LOC-01 writes it; v1.1
            // (O08): `Misc.Active` is true when Use System Formats is off.
            Expr::Get("FileLocaleElements") => {
                let state = self.ctx.get("UseSystemFormatsState");
                let off = !self.truth(&state)?;
                Ok(Value::Text(self.loc.to_json(off)))
            }
            Expr::Get(p) => Ok(crate::get::typed(p, self.ctx.get(p))),
            Expr::Unary(op, x) => {
                let v = self.eval(x);
                self.unary(*op, v)
            }
            // `a & b & c …` is a tree one level deep per operator, on the
            // left: a loop, for a long one would overflow the stack.
            Expr::Binary(op, first, last) => {
                let (mut first, mut chain) = (first, Vec::new());
                while let Expr::Binary(op, a, b) = &**first {
                    chain.push((*op, b));
                    first = a;
                }
                let mut r = self.eval(first);
                for (op, b) in chain.into_iter().rev() {
                    r = self.apply(op, r, b);
                    self.record(&r);
                }
                self.apply(*op, r, last)
            }
            Expr::Call(f, args) => self.call(f, args),
            Expr::Custom { .. } => self.run(e),
            Expr::Let(defs, body) => {
                let mark = self.lets.len();
                let r = self.assign(defs, mark).and_then(|()| self.eval(body));
                self.lets.truncate(mark);
                r
            }
            Expr::While {
                init,
                cond,
                logic,
                result,
            } => {
                let mark = self.lets.len();
                let r = self.while_(mark, init, cond, logic, result);
                self.lets.truncate(mark);
                r
            }
        }
    }

    /// The parsed formula of custom function `name`. 🔸 A function the
    /// file no longer has is error 1208; a formula that no longer parses
    /// gives the parser's code.
    fn body(&mut self, name: &str) -> Result<Rc<Body>, u32> {
        let key = name.to_lowercase();
        if let Some(b) = self.bodies.get(&key) {
            return Ok(b.clone());
        }
        let cf = self.ctx.custom_function(name).ok_or(1208u32)?;
        let loc = self.ctx.body_locale().unwrap_or(self.loc);
        let e = parse_function(&cf.body, &cf.params, loc, &*self.ctx).map_err(|e| e.code)?;
        let b = Rc::new(Body::new(&cf.params, e));
        self.bodies.insert(key, b.clone());
        Ok(b)
    }

    fn rep(&mut self, rep: &Option<Box<Expr>>) -> Result<i64, u32> {
        match rep {
            None => Ok(1),
            Some(e) => {
                let v = self.eval(e)?;
                self.int(&v)
            }
        }
    }

    /// Evaluates definitions in order, each one seen by the next. A name
    /// already bound above `from` is updated (`While` logic, a name defined
    /// twice in `Let`). An error value is bound like any value.
    fn assign(&mut self, defs: &[(Target, Expr)], from: usize) -> Result<(), u32> {
        for (target, e) in defs {
            let v = catchable(self.eval(e))?;
            match target {
                Target::Local(n) => match self.lets[from..].iter().rposition(|(k, _)| k == n) {
                    Some(i) => self.lets[from + i].1 = v,
                    None => self.lets.push((n.clone(), v)),
                },
                Target::Var(n, rep) => {
                    let r = self.rep(rep)?;
                    if let Ok(v) = v {
                        self.ctx.set_variable(n, r, v);
                    }
                }
            }
        }
        Ok(())
    }

    /// `While` (CAL-04 §2.4): more than 50 000 iterations, or an error value
    /// as the condition, fail the whole expression.
    fn while_(
        &mut self,
        mark: usize,
        init: &[(Target, Expr)],
        cond: &Expr,
        logic: &[(Target, Expr)],
        result: &Expr,
    ) -> R {
        self.assign(init, mark)?;
        let mut n = 0;
        while self
            .eval(cond)
            .and_then(|v| self.truth(&v))
            .map_err(|_| UNCATCHABLE)?
        {
            n += 1;
            if n > self.max_iterations {
                return Err(UNCATCHABLE);
            }
            self.assign(logic, mark)?;
        }
        self.eval(result)
    }

    pub(crate) fn unary(&self, op: UnOp, v: R) -> R {
        let zero = Value::number(Number::zero());
        match op {
            // Empty stays empty (FileMaker oracle: `-""` is empty).
            UnOp::Neg | UnOp::Pos if matches!(&v, Ok(x) if x.to_c02().is_empty()) => {
                Ok(Value::Number(None))
            }
            // `-"a"` is 0 (§2.2): one operand, so as `0 - x`.
            UnOp::Neg => self.arith(&zero, BinOp::Sub, &v?),
            UnOp::Pos => self.arith(&zero, BinOp::Add, &v?),
            UnOp::Not => Ok(Value::boolean(!self.truth_r(v)?)),
        }
    }

    fn arith(&self, a: &Value, op: BinOp, b: &Value) -> R {
        let (a, b) = (&self.plain(a)?, &self.plain(b)?);
        if matches!(op, BinOp::Add | BinOp::Sub) && (a.is_temporal() || b.is_temporal()) {
            let op = if op == BinOp::Add {
                cal15::Op::Add
            } else {
                cal15::Op::Sub
            };
            return Value::from_c15(cal15::binary(op, &a.to_c15(), &b.to_c15(), self.loc));
        }
        let op = match op {
            BinOp::Add => ArithOp::Add,
            BinOp::Sub => ArithOp::Sub,
            BinOp::Mul => ArithOp::Mul,
            BinOp::Div => ArithOp::Div,
            _ => ArithOp::Pow,
        };
        let l = self.l02();
        cal02::arithmetic(&a.to_c02(), op, &b.to_c02(), &self.prec, &l)
            .map(|v| Value::from_c02(v, &l))
            .map_err(code)
    }

    fn binary(&self, op: BinOp, a: R, b: R) -> R {
        match op {
            BinOp::Concat => {
                let (a, b) = (catchable(a)?, catchable(b)?);
                let empty = |r: &R| matches!(r, Ok(v) if v.to_text(self.loc).is_empty());
                // An error value with "" stays an error (`1/0 & ""`, CAL-04 §2.2).
                if a.is_err() && empty(&b) {
                    return a;
                }
                if b.is_err() && empty(&a) {
                    return b;
                }
                let (a, b) = (or_q(a), or_q(b));
                // CAL-11 §2.1: each part keeps its runs.
                if matches!(a, Value::Styled(_)) || matches!(b, Value::Styled(_)) {
                    let mut r = style::runs(&a, self.loc);
                    r.extend(style::runs(&b, self.loc));
                    return Ok(style::value(r));
                }
                Ok(Value::Text(text::join(
                    into_text(a, self.loc),
                    &into_text(b, self.loc),
                )))
            }
            BinOp::Xor => Ok(Value::boolean(self.truth_r(a)? != self.truth_r(b)?)),
            BinOp::Cmp(c) => {
                let (a, b) = (catchable(a)?, catchable(b)?);
                // An invalid date or time stays an error (CAL-15 YN28:
                // `Date(25;1;-1) = Date(1;1;1)` is error 500).
                for r in [&a, &b] {
                    if let Err(e @ (500 | 501)) = r {
                        return Err(*e);
                    }
                }
                // Any other error value compares as the text `?` (`1/0 =
                // 1/0` is 1).
                let (a, b) = (or_q(a), or_q(b));
                let ord = if a.is_temporal() || b.is_temporal() {
                    cal15::ordering(&a.to_c15(), &b.to_c15(), self.loc)
                } else {
                    cal02::compare(&a.to_c02(), &b.to_c02(), &self.l02()).map_err(code)?
                };
                Ok(Value::boolean(match c {
                    Cmp::Eq => ord == Ordering::Equal,
                    Cmp::Ne | Cmp::NeAscii => ord != Ordering::Equal,
                    Cmp::Lt => ord == Ordering::Less,
                    Cmp::Gt => ord == Ordering::Greater,
                    Cmp::Le | Cmp::LeAscii => ord != Ordering::Greater,
                    Cmp::Ge | Cmp::GeAscii => ord != Ordering::Less,
                }))
            }
            _ => self.arith(&a?, op, &b?),
        }
    }

    fn call(&mut self, f: &str, args: &[Expr]) -> R {
        if self.ctx.host_function(f, args) {
            return self.host(f, args);
        }
        if let Some(c) = crate::parse::arity_error(f, args.len()) {
            return Err(c);
        }
        match f {
            // Only the chosen branch is evaluated (§2.4).
            "If" => {
                if self.test(&args[0])? {
                    self.eval(&args[1])
                } else {
                    args.get(2).map_or(Ok(Value::empty()), |e| self.eval(e))
                }
            }
            "Case" => {
                let mut i = 0;
                while i + 1 < args.len() {
                    if self.test(&args[i])? {
                        return self.eval(&args[i + 1]);
                    }
                    i += 2;
                }
                args.get(i).map_or(Ok(Value::empty()), |e| self.eval(e))
            }
            // An index error is the result (CAL-04 §2.2, CAL-17 §2.10).
            "Choose" => {
                let v = self.eval(&args[0])?;
                let i = self.int(&v)?;
                match usize::try_from(i).ok().and_then(|i| args.get(i + 1)) {
                    Some(e) => self.eval(e),
                    None => Ok(Value::empty()),
                }
            }
            "Evaluate" => {
                let src = self.eval(&args[0])?.to_text(self.loc);
                for a in &args[1..] {
                    self.eval(a)?; // ponytail: trigger fields are a CAL-03 concern
                }
                if self.depth == MAX_EVALUATE_DEPTH {
                    return Err(UNCATCHABLE);
                }
                // 🔸 A lone bare name refused at entry (CAL-16 v1.2) as 102.
                let e = parse_in(&src, self.loc, &*self.ctx, true)
                    .map_err(|e| if e.code == MISSING_FIELD { 102 } else { e.code })?;
                self.depth += 1;
                let r = match self.ctx.nested() {
                    Some(run) => {
                        let mut r = Err(UNCATCHABLE);
                        run(&mut || r = self.eval(&e));
                        r
                    }
                    None => self.eval(&e),
                };
                self.depth -= 1;
                r
            }
            // Parses without evaluating (CAL-17 §2.2).
            "IsValidExpression" => {
                let src = self.eval(&args[0])?.to_text(self.loc);
                let ok = parse_in(&src, self.loc, &*self.ctx, true).is_ok();
                Ok(Value::boolean(ok))
            }
            "Self" => self.ctx.self_value().ok_or(NOT_SUPPORTED),
            // The limit, truncated, replaces 50 000 for every loop inside
            // (CAL-17 §2.5); 0, negative or empty fail any loop.
            "SetRecursion" => {
                let n = catchable(self.eval(&args[1]))??;
                let n = self.int(&n)?;
                let saved = std::mem::replace(&mut self.max_iterations, n);
                let r = self.eval(&args[0]);
                self.max_iterations = saved;
                r
            }
            "GetField" => {
                let name = self.eval(&args[0])?.to_text(self.loc);
                self.get_field(&name)
            }
            // CAL-41a: `?` with the FQL error's code; `ExecuteSQLe` gives
            // its message (🔸 with the code recorded too).
            "ExecuteSQL" | "ExecuteSQLe" => {
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(self.eval(a)?);
                }
                let text = |v: &Value| v.to_text(self.loc);
                let r = crate::sql::execute(
                    &text(&vals[0]),
                    &text(&vals[1]),
                    &text(&vals[2]),
                    &vals[3..],
                    &*self.ctx,
                    self.loc,
                );
                match r {
                    Ok(s) => Ok(Value::Text(s)),
                    Err(e) => {
                        self.recorded.get_or_insert(e.code);
                        if f == "ExecuteSQLe" {
                            return Ok(Value::Text(e.text()));
                        }
                        self.sql_message.get_or_insert(e.text());
                        Err(e.code)
                    }
                }
            }
            "GetNextSerialValue" => {
                let file = self.eval(&args[0])?.to_text(self.loc);
                let field = self.eval(&args[1])?.to_text(self.loc);
                Ok(self.ctx.next_serial_value(&file, &field))
            }
            "GetNthRecord" => {
                let Expr::Field { table, name } = &args[0] else {
                    return Err(1214);
                };
                let n = self.eval(&args[1])?;
                let n = self.int(&n)?;
                let count = self.ctx.record_count(table.as_deref())?;
                match usize::try_from(n) {
                    Ok(n)
                        if (1..=count).contains(&n)
                            && self.ctx.denied(table.as_deref(), name, Some(n)) =>
                    {
                        Ok(Value::Text("?".into()))
                    }
                    Ok(n) if (1..=count).contains(&n) => {
                        self.ctx.record_field(table.as_deref(), name, n, 1)
                    }
                    _ => Err(14),
                }
            }
            // CAL-17 v1.2 §2.10. 🔸 Only *Total*, *Average* and *Count* were
            // observed (the context computes them). Groups nest in sort-key
            // order: the group of break field B is the found-set records
            // whose values have the current record's text for every sort
            // key up to and including B.
            "GetSummary" => {
                let Expr::Field { table, name } = &args[0] else {
                    return Err(1216);
                };
                let table = table.as_deref();
                if !self.ctx.is_summary(table, name) {
                    return Err(1216);
                }
                let Expr::Field {
                    table: btable,
                    name: bname,
                } = &args[1]
                else {
                    return Ok(Value::empty());
                };
                let btable = btable.as_deref();
                let same = |a: &str, b: &str| a.to_lowercase() == b.to_lowercase();
                if btable.is_some_and(|t| self.ctx.is_related(t)) {
                    return Ok(Value::empty());
                }
                if same(bname, name) {
                    return self.ctx.field(table, name);
                }
                let mut sort = self.ctx.sort_fields();
                let Some(depth) = sort.iter().position(|f| same(f, bname)) else {
                    return Ok(Value::empty());
                };
                sort.truncate(depth + 1);
                let mut cur = Vec::new();
                for f in &sort {
                    cur.push(self.ctx.field(btable, f)?.to_text(self.loc));
                }
                let mut group = Vec::new();
                'records: for n in 1..=self.ctx.record_count(None)? {
                    for (f, c) in sort.iter().zip(&cur) {
                        if self.ctx.record_field(btable, f, n, 1)?.to_text(self.loc) != *c {
                            continue 'records;
                        }
                    }
                    group.push(n);
                }
                self.ctx.summary(table, name, &group)
            }
            // The fallback is always evaluated, its errors recorded (§2.9).
            "Lookup" | "LookupNext" => {
                let Expr::Field {
                    table: Some(table),
                    name,
                } = &args[0]
                else {
                    return Err(106);
                };
                let second = args.get(1).map(|e| self.eval(e));
                if self.ctx.record_count(Some(table))? > 0 {
                    return self.ctx.record_field(Some(table), name, 1, 1);
                }
                match second {
                    // v1.4 §2.12 (LK14): no related record and no fail
                    // expression is the error result `?`, 401.
                    None => Err(401),
                    Some(r) if f == "Lookup" => r,
                    // 🔸 Any text but `Higher` is read as `Lower` (§2.9).
                    Some(r) => {
                        let higher = matches!(&r, Ok(v) if v.to_text(self.loc).eq_ignore_ascii_case("higher"));
                        self.ctx.lookup_next(table, name, higher)
                    }
                }
            }
            // CAL-14 §2.3: each repetition is one payment, discounted by
            // its number of periods. 🔸 An empty repetition is a payment of 0.
            "NPV" => {
                let Expr::Field { table, name } = &args[0] else {
                    return Err(1214);
                };
                let rate = catchable(self.eval(&args[1]))??;
                let t = table.as_deref();
                let mut pays = Vec::new();
                for i in 1..=self.ctx.repetitions(t, name) {
                    pays.push(self.ctx.field_rep(t, name, i as i64)?);
                }
                self.npv(&pays, &rate)
            }
            "Random" => Ok(Value::number(self.random())),
            // CAL-12 §2.6: `expr` is evaluated with the raised precision;
            // a date, time, timestamp or text keeps its value and type.
            "SetPrecision" => {
                let n = catchable(self.eval(&args[1]))??;
                let n = self.int(&n)?;
                let saved = std::mem::replace(&mut self.prec, Precision::set_precision(n));
                let r = self.eval(&args[0]);
                self.prec = saved;
                match self.plain(&r?)? {
                    Value::Number(Some(x)) => Ok(Value::number(x.set_precision(n))),
                    v => Ok(v),
                }
            }
            // Both clear the error they catch (CAL-04 §2.3).
            "EvaluationError" | "IsValid" => {
                let saved = self.recorded.take();
                let missing = std::mem::take(&mut self.cf_missing);
                let r = catchable(self.eval(&args[0]))?;
                let c = code_of(&r, self.recorded);
                // CAL-40 §2.4: a missing field met inside a custom function
                // stays recorded through `IsValid` (the Data Viewer shows
                // `<Rubrique manquante>`), unlike `IsValid ( Evaluate (
                // "nope" ) )` = 0 (CAL-04). 🔸 Observed for `IsValid` only;
                // `EvaluationError` catches it (U05).
                let keep = f == "IsValid" && c == 102 && self.cf_missing;
                self.cf_missing |= missing;
                self.recorded = if keep { saved.or(Some(102)) } else { saved };
                let n = if f == "IsValid" {
                    i64::from(!matches!(
                        r,
                        Err(_) | Ok(Value::Invalid { temporal: true, .. })
                    ))
                } else if c == crate::MINUS_ONE {
                    -1
                } else {
                    i64::from(c)
                };
                Ok(Value::number(Number::from_i64(n)))
            }
            // `field[n]`: repetition n (CAL-03 §2.7); 0 or beyond the
            // field's repetitions is `?` (CAL-16 §2.5). 🔸 Its code (14) is
            // unobserved.
            "GetRepetition" => {
                let Expr::Field { table, name } = &args[0] else {
                    return Ok(Value::empty());
                };
                let n = self.eval(&args[1])?;
                let n = self.int(&n)?;
                let t = table.as_deref();
                if n < 1 || n as u64 > self.ctx.repetitions(t, name) as u64 {
                    return Err(14);
                }
                self.ctx.field_rep(t, name, n)
            }
            // A non-repeating field in every repetition (CAL-16 §2.5).
            "Extend" => match &args[0] {
                Expr::Field { table, name }
                    if self.ctx.repetitions(table.as_deref(), name) == 1 =>
                {
                    self.ctx.field_rep(table.as_deref(), name, 1)
                }
                a => self.eval(a),
            },
            // CAL-21 §2.2: a field reference, or `Evaluate` of one.
            "GetFieldName" | "GetBaseTableName" => {
                let (table, name) = match &args[0] {
                    Expr::Field { table, name } => (table.clone(), name.clone()),
                    Expr::Call("Evaluate", a) => {
                        let src = self.eval(&a[0])?.to_text(self.loc);
                        match parse_in(&src, self.loc, &*self.ctx, true) {
                            Ok(Expr::Field { table, name }) => (table, name),
                            Ok(_) => return Err(0),
                            Err(e) => return Err(e.code),
                        }
                    }
                    // CAL-21 v1.1.2 §2.2, CAL-42b v1.3 §2.7 (V21): a number,
                    // a text or a variable is accepted, and is 102.
                    _ if f == "GetFieldName" => return Err(102),
                    _ => return Err(1214),
                };
                let d = self.ctx.design();
                let names = d.and_then(|d| crate::misc::field_names(d, table.as_deref(), &name));
                Ok(Value::Text(match (f, names, table) {
                    ("GetFieldName", Some((o, fd, _)), _) => format!("{o}::{fd}"),
                    ("GetFieldName", None, Some(t)) => format!("{t}::{name}"),
                    ("GetFieldName", None, None) => name,
                    (_, Some((.., base)), _) => base,
                    _ => String::new(),
                }))
            }
            _ if f == "Last" || crate::parse::AGGREGATES.contains(&f) => self.aggregate(f, args),
            // CAL-20: unknown names give empty, error 0.
            _ if crate::design::is_design(f) => {
                let mut texts = Vec::with_capacity(args.len());
                for a in args {
                    texts.push(self.eval(a)?.to_text(self.loc));
                }
                Ok(Value::Text(crate::design::call(
                    f,
                    &texts,
                    self.ctx.design(),
                )))
            }
            _ => {
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(catchable(self.eval(a))?);
                }
                self.function(f, vals)
            }
        }
    }

    /// Counts a custom function call; true from the
    /// [`crate::MAX_CUSTOM_CALLS`]th of the evaluation.
    pub(crate) fn call_limit_reached(&mut self) -> bool {
        self.cf_calls += 1;
        self.cf_calls >= crate::MAX_CUSTOM_CALLS
    }

    /// A function the host evaluates ([`Context::call_host`]).
    fn host(&mut self, f: &str, args: &[Expr]) -> R {
        use crate::Arg;
        let mut a = Vec::with_capacity(args.len());
        for e in args {
            a.push(match e {
                Expr::Field { table, name } => Arg::Field(table.as_deref(), name),
                Expr::LetRef(n) => Arg::Local(n, catchable(self.eval(e))?),
                Expr::Call("GetRepetition", r) => match r.as_slice() {
                    [Expr::Field { table, name }, n] => {
                        Arg::Repetition(table.as_deref(), name, catchable(self.eval(n))?)
                    }
                    _ => Arg::Value(catchable(self.eval(e))?),
                },
                e => Arg::Value(catchable(self.eval(e))?),
            });
        }
        let prec = self.prec;
        let out = self.ctx.call_host(f, a, &prec);
        if out.error != 0 {
            self.recorded.get_or_insert(out.error);
        }
        out.result
    }

    /// The CAL-16 aggregates and `Last`. A field stands for all its values:
    /// those of every related record (CAL-03 §2.6) for a related
    /// occurrence, else every repetition in the current record; any other
    /// expression for one value. Error values are skipped, their code
    /// recorded (CAL-04 §2.2); `List` shows them as `?`.
    fn aggregate(&mut self, f: &str, args: &[Expr]) -> R {
        // §2.1: a single argument that is not a field is refused (1214),
        // here when the parser left the check to evaluation.
        if let [a] = args
            && !matches!(a, Expr::Field { .. } | Expr::LetRef(_))
            && !matches!(a, Expr::Call("GetRepetition", r) if matches!(r.first(), Some(Expr::Field { .. })))
        {
            return Err(1214);
        }
        // (value, read from a related number field, a constant argument,
        // read from a number field)
        let mut vals: Vec<(R, bool, bool, bool)> = Vec::new();
        let mut related = false;
        for a in args {
            // CAL-16 v1.2 §2.1: a lone parameter is the field it received
            // (102 for any other value); v1.3: a lone `field[n]` is the
            // whole field, its index ignored (K03, M01).
            let bound;
            let a = match a {
                Expr::LetRef(n) if args.len() == 1 => {
                    bound = self
                        .field_params
                        .iter()
                        .rev()
                        .find(|(m, k, _)| *m == self.frame && k == n)
                        .map(|(.., e)| e.clone())
                        .ok_or(102u32)?;
                    &bound
                }
                Expr::Call("GetRepetition", r) if args.len() == 1 => &r[0],
                a => a,
            };
            let Expr::Field { table, name } = a else {
                vals.push((catchable(self.eval(a))?, false, true, false));
                continue;
            };
            let t = table.as_deref();
            let number = self.ctx.is_number_field(t, name);
            if t.is_some_and(|t| self.ctx.is_related(t)) {
                related = true;
                for n in 1..=self.ctx.record_count(t)? {
                    vals.push((
                        catchable(self.ctx.record_field(t, name, n, 1))?,
                        number,
                        false,
                        number,
                    ));
                }
            } else {
                for r in 1..=self.ctx.repetitions(t, name) {
                    vals.push((
                        catchable(self.ctx.field_rep(t, name, r as i64))?,
                        false,
                        false,
                        number,
                    ));
                }
            }
        }
        // No related record (§2.4): Count is 0, the others empty.
        if related && vals.is_empty() {
            return Ok(if f == "Count" {
                Value::number(Number::zero())
            } else {
                Value::empty()
            });
        }
        let present = |v: &Value| !v.to_c02().is_empty();
        // The last related record's value, or the last non-empty one (§2.5).
        if f == "Last" {
            let last = if related {
                vals.pop()
            } else {
                vals.into_iter()
                    .rev()
                    .find(|(r, ..)| !matches!(r, Ok(v) if !present(v)))
            };
            return last.map_or(Ok(Value::empty()), |(r, ..)| r);
        }
        if f == "List" {
            let items: Vec<String> = vals
                .into_iter()
                .map(|(r, ..)| into_text(or_q(r), self.loc))
                .filter(|t| !t.is_empty())
                .collect();
            return Ok(Value::Text(items.join("\r")));
        }
        // The numbers; for Min and Max every present value, with its
        // number, whether it is a text, and whether it is a field's.
        let mut nums = Vec::new();
        let mut items = Vec::new();
        let mut count = 0;
        for (v, number_field, constant, numeric) in vals
            .iter()
            .filter_map(|(r, nf, c, n)| Some((r.as_ref().ok()?, *nf, *c, *n)))
        {
            if !present(v) {
                continue;
            }
            count += 1;
            let text = !numeric && matches!(v, Value::Text(_) | Value::Styled(_));
            // A stored `?` is `?` (CAL-04 §2.5), but counted by Count.
            match self.number(v) {
                Ok(n) => {
                    // 🔸 §2.2 v1.1: Count leaves out a text in a related
                    // number field (`17, 18, 19, abc` → 3; 4 in an earlier
                    // session), not among arguments or repetitions.
                    count -= i64::from(n.is_none() && number_field);
                    nums.extend(n.clone());
                    items.push((v, n, text, numeric && !constant));
                }
                Err(e) if f != "Count" => return Err(e),
                Err(_) => {}
            }
        }
        let sum = |xs: &[Number]| {
            xs.iter()
                .try_fold(Number::zero(), |a, x| a.add(x))
                .map_err(code)
        };
        Ok(match f {
            // Text counted (§2.2).
            "Count" => Value::number(Number::from_i64(count)),
            // Text without a digit as 0, `"1,5"` converted.
            "Sum" => Value::number(sum(&nums)?),
            // A text without a digit is ignored, in every form (§2.2 v1.1).
            "Average" => match nums.len() {
                0 => Value::Number(None),
                n => Value::number(
                    sum(&nums)?
                        .div(&Number::from_i64(n as i64), &self.prec)
                        .map_err(code)?,
                ),
            },
            // v1.6 §2.8 (MM05, MM06): a pass from left to right keeps the
            // larger (smaller) of the current value and the next. Two texts
            // compare as texts (a text field's too), anything else as
            // numbers, where a text without a number is 0 (v1.7, MM07:
            // `Max ( "abc" ; -5 )` = abc, `Min ( "abc" ; 5 )` = abc), the
            // winning text itself returned. A number field's text without
            // a number is left out when numbers are present (§2.2: related
            // `17, 18, 19, abc`; 🔸 repetitions taken alike). The result
            // keeps its type (v1.5, MM02, MM03).
            "Min" | "Max" => {
                let want = if f == "Min" {
                    Ordering::Less
                } else {
                    Ordering::Greater
                };
                let numbers = !nums.is_empty();
                items
                    .into_iter()
                    .filter(|(_, n, _, field)| !(*field && n.is_none() && numbers))
                    .reduce(|a, b| {
                        let o = match (&a, &b) {
                            ((x, _, true, _), (y, _, true, _)) => {
                                cal02::compare_text(&y.to_text(self.loc), &x.to_text(self.loc))
                            }
                            ((_, x, ..), (_, y, ..)) => {
                                let zero = Number::zero();
                                y.as_ref()
                                    .unwrap_or(&zero)
                                    .compare(x.as_ref().unwrap_or(&zero))
                            }
                        };
                        if o == want { b } else { a }
                    })
                    .map_or_else(Value::empty, |w| match w {
                        (Value::Temporal(t), ..) => Value::Temporal(t.clone()),
                        (_, Some(n), false, _) => Value::number(n),
                        (v, ..) => v.clone(),
                    })
            }
            // StDev, StDevP, Variance, VarianceP: numbers only. One value
            // (§2.1 v1.1): StDevP 0, the others `?` (🔸 VarianceP seen
            // once; its code is unobserved, taken as 1/0's).
            _ if nums.len() == 1 && f != "StDevP" => return Err(15),
            _ => {
                let sample = matches!(f, "StDev" | "Variance");
                match self.variance(&nums, sample)? {
                    None => Value::Number(None),
                    Some(v) if f.starts_with("StDev") => {
                        Value::number(v.sqrt(&self.prec).map_err(code)?)
                    }
                    Some(v) => Value::number(v),
                }
            }
        })
    }

    /// `Σ(x − mean)²` over `n − 1` (`sample`) or `n` (CAL-16 §2.3), as
    /// `(nΣx² − (Σx)²) / (n·d)`: exact up to the one division, so the
    /// result has cal02's 16 shown decimals.
    fn variance(&self, xs: &[Number], sample: bool) -> Result<Option<Number>, u32> {
        let n = xs.len() as i64;
        let d = if sample { n - 1 } else { n };
        if n == 0 {
            return Ok(None);
        }
        if d == 0 {
            return Ok(Some(Number::zero()));
        }
        let (mut s, mut q) = (Number::zero(), Number::zero());
        for x in xs {
            s = s.add(x).map_err(code)?;
            q = q.add(&x.mul(x).map_err(code)?).map_err(code)?;
        }
        let num = Number::from_i64(n)
            .mul(&q)
            .and_then(|a| a.sub(&s.mul(&s)?))
            .map_err(code)?;
        let num = if num.value().is_negative() {
            Number::zero()
        } else {
            num
        };
        let r = num.div(&Number::from_i64(n * d), &self.prec);
        Ok(Some(r.map_err(code)?))
    }

    /// `GetField(name)` (CAL-17 §2.7): `Table::Field` or a field of the
    /// context, case-insensitive, spaces around ignored, `[n]` a repetition.
    /// An unknown name fails the whole expression.
    fn get_field(&self, name: &str) -> R {
        let name = name.trim();
        if name.is_empty() {
            return Ok(Value::empty());
        }
        let (name, rep) = match name.strip_suffix(']').and_then(|n| n.rsplit_once('[')) {
            Some((n, r)) => {
                let r = self.number(&Value::Text(r.into())).ok().flatten();
                (n.trim_end(), r.map_or(1, |r| to_i64(&r)))
            }
            None => (name, 1),
        };
        let (table, field) = match name.split_once("::") {
            Some((t, f)) => (Some(t), f),
            None => (None, name),
        };
        if self.ctx.denied(table, field, None) {
            return Ok(Value::Text("?".into()));
        }
        self.ctx
            .named_field(table, field, rep)
            .map_err(|_| MISSING_FIELD)
    }

    /// The fr-FR word rules (CAL-10b §2.5). 🔸 Other locales are taken as
    /// en-US, as for `Proper`.
    fn fr(&self) -> bool {
        self.loc.iso_lang_code == "fr"
    }

    /// A value under `SortValues` / `UniqueValues` type 2 (number), 3 (date
    /// serial), 4 (time) or 5 (timestamp), in the file's locale; `None` when
    /// it does not convert.
    fn typed(&self, v: &str, kind: i64) -> Option<Number> {
        let ctx = cal15::Ctx {
            locale: self.loc,
            current_year: self.ctx.current_year(),
        };
        let int = |x: i128| i64::try_from(x).ok().map(Number::from_i64);
        match kind {
            2 => self.number(&Value::Text(v.into())).ok().flatten(),
            3 => cal15::text::parse_date(v, &ctx).and_then(|(d, _)| int(d.into())),
            4 => cal15::text::parse_time(v, &ctx).and_then(|(t, _)| int(t)),
            _ => cal15::text::parse_timestamp(v, &ctx).and_then(int),
        }
    }

    /// `SortValues` (CAL-10b v1.0.2 §2.3): stable; under types 2–5 the
    /// values that do not convert stay in input order, after the converted
    /// ones ascending and before them descending. 🔸 Ties keep their input
    /// order when descending too.
    fn sort_values(&self, vals: Vec<&str>, kind: i64, lang: Language) -> String {
        let desc = (-5..=-1).contains(&kind);
        let ord = |o: Ordering| if desc { o.reverse() } else { o };
        let t = if (2..=5).contains(&kind.abs()) {
            kind.abs()
        } else {
            1
        };
        let mut idx: Vec<usize> = (0..vals.len()).collect();
        if t == 1 {
            let keys: Vec<_> = vals.iter().map(|v| collate::key(v, lang)).collect();
            idx.sort_by(|&a, &b| ord(keys[a].cmp(&keys[b])));
        } else {
            // Ascending: empties, converted, unconverted; descending:
            // unconverted, converted, empties.
            let (empty, rest): (Vec<usize>, Vec<usize>) =
                idx.into_iter().partition(|&i| vals[i].is_empty());
            // Dates: an integer is not one (v1.0.4 §2.3.1, SC05–SC17).
            let integer = |v: &str| t == 3 && v.bytes().all(|b| b.is_ascii_digit());
            let nums: Vec<Option<Number>> = vals
                .iter()
                .map(|v| self.typed(v, t).filter(|_| !integer(v)))
                .collect();
            let (mut ok, mut bad): (Vec<usize>, Vec<usize>) =
                rest.into_iter().partition(|&i| nums[i].is_some());
            ok.sort_by(|&a, &b| match (&nums[a], &nums[b]) {
                (Some(x), Some(y)) => ord(x.compare(y)),
                _ => Ordering::Equal,
            });
            // Dates descending: the texts that are not numbers, the dates,
            // then the numbers, each in input order.
            let mut numbers = Vec::new();
            if desc && t == 3 {
                let number =
                    |i: &usize| matches!(self.number(&Value::Text(vals[*i].into())), Ok(Some(_)));
                (numbers, bad) = bad.into_iter().partition(number);
            }
            idx = if desc {
                [bad, ok, numbers, empty].concat()
            } else {
                [empty, ok, bad].concat()
            };
        }
        values::join(idx.into_iter().map(|i| vals[i]))
    }

    /// `UniqueValues` (CAL-10b §2.4): the first of each group of equal
    /// values. A negative type acts as the positive one; 🔸 types 3–5
    /// compare their converted values, as type 2.
    // ponytail: quadratic scan; sort the keys if long lists matter.
    fn unique_values(&self, vals: Vec<&str>, kind: i64, lang: Language) -> String {
        let t = kind.abs();
        let nums: Vec<Option<Number>> = vals
            .iter()
            .map(|v| (2..=5).contains(&t).then(|| self.typed(v, t)).flatten())
            .collect();
        let keys: Vec<_> = vals.iter().map(|v| collate::key(v, lang)).collect();
        let eq = |a: usize, b: usize| match (&nums[a], &nums[b]) {
            (Some(x), Some(y)) => x.compare(y) == Ordering::Equal,
            (None, None) => keys[a].same(&keys[b]),
            _ => false,
        };
        let mut kept: Vec<usize> = Vec::new();
        for i in 0..vals.len() {
            if !kept.iter().any(|&k| eq(k, i)) {
                kept.push(i);
            }
        }
        values::join(kept.into_iter().map(|i| vals[i]))
    }

    /// Functions with eagerly evaluated parameters, which may be error values.
    fn function(&mut self, f: &str, v: Vec<R>) -> R {
        // Text parameters read an error value as `?` (CAL-04 §2.2).
        let text = |i: usize| match &v[i] {
            Ok(x) => x.to_text(self.loc),
            Err(_) => "?".to_string(),
        };
        Ok(match f {
            // CAL-10a. A number parameter in error counts as 0
            // (`Left("Bonjour";1/0)` is empty, `Middle("abc";1/0;1)` is `a`).
            // A container's length is its size in bytes (CAL-19 v1.2 §2.8).
            "Length" => Value::number(Number::from_i64(match &v[0] {
                Ok(Value::Container { bytes, .. }) => bytes.len(),
                _ => text::length(&text(0)),
            } as i64)),
            "Upper" => Value::Text(text::upper(&text(0))),
            "Lower" => Value::Text(text::lower(&text(0))),
            // 🔸 the apostrophe joins words in en-US, splits them in fr-FR;
            // other locales unobserved, taken as en-US.
            "Proper" => Value::Text(text::proper(&text(0), self.loc.iso_lang_code != "fr")),
            "Left" => Value::Text(text::left(&text(0), self.count(&v[1])).into()),
            "Right" => Value::Text(text::right(&text(0), self.count(&v[1])).into()),
            "Middle" => {
                Value::Text(text::middle(&text(0), self.count(&v[1]), self.count(&v[2])).into())
            }
            "Exact" => Value::boolean(text(0) == text(1)),
            // CAL-10b. Counts and positions as in CAL-10a.
            "ValueCount" => Value::number(Number::from_i64(values::split(&text(0)).len() as i64)),
            "GetValue" => Value::Text(values::get_value(&text(0), self.count(&v[1])).into()),
            "LeftValues" => Value::Text(values::left_values(&text(0), self.count(&v[1]))),
            "RightValues" => Value::Text(values::right_values(&text(0), self.count(&v[1]))),
            "MiddleValues" => Value::Text(values::middle_values(
                &text(0),
                self.count(&v[1]),
                self.count(&v[2]),
            )),
            "FilterValues" => Value::Text(values::filter_values(&text(0), &text(1))),
            "SortValues" | "UniqueValues" => {
                let kind = v.get(1).map_or(1, |r| self.count(r));
                let name = if v.len() > 2 { text(2) } else { String::new() };
                let Some(lang) = collate::named(&name) else {
                    return Err(0);
                };
                let s = text(0);
                let vals = values::split(&s);
                Value::Text(if f == "SortValues" {
                    self.sort_values(vals, kind, lang)
                } else {
                    self.unique_values(vals, kind, lang)
                })
            }
            // CAL-02 §2.8; an error value is true (CAL-17 §2.3).
            "GetAsBoolean" => Value::boolean(match &v[0] {
                // The invalid number `?` is true too.
                Ok(x) => self.truth(x).unwrap_or(true),
                Err(_) => true,
            }),
            "WordCount" => Value::number(Number::from_i64(
                values::words(&text(0), self.fr()).len() as i64,
            )),
            "LeftWords" => {
                Value::Text(values::left_words(&text(0), self.count(&v[1]), self.fr()).into())
            }
            "RightWords" => {
                Value::Text(values::right_words(&text(0), self.count(&v[1]), self.fr()).into())
            }
            "MiddleWords" => {
                let (st, n) = (self.count(&v[1]), self.count(&v[2]));
                Value::Text(values::middle_words(&text(0), st, n, self.fr()).into())
            }
            "Filter" => Value::Text(values::filter(&text(0), &text(1))),
            "Quote" => Value::Text(values::quote(&text(0))),
            "Position" => {
                let p = text::position(&text(0), &text(1), self.count(&v[2]), self.count(&v[3]));
                Value::number(Number::from_i64(p))
            }
            "PatternCount" => {
                Value::number(Number::from_i64(text::pattern_count(&text(0), &text(1))))
            }
            "Replace" => {
                let (st, n) = (self.count(&v[1]), self.count(&v[2]));
                Value::Text(text::replace(&text(0), st, n, &text(3)))
            }
            // Each pair in turn, on the result of the previous one.
            "Substitute" => {
                let mut t = text(0);
                for i in (1..v.len()).step_by(2) {
                    let s = text(i);
                    if !s.is_empty() {
                        t = t.replace(&s, &text(i + 1));
                    }
                }
                Value::Text(t)
            }
            "Trim" => Value::Text(text::trim(&text(0)).into()),
            "TrimAll" => {
                let (fw, k) = (self.count(&v[1]), self.count(&v[2]));
                Value::Text(text::trim_all(&text(0), fw, k))
            }
            "Char" => {
                let n = v[0]
                    .as_ref()
                    .ok()
                    .and_then(|x| self.number(x).ok().flatten());
                Value::Text(match n.map(|n| n.visible().trunc(0)) {
                    Some(d) if !d.is_zero() && !d.is_negative() => {
                        text::char_of(&text::int_digits(&d))
                    }
                    _ => String::new(),
                })
            }
            "Code" => Value::Number(text::code(&text(0)).and_then(|s| {
                cal02::text_to_number(&s, &cal02::Locale::EN_US)
                    .ok()
                    .flatten()
            })),
            "SerialIncrement" => {
                let inc = v[1]
                    .as_ref()
                    .ok()
                    .and_then(|x| self.number(x).ok().flatten());
                let inc = inc.map_or_else(cal02::Decimal::zero, |n| n.visible().trunc(0));
                Value::Text(text::serial_increment(&text(0), &inc))
            }
            "GetAsURLEncoded" => Value::Text(text::url_encoded(&text(0))),
            // An error value is not empty; its code stays recorded.
            "IsEmpty" => Value::boolean(matches!(&v[0], Ok(x) if x.to_c02().is_empty())),
            // Everything else propagates an error value.
            _ => return self.strict(f, &v.into_iter().collect::<Result<Vec<_>, _>>()?),
        })
    }

    /// A JSON element as FileMaker reads it (CAL-18 §2.4): a 64-bit
    /// integer literal as its number; any other number `%.15g` with `.0`
    /// on an integral value and the file's decimal separator (v1.2:
    /// `1000,0`, `1e+20`); true/false 1/0, null empty, a string with its
    /// line feeds as returns, an object or array as compact JSON.
    /// 🔸 Such a number is returned as text (v1.2 §5: unobserved).
    fn json_value(&self, j: &Json) -> Value {
        match j {
            Json::Int(n) => {
                let n = Number::exact(cal02::Decimal::from_digits(
                    *n < 0,
                    &n.unsigned_abs().to_string(),
                    0,
                ));
                n.map_or_else(|_| Value::empty(), Value::number)
            }
            Json::Real(x) => {
                let dec = self.loc.decimal_sep.to_string();
                Value::Text(json::real15(*x).replace('.', &dec))
            }
            Json::Null => Value::empty(),
            Json::Bool(b) => Value::boolean(*b),
            Json::Str(s) => Value::Text(s.replace('\n', "\r")),
            j => Value::Text(json::compact(j)),
        }
    }

    /// A JSON path argument: a number is an index (v1.2: `JSONGetElement (
    /// "[1,2,3]" ; 1 )` = 2), anything else the text of a path.
    fn json_path(&self, v: &Value) -> Result<Vec<json::Seg>, String> {
        if let Value::Number(Some(_)) = v
            && let Ok(i) = usize::try_from(self.int(v).unwrap_or(-1))
        {
            return Ok(vec![json::Seg::Index(i)]);
        }
        json::path(&v.to_text(self.loc))
    }

    /// A `JSONSetElement` value of type `kind` (CAL-18 §2.2, v1.2 §2.7).
    fn to_json(&self, v: &Value, kind: i64) -> Result<Json, u32> {
        Ok(match kind {
            1 => Json::Str(v.to_text(self.loc)),
            // `"12abc"` is 12, empty is 0.
            2 => {
                let n = self.number(v)?.unwrap_or_else(Number::zero);
                json::number_from_text(&decimal_to_text(&n.visible(), '.'))
            }
            // A non-zero number or exactly `true` (§2.7: `TRUE` is false).
            5 => Json::Bool(v.to_text(self.loc) == "true" || self.truth(v)?),
            6 => Json::Null,
            // Anything but an object is `{}`, but an array `[]`.
            3 => match json::parse_value(&v.to_text(self.loc)) {
                Ok(j @ Json::Obj(_)) => j,
                _ => Json::Obj(Default::default()),
            },
            4 => match json::parse_value(&v.to_text(self.loc)) {
                Ok(j @ Json::Arr(_)) => j,
                _ => Json::Arr(Vec::new()),
            },
            // JSONRaw (0): parsed, or the text as a string when it is not
            // JSON. 🔸 Other types too.
            _ => {
                let t = v.to_text(self.loc);
                json::parse_value(&t).unwrap_or(Json::Str(t))
            }
        })
    }

    /// The CAL-18 JSON functions. An invalid document gives its error text.
    pub(crate) fn json(&self, f: &str, v: &[Value]) -> R {
        let text = |i: usize| v[i].to_text(self.loc);
        let src = text(0);
        // An empty document is `{}` when setting (§2.1).
        let doc = if src.is_empty() && f == "JSONSetElement" {
            Ok(Json::Obj(Default::default()))
        } else {
            json::parse_doc(&src)
        };
        let mut doc = match doc {
            Ok(d) => d,
            Err(e) => return Ok(Value::Text(e)),
        };
        if f == "JSONFormatElements" {
            return Ok(Value::Text(json::formatted(&doc)));
        }
        // v1.5 §2.9 (J43): every value tried as the fourth argument of
        // JSONRemoveValues or the third of JSONUniqueValues gave `?`, −1.
        if (f == "JSONUniqueValues" && v.len() > 2) || (f == "JSONRemoveValues" && v.len() > 3) {
            return Err(crate::MINUS_ONE);
        }
        // v1.8 §2.10 (J57): a path syntax error comes before the values.
        let path = match self.json_path(&v[1]) {
            Ok(p) => p,
            Err(e) => return Ok(Value::Text(e)),
        };
        // An object or array among the values fails only when the path
        // leads to an array (v1.7–v1.8 §2.10, J58–J60).
        let mut values_container = false;
        // CAL-18 v1.4 §2.8, v1.5 §2.9: the values a search looks for, by
        // text without regard to case; an unreadable values text (a bare
        // scalar too) comes before every path outcome (J09, v1.9 J61–J63),
        // and an object there is no values (J44, J64).
        let want: Vec<String> = match f {
            "JSONValueExists" | "JSONValueCount" => vec![
                match &v[2] {
                    Value::Number(Some(n)) => decimal_to_text(&n.visible(), '.'),
                    x => x.to_text(self.loc),
                }
                .to_lowercase(),
            ],
            "JSONAnyValuesExist" | "JSONRemoveValues" => match json::parse_doc(&text(2)) {
                Ok(Json::Arr(a)) => {
                    values_container = a.iter().any(json::is_container);
                    a.iter().map(json::same_key).collect()
                }
                Ok(_) => Vec::new(),
                Err(e) => return Ok(Value::Text(e)),
            },
            _ => Vec::new(),
        };
        let lines = |items: Vec<String>| Value::Text(items.join("\r"));
        // v1.6–v1.7 §2.10 (J45, J47): an object or array element makes the
        // five value searches fail, and neither `Let` nor
        // `EvaluationError` catches it.
        if matches!(
            f,
            "JSONValueExists"
                | "JSONValueCount"
                | "JSONUniqueValues"
                | "JSONAnyValuesExist"
                | "JSONRemoveValues"
        ) && matches!(json::get(&doc, &path), Some(Json::Arr(a))
                if values_container || a.iter().any(json::is_container))
        {
            return Err(crate::UNCATCHABLE);
        }
        Ok(match f {
            // Each (path, value, type) triplet in turn (§2.7).
            "JSONSetElement" => {
                for t in v[1..].chunks(3) {
                    let val = self.to_json(&t[1], self.int(&t[2])?)?;
                    let path = match self.json_path(&t[0]) {
                        Ok(p) => p,
                        Err(e) => return Ok(Value::Text(e)),
                    };
                    if let Err(e) = json::set(&mut doc, &path, val) {
                        return Ok(Value::Text(e.into()));
                    }
                }
                Value::Text(json::compact(&doc))
            }
            "JSONDeleteElement" => {
                json::delete(&mut doc, &path);
                Value::Text(json::compact(&doc))
            }
            "JSONGetElement" => {
                json::get(&doc, &path).map_or_else(Value::empty, |j| self.json_value(j))
            }
            "JSONGetElementType" => match json::get(&doc, &path) {
                None => Value::Text(json::BAD_PATH.into()),
                Some(j) => Value::number(Number::from_i64(match j {
                    Json::Str(_) => 1,
                    Json::Int(_) | Json::Real(_) => 2,
                    Json::Obj(_) => 3,
                    Json::Arr(_) => 4,
                    Json::Bool(_) => 5,
                    Json::Null => 6,
                })),
            },
            // 1 when the array at the path holds one of the values; a path
            // to anything else is 0.
            "JSONValueExists" | "JSONAnyValuesExist" => Value::boolean(matches!(
                json::get(&doc, &path),
                Some(Json::Arr(a)) if a.iter().any(|j| want.contains(&json::same_key(j)))
            )),
            // v1.5 §2.9 (J41): how many elements of the array at the path
            // equal the value; a path to anything else is 0.
            "JSONValueCount" => Value::number(Number::from_i64(match json::get(&doc, &path) {
                Some(Json::Arr(a)) => a
                    .iter()
                    .filter(|j| want.contains(&json::same_key(j)))
                    .count() as i64,
                _ => 0,
            })),
            // The distinct values of the array at the path, first
            // occurrences (and spellings, v1.5) in order (`"1"` equals `1`,
            // `1.0` does not); a path to anything else is empty.
            "JSONUniqueValues" => match json::get(&doc, &path) {
                Some(Json::Arr(a)) => {
                    let mut seen = Vec::new();
                    let kept: Vec<&Json> = a
                        .iter()
                        .filter(|j| {
                            let k = json::same_key(j);
                            let new = !seen.contains(&k);
                            seen.push(k);
                            new
                        })
                        .collect();
                    Value::Text(json::element_array(&kept))
                }
                _ => Value::empty(),
            },
            // v1.5 §2.9 (J42): the array at the path (not the document)
            // without the values. v1.6 §2.10 (J46): an object unchanged, a
            // single value as itself (a null empty), nothing empty.
            "JSONRemoveValues" => match json::get(&doc, &path) {
                Some(Json::Arr(a)) => Value::Text(json::element_array(
                    &a.iter()
                        .filter(|j| !want.contains(&json::same_key(j)))
                        .collect::<Vec<_>>(),
                )),
                Some(Json::Str(s)) => Value::Text(s.clone()),
                Some(Json::Null) | None => Value::empty(),
                Some(j) => Value::Text(json::compact(j)),
            },
            "JSONListKeys" => match json::get(&doc, &path) {
                Some(Json::Obj(m)) => lines(json::entries(m).iter().map(|e| e.0.clone()).collect()),
                Some(Json::Arr(a)) => lines((0..a.len()).map(|i| i.to_string()).collect()),
                _ => Value::empty(),
            },
            // "JSONListValues"
            _ => {
                let items: Vec<&Json> = match json::get(&doc, &path) {
                    Some(Json::Obj(m)) => json::entries(m).into_iter().map(|e| e.1).collect(),
                    Some(Json::Arr(a)) => a.iter().collect(),
                    _ => Vec::new(),
                };
                // v1.2: a null is left out, with no empty line.
                lines(
                    items
                        .iter()
                        .filter(|j| ***j != Json::Null)
                        .map(|j| self.json_value(j).to_text(self.loc))
                        .collect(),
                )
            }
        })
    }

    /// A finance result computed at a raised precision, stored as an
    /// operation result of the current one (CAL-14 §2.1: the exact decimal
    /// value, rounded to D + 2 decimals).
    fn money(&self, n: Number) -> Number {
        if n.is_exact() {
            return n;
        }
        let d = self.prec.text_decimals.max(16);
        Number::new_inexact(n.value().clone(), d, d + 2)
    }

    /// The working precision of the finance functions.
    fn wide(&self) -> Precision {
        Precision::set_precision(i64::from(self.prec.text_decimals) + 24)
    }

    /// `FV`, `PV`, `PMT` (CAL-14 §2.3). Any empty argument: empty.
    fn finance(&self, f: &str, v: &[Value]) -> R {
        let mut a = Vec::with_capacity(3);
        for x in v {
            match self.num_arg(x)? {
                Some(n) => a.push(n),
                None => return Ok(Value::Number(None)),
            }
        }
        let (pay, rate, n) = (&a[0], &a[1], &a[2]);
        let w = &self.wide();
        let one = Number::from_i64(1);
        let base = one.add(rate).map_err(code)?;
        let r = match (f, rate.is_zero()) {
            ("FV" | "PV", true) => pay.mul(n),
            ("PMT", true) => pay.div(n, w),
            ("FV", _) => base
                .pow(n, w)
                .and_then(|x| x.sub(&one))
                .and_then(|x| pay.mul(&x))
                .and_then(|x| x.div(rate, w)),
            ("PV", _) => base
                .pow(&n.neg(), w)
                .and_then(|x| one.sub(&x))
                .and_then(|x| pay.mul(&x))
                .and_then(|x| x.div(rate, w)),
            _ => base
                .pow(&n.neg(), w)
                .and_then(|x| one.sub(&x))
                .and_then(|x| pay.mul(rate)?.div(&x, w)),
        };
        Ok(Value::number(self.money(r.map_err(code)?)))
    }

    /// `NPV`: Σ payment_i / (1 + rate)^i, i from 1 (CAL-14 §2.3).
    fn npv(&self, pays: &[Value], rate: &Value) -> R {
        let Some(rate) = self.num_arg(rate)? else {
            return Ok(Value::Number(None));
        };
        let w = &self.wide();
        let base = Number::from_i64(1).add(&rate).map_err(code)?;
        let mut sum = Number::zero();
        for (i, pay) in pays.iter().enumerate() {
            let Some(pay) = self.num_arg(pay)? else {
                continue;
            };
            let k = Number::from_i64(i as i64 + 1);
            let term = base.pow(&k, w).and_then(|d| pay.div(&d, w));
            sum = sum.add(&term.map_err(code)?).map_err(code)?;
        }
        Ok(Value::number(self.money(sum)))
    }

    /// Functions whose parameters are plain values.
    /// CAL-23: the Japanese functions.
    fn japanese(&mut self, f: &str, v: &[Value]) -> R {
        use crate::japanese as j;
        let text = |i: usize| v[i].to_text(self.loc);
        let date = || {
            let ctx = cal15::Ctx {
                locale: self.loc,
                current_year: self.ctx.current_year(),
            };
            cal15::as_date(&self.plain(&v[0])?.to_c15(), &ctx)
        };
        Ok(Value::Text(match f {
            "DayNameJ" => date()?.map(j::day_name_j).unwrap_or_default(),
            "MonthNameJ" => date()?.map(j::month_name_j).unwrap_or_default(),
            "YearName" => match date()? {
                Some(s) => j::year_name(s, self.int(&v[1])?),
                None => String::new(),
            },
            "Hiragana" => j::hiragana(&text(0)),
            "Katakana" => j::katakana(&text(0)),
            "KanaHankaku" => j::kana_hankaku(&text(0)),
            "KanaZenkaku" => j::kana_zenkaku(&text(0)),
            "RomanHankaku" => j::roman_hankaku(&text(0)),
            "RomanZenkaku" => j::roman_zenkaku(&text(0)),
            "KanjiNumeral" => j::kanji_numeral(&text(0)),
            // §2.3: empty gives empty, a text without a digit is returned
            // unchanged.
            "NumToJText" => match self.number(&v[0])? {
                Some(n) if !matches!(&v[0], Value::Text(t) if !t.chars().any(|c| c.is_ascii_digit())) =>
                {
                    let x = n.visible();
                    let (ds, e) = x.digits();
                    let (int, frac) = if x.is_zero() {
                        ("0".to_string(), String::new())
                    } else if e >= 0 {
                        (format!("{ds}{}", "0".repeat(e as usize)), String::new())
                    } else {
                        let point = ds.len() as i64 + e;
                        if point > 0 {
                            let (a, b) = ds.split_at(point as usize);
                            (a.to_string(), b.to_string())
                        } else {
                            (
                                "0".to_string(),
                                format!("{}{ds}", "0".repeat((-point) as usize)),
                            )
                        }
                    };
                    j::num_to_jtext(
                        x.is_negative(),
                        &int,
                        &frac,
                        self.int(&v[1])?,
                        self.int(&v[2])?,
                    )
                }
                _ => text(0),
            },
            // 🔸 §2.4: no IME reading is ever recorded.
            _ => String::new(),
        }))
    }

    fn strict(&mut self, f: &str, v: &[Value]) -> R {
        let p = &self.prec;
        // CAL-12 §2.1: empty gives empty, a text without a digit is 0.
        let unary = |g: &dyn Fn(Number) -> Result<Number, CalcError>| -> R {
            Ok(Value::Number(
                self.num_arg(&v[0])?.map(g).transpose().map_err(code)?,
            ))
        };
        // A precision (CAL-12 §2.2): truncated, empty or text as 0.
        let places = |i: usize| self.int(&v[i]).map(|n| n.clamp(-100_000, 100_000));
        let zero_if_empty = |x: &Value| self.number(x).map(|n| n.unwrap_or_else(Number::zero));
        // Two numbers, empty as 0; empty when both are.
        let two = |g: &dyn Fn(&Number, &Number) -> Result<Number, CalcError>| -> R {
            let (x, y) = (self.number(&v[0])?, self.number(&v[1])?);
            if x.is_none() && y.is_none() {
                return Ok(Value::Number(None));
            }
            let z = Number::zero;
            let r = g(&x.unwrap_or_else(z), &y.unwrap_or_else(z)).map_err(code)?;
            Ok(Value::number(r))
        };
        match f {
            // CAL-12 §2.1: a time or timestamp stays one; a date is a number.
            "Abs" => match &v[0] {
                Value::Temporal(t @ (cal15::Value::Time { .. } | cal15::Value::Timestamp(..))) => {
                    let mut t = t.clone();
                    if let cal15::Value::Time { micros, .. } | cal15::Value::Timestamp(micros, _) =
                        &mut t
                    {
                        *micros = micros.abs();
                    }
                    Ok(Value::Temporal(t))
                }
                _ => unary(&|n| Ok(n.abs())),
            },
            // The stored value is tested (CAL-12 §2.3).
            "Sign" => unary(&|n| {
                let s = match (n.is_zero(), n.value().is_negative()) {
                    (true, _) => 0,
                    (_, true) => -1,
                    _ => 1,
                };
                Ok(Number::from_i64(s))
            }),
            "Int" => unary(&|n| Ok(n.int())),
            "Floor" => unary(&|n| Ok(n.floor())),
            "Ceiling" => unary(&|n| Ok(n.ceiling())),
            "Round" => {
                let d = places(1)?;
                unary(&|n| Ok(n.round(d)))
            }
            "Truncate" => {
                let d = places(1)?;
                unary(&|n| Ok(n.truncate(d)))
            }
            "GetAsText" => Ok(Value::Text(v[0].to_text(self.loc))),
            // The invalid number read from text is a valid `?` (CAL-17 §2.3).
            "GetAsNumber" => match self.number(&v[0]) {
                Err(0) if matches!(v[0], Value::Text(_)) => Ok(Value::Invalid {
                    temporal: false,
                    text: None,
                }),
                n => Ok(Value::Number(n?)),
            },
            "Sqrt" => unary(&|n| n.sqrt(p)),
            "Exp" => unary(&|n| n.exp(p)),
            "Ln" => unary(&|n| n.ln(p)),
            "Log" => unary(&|n| n.log10(p)),
            "Lg" => unary(&|n| n.log2(p)),
            // CAL-13 §2.1: binary doubles, shown at 16 decimals.
            "Sin" => unary(&|n| reduce(&n, p)?.sin(p)),
            "Cos" => unary(&|n| reduce(&n, p)?.cos(p)),
            "Tan" => unary(&|n| reduce(&n, p)?.tan(p)),
            "Asin" => unary(&|n| finite(n).asin(p)),
            "Acos" => unary(&|n| finite(n).acos(p)),
            "Atan" => unary(&|n| finite(n).atan(p)),
            "Degrees" => unary(&|n| n.mul(&Number::from_i64(180))?.div(&Number::pi(p), p)),
            "Radians" => unary(&|n| n.mul(&Number::pi(p))?.div(&Number::from_i64(180), p)),
            "FV" | "PV" | "PMT" => self.finance(f, v),
            // CAL-11 §2.2: no clamping nor rounding.
            "RGB" => {
                let c = |i: usize, k: i64| {
                    zero_if_empty(&v[i])?
                        .mul(&Number::from_i64(k))
                        .map_err(code)
                };
                let (r, g, b) = (c(0, 65536)?, c(1, 256)?, c(2, 1)?);
                let n = r.add(&g).and_then(|x| x.add(&b)).map_err(code)?;
                Ok(Value::number(n))
            }
            "TextColor" => {
                let c = style::color(self.int(&v[1])?);
                Ok(style::map(&v[0], self.loc, |f| f.color = Some(c)))
            }
            "TextFont" => {
                let font = v[1].to_text(self.loc);
                Ok(style::map(&v[0], self.loc, |f| {
                    if !font.is_empty() {
                        f.font = Some(font.clone());
                    }
                }))
            }
            // 🔸 Negative sizes are ignored as 0 is.
            "TextSize" => {
                let z = self.int(&v[1])?;
                Ok(style::map(&v[0], self.loc, |f| {
                    if z > 0 {
                        f.size = Some(z);
                    }
                }))
            }
            "TextStyleAdd" => {
                let b = self.int(&v[1])?;
                Ok(style::map(&v[0], self.loc, |f| style::add_styles(f, b)))
            }
            "TextStyleRemove" => {
                let b = self.int(&v[1])?;
                Ok(style::map(&v[0], self.loc, |f| style::remove_styles(f, b)))
            }
            // With a second argument, only the runs with that value lose it.
            "TextColorRemove" => {
                let only = v
                    .get(1)
                    .map(|c| self.int(c).map(style::color))
                    .transpose()?;
                Ok(style::map(&v[0], self.loc, |f| {
                    if only.is_none() || f.color == only {
                        f.color = None;
                    }
                }))
            }
            "TextFontRemove" => {
                let only = v.get(1).map(|x| x.to_text(self.loc));
                Ok(style::map(&v[0], self.loc, |f| {
                    let hit = match (&only, &f.font) {
                        (Some(o), Some(font)) => o.eq_ignore_ascii_case(font),
                        (Some(_), None) => false,
                        (None, _) => true,
                    };
                    if hit {
                        f.font = None;
                    }
                }))
            }
            "TextSizeRemove" => {
                let only = v.get(1).map(|x| self.int(x)).transpose()?;
                Ok(style::map(&v[0], self.loc, |f| {
                    if only.is_none() || f.size == only {
                        f.size = None;
                    }
                }))
            }
            "TextFormatRemove" => Ok(Value::Text(v[0].to_text(self.loc))),
            "GetAsCSS" => Ok(Value::Text(style::get_as_css(&style::runs(
                &v[0], self.loc,
            )))),
            "GetAsSVG" => Ok(Value::Text(style::get_as_svg(&style::runs(
                &v[0], self.loc,
            )))),
            // `Factorial("")` = 1 (CAL-02 §2.2): empty counts as 0.
            "Factorial" => {
                let n = zero_if_empty(&v[0])?;
                let r = match v.get(1) {
                    None => n.factorial(),
                    Some(k) => n.factorial_k(&zero_if_empty(k)?),
                };
                Ok(Value::number(r.map_err(code)?))
            }
            "Combination" => match (self.num_arg(&v[0])?, self.num_arg(&v[1])?) {
                (Some(n), Some(k)) => Ok(Value::number(combination(&n, &k, p)?)),
                _ => Ok(Value::Number(None)),
            },
            // An empty divisor is not 0: it fails like `Div ( x ; 0 )`
            // (CAL-02 v1.6 §2.11, MI01).
            "Mod" if self.number(&v[1])?.is_none() => Err(code(CalcError::DivisionByZero)),
            "Mod" => two(&Number::modulo),
            "Div" => two(&|a, b| a.div_int(b, p)),
            _ if f.starts_with("JSON") => self.json(f, v),
            _ if crate::container::is_container_fn(f) => {
                match crate::container::call(f, v, &|x| x.to_text(self.loc), &|x| self.int(x)) {
                    // CAL-19 v1.1 §2.7: a failed TextEncode is the text `?`,
                    // its code still reported.
                    Err(c) if f == "TextEncode" && c != 0 => {
                        self.recorded.get_or_insert(c);
                        Ok(Value::Text("?".into()))
                    }
                    r => r,
                }
            }
            _ if crate::japanese::is_japanese(f) => self.japanese(f, v),
            _ if crate::mobile::is_mobile(f) => {
                crate::mobile::call(f, &v[0].to_text(self.loc)).map(Value::Text)
            }
            "ConvertToFileMakerPath" | "ConvertFromFileMakerPath" => {
                let (path, kind) = (v[0].to_text(self.loc), self.int(&v[1])?);
                let w = self.ctx.windows();
                let r = if f == "ConvertToFileMakerPath" {
                    misc::to_filemaker_path(&path, kind, w).ok_or(0)
                } else {
                    misc::from_filemaker_path(&path, kind, w)
                };
                r.map(Value::Text)
            }
            // CAL-21 v1.1.2 §2.3 (R01): the second argument names a table
            // occurrence; anything else fails with 10 (CAL-01 v1.4 §2.8,
            // SY03). `ROWMODID` (33) fails with 1708.
            "GetRecordIDsFromFoundSet" => {
                let ids = match v.get(1) {
                    None => self.ctx.found_ids(),
                    Some(Value::Number(_)) => return Err(10),
                    Some(t) => self.ctx.occurrence_ids(&t.to_text(self.loc)).ok_or(10u32)?,
                };
                match self.int(&v[0])? {
                    33 => Err(1708),
                    k => misc::record_ids(&ids, k).map(Value::Text).ok_or(0),
                }
            }
            "GetLayoutObjectAttribute" => Ok(Value::Text(misc::layout_object_attribute(
                &mut *self.ctx,
                &v[0].to_text(self.loc),
                &v[1].to_text(self.loc),
                self.loc,
            ))),
            "GetLayoutObjectOwnerInfo"
            | "GetAddonInfo"
            | "ListPersistentDataIDs"
            | "GetPersistentData"
            | "LayoutObjectUUID" => {
                let arg = v.first().map(|x| x.to_text(self.loc)).unwrap_or_default();
                misc::not_found(f, &arg)
            }
            _ => {
                let args = v
                    .iter()
                    .map(|x| self.plain(x).map(|x| x.to_c15()))
                    .collect::<Result<Vec<_>, _>>()?;
                let ctx = cal15::Ctx {
                    locale: self.loc,
                    current_year: self.ctx.current_year(),
                };
                Value::from_c15(cal15::call(f, &args, &ctx))
            }
        }
    }
}
