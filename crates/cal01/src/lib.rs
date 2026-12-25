//! CAL-01: formula syntax, parsing and a core evaluator.
//!
//! Clean-room implementation of specification CAL-01 v1.0.
//!
//! Two kinds of failure (§2.5):
//! - [`SyntaxError`]: found by [`parse`], with its code and the highlighted
//!   span. At entry the code is [`SyntaxError::entry_code`] and the alert
//!   text [`SyntaxError::message`]; through `Evaluate` it is
//!   [`SyntaxError::code`].
//! - evaluation errors: the `Err(code)` of [`Outcome::result`] and the
//!   code of [`Outcome::error`] (`EvaluationError`), such as 15 for `1/0`.
//!
//! CAL-04: an error value propagates through numbers, reads as `?` in text
//! and as true in a test, and its code stays recorded once met. The
//! failures no expression can catch (§2.4) carry [`UNCATCHABLE`].
//!
//! SCH-07 custom functions: [`Context::custom_function`] resolves a name
//! (without case) to a [`CustomFunction`]; calls may recurse, up to
//! [`MAX_CUSTOM_CALLS`] calls in one evaluation.

mod collate;
pub mod container;
pub mod design;
mod digest;
pub mod display;
mod eval;
mod get;
pub mod japanese;
mod json;
pub mod lex;
pub mod misc;
pub mod mobile;
mod parse;
pub mod recalc;
pub mod sql;
mod style;
mod text;
mod uuid;
mod values;

pub use design::Design;
pub use digest::digest;
pub use fmlocale::LocaleElements;
pub use get::{
    GUEST_ACCOUNT_NAME, account_type, extended_privileges_get, get_default,
    password_days_remaining, persistent_id, persistent_id_of_uuid, privilege_set_get_name,
};
pub use lex::Cmp;
pub use parse::{BinOp, Expr, Target, UnOp, json_constant, parse, parse_function};
pub use sql::{SqlError, SqlTable};
pub use style::{Format, Run};
pub use text::serial_increment;
pub use uuid::{uuid_bytes, uuid_number, uuid_text};
pub use values::words;

use std::collections::HashMap;
use std::ops::Range;

/// A calculation value. Numbers and text are cal02's, dates, times and
/// timestamps cal15's (`Temporal` only holds those three variants).
#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Text(String),
    /// CAL-11 styled text: runs of characters with their format, at least
    /// one formatted. Read as a value, it is its characters.
    Styled(Vec<style::Run>),
    /// `None` is the empty result of a numeric operation.
    Number(Option<cal02::Number>),
    Temporal(cal15::Value),
    /// The `?` a stored calculation field holds when its formula failed
    /// (CAL-04 §2.5): text `?`, no error code. As a number it is `?`
    /// (error 0), or 0 for a date, time or timestamp result (`temporal`).
    /// `text`: a date or timestamp field's stored text that no longer
    /// reads as one (date-order byte 6–255, LAY-03 v1.14 V74): its text
    /// is the stored text, every other use the `?`.
    Invalid {
        temporal: bool,
        text: Option<String>,
    },
    /// CAL-19: binary data with its file name. Read as a value, it is its
    /// name (`GetAsText`).
    Container {
        name: String,
        bytes: Vec<u8>,
    },
}

/// The code of a failure that makes the whole expression `?` (CAL-04 §2.4):
/// `EvaluationError` and `IsValid` cannot catch it.
pub const UNCATCHABLE: u32 = u32::MAX;
/// A whole-expression failure shown as `<Rubrique manquante>`: `GetField`
/// with an unknown name (CAL-17 §2.7); as a [`SyntaxError`], an aggregate
/// whose lone argument is a variable (CAL-16 v1.2 §2.1; a Let name is
/// accepted since CAL-01 v1.4 §2.8).
/// Not a FileMaker code.
pub const MISSING_FIELD: u32 = u32::MAX - 1;
/// The entry refusal « Table non liée » (`Lookup` of an occurrence that is
/// not related, CAL-17 §2.9). Not a FileMaker code: 🔸 unobserved.
pub const UNRELATED_TABLE: u32 = u32::MAX - 2;
/// The code `EvaluationError` shows as −1: the fourth argument of
/// `JSONRemoveValues` and the third of `JSONUniqueValues` (CAL-18 v1.5
/// §2.9, J43; 🔸 its meaning).
pub const MINUS_ONE: u32 = u32::MAX - 3;

impl Value {
    pub fn empty() -> Self {
        Value::Text(String::new())
    }
    pub fn number(n: cal02::Number) -> Self {
        Value::Number(Some(n))
    }
    pub fn boolean(b: bool) -> Self {
        Value::number(cal02::Number::from_i64(i64::from(b)))
    }
    /// `GetAsText`, in the file's locale.
    pub fn to_text(&self, loc: &'static LocaleElements) -> String {
        match self {
            Value::Temporal(v) => v.to_text(loc),
            Value::Invalid { text, .. } => text.clone().unwrap_or_else(|| "?".into()),
            Value::Container { name, .. } => name.clone(),
            v => v.to_c02().to_text(&eval::c02_locale(loc)),
        }
    }
}

/// A custom function (SCH-07): its stored name, its parameter names in
/// order, and its formula text, where the parameters are names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomFunction {
    pub name: String,
    pub params: Vec<String>,
    pub body: String,
}

/// The custom function call that fails (CAL-04 v1.2 §2.7, SCH-07 §2.5):
/// one evaluation may make 49 999 calls, nested or not and counted over
/// the whole evaluation (`Evaluate` texts included), and the 50 000th
/// makes the whole expression `?` ([`UNCATCHABLE`]: `EvaluationError`
/// gives `?` too). Calls run on a heap work stack, so the depth needs no
/// large native stack (none per level for operators, `If`, `Case`,
/// `Choose` and `Let`).
pub const MAX_CUSTOM_CALLS: u32 = 50_000;

/// Fields, variables and `Get` values. Names arrive as written; matching
/// them case-insensitively (§2.1) is the implementation's job.
pub trait Context {
    /// A field value; `Err(102)` for an unknown field, `Err(106)` for an
    /// unknown table occurrence. Also called while parsing, to resolve names.
    fn field(&self, table: Option<&str>, name: &str) -> Result<Value, u32>;
    /// A `$` / `$$` variable (name with its `$`); empty when undefined.
    fn variable(&self, name: &str, rep: i64) -> Value;
    fn set_variable(&mut self, name: &str, rep: i64, value: Value);
    /// `Get(parameter)`, by canonical parameter name. The evaluator gives
    /// the value its result type (CAL-33, CAL-36), so an integer may come
    /// as text. Defaults to [`get_default`], the value outside a script.
    fn get(&self, param: &str) -> Value {
        get_default(param)
    }
    /// The file's File Options › Text › *Data entry* choice (LOC-01
    /// §2.3): with [`fmlocale::system_locale`], it picks the active
    /// locale a typed formula is read with (§2.4.1). Defaults to a new
    /// file's « Always use current system settings ».
    fn data_entry(&self) -> fmlocale::DataEntryOption {
        fmlocale::DataEntryOption::AlwaysSystem
    }
    /// The custom function named `name`, matched without case (SCH-07
    /// §2.3); `None` when the file has none of that name.
    fn custom_function(&self, _name: &str) -> Option<CustomFunction> {
        None
    }
    /// `GetNextSerialValue ( file ; field )` (REC-06 §2.3): the field's
    /// next serial value, `field` bare or `table::field`, any occurrence,
    /// matched without case; empty for a field without serial numbering
    /// or an unknown one. `file` `""` is the current file.
    fn next_serial_value(&self, _file: &str, _field: &str) -> Value {
        Value::empty()
    }
    /// CAL-20: the file's design (tables, fields, layouts, …) for the
    /// Design functions; `None` makes them empty.
    fn design(&self) -> Option<&dyn Design> {
        None
    }
    /// CAL-41a: what `ExecuteSQL` reads of the table occurrence `name`
    /// (matched without case): every record of its table, not the found
    /// set. `None` for an unknown occurrence.
    fn sql_table(&self, _name: &str) -> Option<SqlTable> {
        None
    }
    /// For cal15's two-digit years.
    fn current_year(&self) -> i32;
    /// 64 uniform random bits, for `Random` (CAL-12 §2.7) and `Get ( UUID )`
    /// (REC-06 §2.4).
    fn random(&mut self) -> u64 {
        system_random()
    }
    /// A field at repetition `rep` (from 1), in the current record or, for
    /// a related occurrence, the first related record (empty if none).
    fn field_rep(&self, table: Option<&str>, name: &str, rep: i64) -> Result<Value, u32> {
        let v = self.field(table, name)?;
        Ok(if rep == 1 { v } else { Value::empty() })
    }
    /// A field's number of repetitions (CAL-16 §2.5): an aggregate reads
    /// them all, `GetRepetition` beyond them is `?`.
    fn repetitions(&self, _table: Option<&str>, _name: &str) -> usize {
        1
    }
    /// Whether a field has the number type: over related records, `Count`
    /// leaves out its values that are text without a digit (CAL-16 §2.2).
    fn is_number_field(&self, _table: Option<&str>, _name: &str) -> bool {
        false
    }
    /// Whether `table` is an occurrence related to the context one (not the
    /// context occurrence itself).
    fn is_related(&self, _table: &str) -> bool {
        false
    }
    /// The size of a field's record set: the found set for the context
    /// occurrence (`None` or its own name), the related set otherwise
    /// (SCH-04 §2.4). `Err(106)` for an unknown occurrence.
    fn record_count(&self, _table: Option<&str>) -> Result<usize, u32> {
        Ok(1)
    }
    /// A field in record `n` (from 1) of that set, at repetition `rep`.
    fn record_field(
        &self,
        table: Option<&str>,
        name: &str,
        n: usize,
        rep: i64,
    ) -> Result<Value, u32> {
        if n == 1 {
            self.field_rep(table, name, rep)
        } else {
            Ok(Value::empty())
        }
    }
    /// The field `GetField` names: fields only, not the constants a host
    /// also reads as bare names.
    fn named_field(&self, table: Option<&str>, name: &str, rep: i64) -> Result<Value, u32> {
        self.field_rep(table, name, rep)
    }
    /// Whether the account's privileges hide field `name`; with `n`, in
    /// record `n` of its records ([`Context::record_field`]). `GetField`
    /// and `GetNthRecord` then give `?` (FileMaker 26).
    fn denied(&self, _table: Option<&str>, _name: &str, _n: Option<usize>) -> bool {
        false
    }
    /// `LookupNext` with no related record (CAL-17 §2.9): `name` in the
    /// first record, in creation order, of the related table's records
    /// whose match key is the nearest below (`higher` false) or above the
    /// current value; `Err(401)` when there is none (v1.4 §2.12, LK14).
    fn lookup_next(&self, _table: &str, _name: &str, _higher: bool) -> Result<Value, u32> {
        Err(401)
    }
    /// Whether a field is a summary field (CAL-17 §2.10).
    fn is_summary(&self, _table: Option<&str>, _name: &str) -> bool {
        false
    }
    /// The context occurrence's fields the found set is sorted by; empty
    /// when unsorted.
    fn sort_fields(&self) -> Vec<String> {
        Vec::new()
    }
    /// A summary field over records `records` (from 1) of the found set.
    /// Over the whole found set it is the field's own value.
    fn summary(&self, table: Option<&str>, name: &str, _records: &[usize]) -> Result<Value, u32> {
        self.field(table, name)
    }
    /// LAY-05: `Self`, the content of the object whose condition is
    /// evaluated; `None` (no object) makes `Self` unsupported.
    fn self_value(&self) -> Option<Value> {
        None
    }
    /// CAL-21 §2.3: the record IDs of the found set, in found-set order.
    fn found_ids(&self) -> Vec<u64> {
        Vec::new()
    }
    /// CAL-21 v1.1.2 §2.3 (R01): the record IDs for `GetRecordIDsFromFoundSet`'s
    /// second parameter, the table occurrence `name`: the found set for the
    /// context occurrence, the current record's related records through
    /// another one. `None` (error 10) for any other name, a layout's too.
    fn occurrence_ids(&self, _name: &str) -> Option<Vec<u64>> {
        None
    }
    /// CAL-21 §2.1: whether paths follow Windows (the observed platform).
    fn windows(&self) -> bool {
        true
    }
    /// Integration hook: a function the host evaluates beyond this
    /// crate's own, as (canonical name, fewest, most parameters). The
    /// parser tries it after its own functions, before custom functions.
    fn extra_function(&self, _name: &str) -> Option<(&'static str, usize, usize)> {
        None
    }
    /// Integration hook: when true, the parser leaves parameter counts,
    /// unknown `Get` parameters and the field-parameter rules (§2.3,
    /// CAL-16 §2.1, CAL-17) to the host's evaluator, for formulas already
    /// accepted at entry.
    fn deferred_checks(&self) -> bool {
        false
    }
    /// Integration hook: a `Get` parameter the host knows beyond this
    /// crate's, by its canonical name.
    fn extra_get(&self, _param: &str) -> Option<&'static str> {
        None
    }
    /// Integration hook: whether the host evaluates function `name`
    /// (canonical name) on `args` instead of this crate
    /// ([`Context::call_host`]).
    fn host_function(&self, _name: &str, _args: &[Expr]) -> bool {
        false
    }
    /// Integration hook: a function [`Context::host_function`] claims, on
    /// its arguments at precision `prec`. A bare field argument is passed
    /// unevaluated; the outcome's error is recorded as `EvaluationError`'s.
    fn call_host(&mut self, _name: &str, _args: Vec<Arg<'_>>, _prec: &cal02::Context) -> Outcome {
        Outcome {
            result: Err(1223),
            error: 0,
        }
    }
    /// Integration hook: the locale custom function formulas are written
    /// in, when not the file's.
    fn body_locale(&self) -> Option<&'static LocaleElements> {
        None
    }
    /// Integration hook: when true, `Get ( param )` is [`Context::host_get`]'s.
    fn host_gets(&self, _param: &str) -> bool {
        false
    }
    /// Integration hook: `Get(param)` by its canonical name, possibly an
    /// error value ([`Context::host_gets`]).
    fn host_get(&self, param: &str) -> Result<Value, u32> {
        Ok(self.get(param))
    }
    /// Integration hook: a function that runs each nested `Evaluate`, so
    /// the host can give it more stack.
    fn nested(&self) -> Option<fn(&mut dyn FnMut())> {
        None
    }
}

/// An argument of a host function ([`Context::call_host`]).
#[derive(Debug)]
pub enum Arg<'a> {
    /// A bare field reference `(table, name)`, not evaluated.
    Field(Option<&'a str>, &'a str),
    /// `field[n]`, with `n` evaluated.
    Repetition(Option<&'a str>, &'a str, Result<Value, u32>),
    /// A Let name or custom function parameter, with its value.
    Local(&'a str, Result<Value, u32>),
    /// An evaluated argument, possibly an error value.
    Value(Result<Value, u32>),
}

const GOLDEN: u64 = 0x9E37_79B9_7F4A_7C15;

/// One splitmix64 step.
fn splitmix(state: &mut u64) -> u64 {
    *state = state.wrapping_add(GOLDEN);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Random bits seeded from the clock and a process-wide counter.
// ponytail: splitmix64, not cryptographic; fine for `Random`.
pub fn system_random() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let t = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    let mut s = t ^ splitmix(&mut COUNTER.fetch_add(1, Ordering::Relaxed));
    splitmix(&mut s)
}

/// A simple in-memory [`Context`].
#[derive(Clone, Debug, Default)]
pub struct MemoryContext {
    /// The current table occurrence, for unqualified field names.
    pub table: String,
    /// `(table, field, value)`.
    pub fields: Vec<(String, String, Value)>,
    /// `(parameter, value)` for `Get`.
    pub gets: Vec<(String, Value)>,
    pub vars: HashMap<(String, i64), Value>,
    pub current_year: i32,
    /// A fixed `Random` seed (the state advances); `None` uses the clock.
    pub seed: Option<u64>,
    /// [`Context::data_entry`].
    pub data_entry: fmlocale::DataEntryOption,
}

fn same(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

impl Context for MemoryContext {
    fn field(&self, table: Option<&str>, name: &str) -> Result<Value, u32> {
        let t = table.unwrap_or(&self.table);
        if table.is_some() && !self.fields.iter().any(|(ft, ..)| same(ft, t)) {
            return Err(106);
        }
        self.fields
            .iter()
            .find(|(ft, f, _)| same(ft, t) && same(f, name))
            .map(|(.., v)| v.clone())
            .ok_or(102)
    }
    fn variable(&self, name: &str, rep: i64) -> Value {
        self.vars
            .get(&(name.to_lowercase(), rep))
            .cloned()
            .unwrap_or_else(Value::empty)
    }
    fn set_variable(&mut self, name: &str, rep: i64, value: Value) {
        self.vars.insert((name.to_lowercase(), rep), value);
    }
    /// Unset parameters have their value outside a script ([`get_default`]):
    /// `LastError` 0, as no script step ran (CAL-04 §2.3).
    fn get(&self, param: &str) -> Value {
        match self.gets.iter().find(|(p, _)| same(p, param)) {
            Some((_, v)) => v.clone(),
            None => get_default(param),
        }
    }
    fn current_year(&self) -> i32 {
        self.current_year
    }
    fn data_entry(&self) -> fmlocale::DataEntryOption {
        self.data_entry
    }
    /// One record per table; every other table counts as related.
    fn is_related(&self, table: &str) -> bool {
        !same(table, &self.table) && self.fields.iter().any(|(t, ..)| same(t, table))
    }
    fn record_count(&self, table: Option<&str>) -> Result<usize, u32> {
        let t = table.unwrap_or(&self.table);
        if same(t, &self.table) || self.fields.iter().any(|(ft, ..)| same(ft, t)) {
            Ok(1)
        } else {
            Err(106)
        }
    }
    fn random(&mut self) -> u64 {
        match &mut self.seed {
            Some(s) => splitmix(s),
            None => system_random(),
        }
    }
}

/// A formula refused by the parser (§2.5).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SyntaxError {
    /// The code `Evaluate` reports (`EvaluationError`).
    pub code: u32,
    /// Byte range of the highlighted part; empty at the end of the formula.
    pub span: Range<usize>,
}

impl SyntaxError {
    /// The code at entry: an unknown name is reported as a missing table.
    pub fn entry_code(&self) -> u32 {
        if self.code == 102 { 106 } else { self.code }
    }
    /// The alert text at entry (French application, §3.3).
    pub fn message(&self) -> Option<&'static str> {
        Some(match self.entry_code() {
            106 => "La table indiquée est introuvable.",
            1201 => "Il manque des paramètres dans cette fonction.",
            1202 => "Il y a trop de paramètres dans cette fonction.",
            1203 => "Fin de calcul non conforme.",
            1204 => "Entrez ici un nombre, une constante de texte, un nom de rubrique ou “(”.",
            1205 => "La fin de ce commentaire est incorrecte.",
            1206 => "Cette constante de texte ne se termine pas par un guillemet.",
            1207 => "Il y a plus de “)” que de “(” ou plus de “(” que de “)”.",
            1208 => "Cette fonction n'existe pas.",
            1212 => "Entrez ici un opérateur (+, -, *, …).",
            1215 => "Ce paramètre est incorrect pour la fonction OBTENIR.",
            1218 => "Impossible d'évaluer ce nombre.",
            UNRELATED_TABLE => "Table non liée",
            _ => return None,
        })
    }
}

/// The result of an evaluation: the value (`Err(code)` shows `?`) and what
/// `EvaluationError` returns, which also covers errors met on the way
/// (`Let(a=1/0;1)` is 1 with error 15). [`UNCATCHABLE`] in both for a
/// failure of the whole expression.
#[derive(Clone, Debug, PartialEq)]
pub struct Outcome {
    pub result: Result<Value, u32>,
    pub error: u32,
}

impl Outcome {
    /// `GetAsText` of the result; `?` for an error.
    pub fn text(&self, loc: &'static LocaleElements) -> String {
        self.result
            .as_ref()
            .map_or_else(|_| "?".into(), |v| v.to_text(loc))
    }
}

/// Evaluates a parsed formula.
pub fn eval(expr: &Expr, loc: &'static LocaleElements, ctx: &mut dyn Context) -> Outcome {
    let mut ev = eval::Eval::new(ctx, loc);
    let result = ev.eval(expr);
    let error = eval::code_of(&result, ev.recorded);
    Outcome { result, error }
}

/// `expr` as a test (CAL-02 §2.8); a failed evaluation is false.
pub fn test(expr: &Expr, loc: &'static LocaleElements, ctx: &mut dyn Context) -> bool {
    let mut ev = eval::Eval::new(ctx, loc);
    let r = ev.eval(expr);
    r.is_ok_and(|v| ev.truth(&v).unwrap_or(false))
}

/// `Evaluate(src)` with its `EvaluationError`: a syntax error gives `?`
/// with its code.
pub fn evaluate(src: &str, loc: &'static LocaleElements, ctx: &mut dyn Context) -> Outcome {
    match parse(src, loc, &*ctx) {
        Ok(e) => eval(&e, loc, ctx),
        Err(e) => Outcome {
            result: Err(e.code),
            error: e.code,
        },
    }
}

/// A CAL-18 JSON function (`JSONSetElement`, `JSONGetElement`, ...) on
/// evaluated arguments, for another evaluator. The caller checks the
/// argument count: `JSONFormatElements` takes 1, `JSONSetElement` 1 + 3n,
/// the others 2.
pub fn json_call(name: &str, args: &[Value], loc: &'static LocaleElements) -> Result<Value, u32> {
    let mut ctx = MemoryContext::default();
    eval::Eval::new(&mut ctx, loc).json(name, args)
}

/// A function with plain-value parameters (`Sin`, `FV`, `GetAsCSS`,
/// `HexEncode`, `ConvertToFileMakerPath`, ...) on evaluated arguments, for
/// another evaluator, at precision `prec` (`SetPrecision`), with the
/// default [`Context`] (Windows paths). `NPV` takes the payments then the
/// rate. The caller checks the argument count.
pub fn call(
    name: &str,
    args: &[Value],
    loc: &'static LocaleElements,
    prec: cal02::Context,
) -> Result<Value, u32> {
    call_outcome(name, args, loc, prec).result
}

/// [`call`] with its `EvaluationError`, which also covers a code recorded
/// without an error value (a failed `TextEncode` is the text `?` with its
/// code, CAL-19 v1.1 §2.7).
pub fn call_outcome(
    name: &str,
    args: &[Value],
    loc: &'static LocaleElements,
    prec: cal02::Context,
) -> Outcome {
    let mut ctx = MemoryContext::default();
    let mut ev = eval::Eval::new(&mut ctx, loc);
    let result = ev.call_values(name, args, prec);
    let error = eval::code_of(&result, ev.recorded);
    Outcome { result, error }
}

pub const FIELD_MISSING: &str = "<Rubrique manquante>";
pub const TABLE_MISSING: &str = "<Table manquante>";
pub const TABLE_UNRELATED: &str = "<Table non liée>";

/// What the Data Viewer shows for a watch expression (§2.6), French
/// application:
/// - an unknown name in the expression itself: `<Table manquante>`;
/// - any other refused formula: blank (§2.5);
/// - a result with error 102 (or 106) recorded: `<Rubrique manquante>`
///   (`<Table manquante>`) for the whole expression;
/// - a failed `ExecuteSQL` (CAL-41a §2.7): its `ExecuteSQLe` message for
///   the whole expression;
/// - otherwise the result, `?` for an error value (an error inside `&`
///   already reads as `?`: `"x" & 1/0` is `x?`).
///
/// `loc` is the file locale. The expression is read with the active
/// locale (LOC-01 §2.4.1, [`Context::data_entry`]), and a number result
/// is shown with its decimal; everything else follows the file locale.
pub fn data_viewer(src: &str, loc: &'static LocaleElements, ctx: &mut dyn Context) -> String {
    let active = fmlocale::active_locale(loc, fmlocale::system_locale(), ctx.data_entry());
    let expr = match parse(src, active, &*ctx) {
        Ok(e) => e,
        Err(e) if e.entry_code() == 106 => return TABLE_MISSING.into(),
        Err(e) if e.code == UNRELATED_TABLE => return TABLE_UNRELATED.into(),
        Err(e) if e.code == MISSING_FIELD => return FIELD_MISSING.into(),
        Err(_) => return String::new(),
    };
    let mut ev = eval::Eval::new(ctx, loc);
    let result = ev.eval(&expr);
    if let Some(m) = ev.sql_message.take() {
        return m;
    }
    let out = Outcome {
        error: eval::code_of(&result, ev.recorded),
        result,
    };
    match out.error {
        102 => FIELD_MISSING.into(),
        106 => TABLE_MISSING.into(),
        MISSING_FIELD => FIELD_MISSING.into(),
        _ => match &out.result {
            Ok(v @ Value::Number(_)) => v.to_text(active),
            _ => out.text(loc),
        },
    }
}
