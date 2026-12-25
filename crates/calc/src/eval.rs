//! Evaluator: operators, name resolution, Let/While scopes, and the
//! [`Context`] the host implements to supply fields, variables and `Get()`.

use crate::ast::Expr;
use crate::error::{EvalError, code};
use crate::functions;
use crate::num::{self, Precision};
use crate::schema::{Rows, Schema};
use crate::value::{Locale, LocaleScope, Value, to_cal};
use std::cmp::Ordering;
use std::collections::HashMap;
use std::sync::Arc;

pub type R = Result<Value, EvalError>;

/// A custom function (File › Manage › Custom Functions).
#[derive(Clone, Debug, PartialEq)]
pub struct CustomFunction {
    pub name: String,
    pub params: Vec<String>,
    /// Its formula (en-US syntax), which cal01 parses when it is called.
    pub formula: String,
}

impl CustomFunction {
    /// `custom` (the parameter counts of the other custom functions) is no
    /// longer needed: cal01 parses the formula when it is first called.
    pub fn new(
        name: &str,
        params: Vec<String>,
        formula: &str,
        _custom: crate::parser::Custom,
    ) -> Self {
        CustomFunction {
            name: name.into(),
            params,
            formula: formula.into(),
        }
    }
}

/// What the engine needs from its host. Field and table names arrive as
/// written in the formula; FileMaker treats them case-insensitively.
pub trait Context {
    /// One repetition (1-based) of a field.
    fn field(&mut self, table: Option<&str>, name: &str, repetition: usize) -> R {
        let _ = repetition;
        Err(EvalError::new(
            code::FIELD_MISSING,
            format!(
                "field {}{name} is missing",
                table.map(|t| format!("{t}::")).unwrap_or_default()
            ),
        ))
    }

    /// Every value a field reference stands for in an aggregate: the related
    /// records' values for a related field, or the repetitions of a repeating
    /// field. Defaults to the single value.
    fn field_values(&mut self, table: Option<&str>, name: &str) -> Result<Vec<Value>, EvalError> {
        Ok(vec![self.field(table, name, 1)?])
    }

    /// CAL-16: the repetitions of a field of the current record, which an
    /// aggregate reads one by one ([`Context::field`]). Defaults to how
    /// many values [`Context::field_values`] gives.
    fn repetitions(&mut self, table: Option<&str>, name: &str) -> usize {
        self.field_values(table, name).map_or(1, |v| v.len().max(1))
    }

    /// CAL-16: whether `table` is an occurrence related to the current
    /// one; an aggregate then reads every related record
    /// ([`Context::record_count`], [`Context::nth_record`]).
    fn is_related(&mut self, table: &str) -> bool {
        let _ = table;
        false
    }

    /// The number of related records of `table` (or of the found set for
    /// `None`).
    fn record_count(&mut self, table: Option<&str>) -> Result<usize, EvalError> {
        let _ = table;
        Ok(1)
    }

    /// Whether a field has the number type: over related records, `Count`
    /// leaves out its values that are text without a digit (CAL-16 §2.2).
    fn is_number_field(&mut self, table: Option<&str>, name: &str) -> bool {
        let _ = (table, name);
        false
    }

    /// Extend ( field ): in repetition n of a repeating calculation, the
    /// value of a non-repeating field (which a plain reference only sees in
    /// repetition 1). Defaults to the plain reference.
    fn extended(&mut self, table: Option<&str>, name: &str) -> R {
        self.field(table, name, 1)
    }

    /// The file's custom function `name` (case-insensitive).
    fn custom_function(&self, name: &str) -> Option<Arc<CustomFunction>> {
        let _ = name;
        None
    }

    /// `Get(flag)`; `None` falls back to the engine's built-in flags.
    fn get(&mut self, flag: &str) -> Option<Value> {
        let _ = flag;
        None
    }

    /// `$local` and `$$global` variables; `name` includes the dollar signs.
    fn variable(&mut self, name: &str, repetition: usize) -> Value;
    fn set_variable(&mut self, name: &str, repetition: usize, value: Value);

    // ---- design and records. The defaults answer "not available", which
    // is what a host without the data should say.

    /// Design of the open file `file` (`""` means the current file).
    /// `None` when no such file is open.
    fn schema(&mut self, file: &str) -> Option<Arc<Schema>> {
        let _ = file;
        None
    }

    /// The table occurrence unqualified field names resolve in.
    fn current_occurrence(&mut self) -> Option<String> {
        None
    }

    /// GetNthRecord: a field's value in record `n` (1-based) of the found
    /// set, or of the related set for a related field.
    fn nth_record(&mut self, table: Option<&str>, name: &str, repetition: usize, n: usize) -> R {
        let _ = (table, name, repetition, n);
        Err(unavailable("GetNthRecord"))
    }

    /// Whether the account's privileges hide a field; with `n`, in record
    /// `n` of those [`Context::nth_record`] reads.
    fn denied(&mut self, table: Option<&str>, name: &str, n: Option<usize>) -> bool {
        let _ = (table, name, n);
        false
    }

    /// LookupNext: the related value from the next lower or higher match.
    fn lookup_next(&mut self, table: Option<&str>, name: &str, higher: bool) -> R {
        let _ = (table, name, higher);
        Err(unavailable("LookupNext"))
    }

    /// GetSummary: `summary` for the current group of `break_field`, or for
    /// the whole found set when both are the same field. Each is
    /// (table occurrence, field).
    fn summary(&mut self, summary: (Option<&str>, &str), break_field: (Option<&str>, &str)) -> R {
        let _ = (summary, break_field);
        Err(unavailable("GetSummary"))
    }

    /// `Self`: the value of the object whose calculation is running.
    fn self_value(&mut self) -> R {
        Err(unavailable("Self"))
    }

    /// Record IDs of the found set of `table` (`None`: the current one), in
    /// found-set order.
    fn record_ids(&mut self, table: Option<&str>) -> Result<Vec<u64>, EvalError> {
        let _ = table;
        Err(unavailable("GetRecordIDsFromFoundSet"))
    }

    /// ExecuteSQL: every record of a table occurrence, one value per column.
    /// Empty values are SQL NULL.
    fn rows(&mut self, table: &str) -> Result<Rows, EvalError> {
        Err(EvalError::new(
            code::TABLE_MISSING,
            format!("table {table} is missing"),
        ))
    }

    /// Functions that need the platform, the window or a service: Location,
    /// LocationValues, GetSensor, RangeBeacons, Furigana, GetLiveText,
    /// GetLiveTextAsJSON, GetTextFromPDF, GetThumbnail,
    /// GetAVPlayerAttribute, GetAddonInfo, GetPersistentData,
    /// ListPersistentDataIDs, GetLayoutObjectAttribute,
    /// GetLayoutObjectOwnerInfo, GetEmbedding, GetTokenCount, ComputeModel,
    /// PredictFromModel, GetModelAttributes, GetRAGSpaceInfo. `name` is the
    /// function's canonical name; `None` means not available here.
    fn host_function(&mut self, name: &str, args: &[Value]) -> Option<R> {
        let _ = (name, args);
        None
    }

    /// The file's locale: text forms of dates and times both ways, and
    /// DayName / MonthName.
    fn locale(&self) -> Locale {
        fmlocale::en_us()
    }

    /// The locale formulas are written in (decimal and parameter
    /// separators). Formulas decompiled from a file are en-US whatever
    /// the file's locale.
    fn formula_locale(&self) -> Locale {
        fmlocale::en_us()
    }

    /// The system locale (`Get ( SystemLocaleElements )`): the host's
    /// [`fmlocale::system_locale`].
    fn system_locale(&self) -> Locale {
        fmlocale::system_locale()
    }
}

/// FileMaker's answer on a platform without the feature.
pub fn unavailable(what: &str) -> EvalError {
    EvalError::new(code::UNAVAILABLE, format!("{what} is not available here"))
}

/// In-memory context for tests and tools. Keys are lower-case
/// `table::field` (or just `field`).
#[derive(Debug)]
pub struct MemoryContext {
    pub fields: HashMap<String, Vec<Value>>,
    pub flags: HashMap<String, Value>,
    pub vars: HashMap<(String, usize), Value>,
    /// Answers every file name.
    pub schema: Option<Arc<Schema>>,
    pub current_occurrence: Option<String>,
    /// Records by lower-case table occurrence name; record IDs are 1, 2...
    pub tables: HashMap<String, Rows>,
    /// GetSummary results keyed `summary|break` (lower-case field keys).
    pub summaries: HashMap<String, Value>,
    pub self_value: Option<Value>,
    /// Custom functions by lower-case name.
    pub custom: HashMap<String, Arc<CustomFunction>>,
    /// File locale, also the locale formulas are typed in.
    pub locale: Locale,
}

impl Default for MemoryContext {
    fn default() -> Self {
        MemoryContext {
            fields: HashMap::new(),
            flags: HashMap::new(),
            vars: HashMap::new(),
            schema: None,
            current_occurrence: None,
            tables: HashMap::new(),
            summaries: HashMap::new(),
            self_value: None,
            custom: HashMap::new(),
            locale: fmlocale::en_us(),
        }
    }
}

fn field_key(table: Option<&str>, name: &str) -> String {
    match table {
        Some(t) => format!("{t}::{name}").to_lowercase(),
        None => name.to_lowercase(),
    }
}

impl MemoryContext {
    /// 106 for an occurrence no field or record belongs to (`x::`,
    /// `x::y`, CAL-01 v1.4 §2.8), else 102.
    fn missing(&self, table: Option<&str>, name: &str) -> EvalError {
        let known = |t: &str| {
            let t = t.to_lowercase();
            let prefix = format!("{t}::");
            self.tables.contains_key(&t) || self.fields.keys().any(|k| k.starts_with(&prefix))
        };
        match table {
            Some(t) if !known(t) => {
                EvalError::new(code::TABLE_MISSING, format!("table {t} is missing"))
            }
            _ => EvalError::new(code::FIELD_MISSING, format!("field {name} is missing")),
        }
    }

    pub fn with_field(mut self, name: &str, values: Vec<Value>) -> Self {
        self.fields.insert(name.to_lowercase(), values);
        self
    }
}

impl Context for MemoryContext {
    fn locale(&self) -> Locale {
        self.locale
    }

    fn formula_locale(&self) -> Locale {
        self.locale
    }

    fn custom_function(&self, name: &str) -> Option<Arc<CustomFunction>> {
        self.custom.get(&name.to_lowercase()).cloned()
    }

    fn field(&mut self, table: Option<&str>, name: &str, repetition: usize) -> R {
        match self.fields.get(&field_key(table, name)) {
            Some(v) => Ok(v
                .get(repetition.wrapping_sub(1))
                .cloned()
                .unwrap_or_else(Value::empty)),
            None => Err(self.missing(table, name)),
        }
    }

    fn field_values(&mut self, table: Option<&str>, name: &str) -> Result<Vec<Value>, EvalError> {
        self.fields
            .get(&field_key(table, name))
            .cloned()
            .ok_or_else(|| self.missing(table, name))
    }

    fn get(&mut self, flag: &str) -> Option<Value> {
        self.flags.get(&flag.to_lowercase()).cloned()
    }

    fn variable(&mut self, name: &str, repetition: usize) -> Value {
        self.vars
            .get(&(name.to_lowercase(), repetition))
            .cloned()
            .unwrap_or_else(Value::empty)
    }

    fn set_variable(&mut self, name: &str, repetition: usize, value: Value) {
        self.vars.insert((name.to_lowercase(), repetition), value);
    }

    fn schema(&mut self, _file: &str) -> Option<Arc<Schema>> {
        self.schema.clone()
    }

    fn current_occurrence(&mut self) -> Option<String> {
        self.current_occurrence.clone()
    }

    /// The rows of the occurrence in `tables`, else the most values a
    /// related field (`table::name` in `fields`) holds, else 1.
    fn record_count(&mut self, table: Option<&str>) -> Result<usize, EvalError> {
        let to = table
            .map(str::to_string)
            .or(self.current_occurrence.clone())
            .map(|t| t.to_lowercase());
        if let Some(r) = to.as_ref().and_then(|t| self.tables.get(t)) {
            return Ok(r.rows.len());
        }
        let prefix = table.map(|t| format!("{}::", t.to_lowercase()));
        Ok(prefix
            .and_then(|p| {
                self.fields
                    .iter()
                    .filter(|(k, _)| k.starts_with(&p))
                    .map(|(_, v)| v.len())
                    .max()
            })
            .unwrap_or(1))
    }

    /// Related fields come from `fields` (one value per related record);
    /// others from the current occurrence's `tables` rows.
    fn nth_record(&mut self, table: Option<&str>, name: &str, repetition: usize, n: usize) -> R {
        if table.is_some()
            && let Some(v) = self.fields.get(&field_key(table, name))
        {
            return Ok(v
                .get(n.wrapping_sub(1))
                .cloned()
                .unwrap_or_else(Value::empty));
        }
        let to = table
            .map(str::to_string)
            .or(self.current_occurrence.clone());
        let rows = to.and_then(|t| self.tables.get(&t.to_lowercase()));
        let col = rows.and_then(|r| r.columns.iter().position(|c| c.eq_ignore_ascii_case(name)));
        match (rows, col) {
            (Some(r), Some(c)) if repetition == 1 => Ok(r
                .rows
                .get(n.wrapping_sub(1))
                .and_then(|row| row.get(c).cloned())
                .unwrap_or_else(Value::empty)),
            (Some(_), Some(_)) => Ok(Value::empty()),
            _ => Err(EvalError::new(
                code::FIELD_MISSING,
                format!("field {name} is missing"),
            )),
        }
    }

    fn summary(&mut self, s: (Option<&str>, &str), b: (Option<&str>, &str)) -> R {
        let key = format!("{}|{}", field_key(s.0, s.1), field_key(b.0, b.1));
        self.summaries
            .get(&key)
            .cloned()
            .ok_or_else(|| EvalError::new(code::FIELD_MISSING, format!("no summary {key}")))
    }

    fn self_value(&mut self) -> R {
        self.self_value.clone().ok_or_else(|| unavailable("Self"))
    }

    fn record_ids(&mut self, table: Option<&str>) -> Result<Vec<u64>, EvalError> {
        let to = table
            .map(str::to_string)
            .or(self.current_occurrence.clone());
        let rows = self.rows(&to.unwrap_or_default())?;
        Ok((1..=rows.rows.len() as u64).collect())
    }

    fn rows(&mut self, table: &str) -> Result<Rows, EvalError> {
        self.tables
            .get(&table.to_lowercase())
            .cloned()
            .ok_or_else(|| EvalError::new(code::TABLE_MISSING, format!("table {table} is missing")))
    }
}

/// What calc's own functions run with: the host, the precision cal01's
/// evaluator is at, and the arguments' Let names ([`crate::bridge`]).
pub struct Evaluator<'a> {
    pub ctx: &'a mut dyn Context,
    scopes: Vec<HashMap<String, Value>>,
    /// Precision of inexact operations (SetPrecision).
    pub prec: Precision,
    /// An error a function absorbed while still returning a value
    /// (`Count ( 1 ; 1/0 )` is 1, with error 15): EvaluationError reports it.
    pub sticky: Option<EvalError>,
    /// Number ↔ text conversions follow the file locale meanwhile.
    _locale: LocaleScope,
}

/// Named constants usable as bare words in formulas.
pub(crate) fn constant(name: &str) -> Option<Value> {
    let n = name.to_ascii_lowercase();
    let v = match n.as_str() {
        "true" => 1,
        "false" => 0,
        // GetRecordIDsFromFoundSet types (JSONString and JSONNumber: the
        // CAL-18 constants, cal01's)
        "valuenumber" => 0,
        "valuenumberranges" => 3,
        "jsonstringranges" => 4,
        // ConvertToFileMakerPath / ConvertFromFileMakerPath formats
        // (values checked against FileMaker)
        "posixpath" => 1,
        "winpath" => 2,
        "urlpath" => 3,
        // TextStyleAdd / TextStyleRemove styles
        "plain" => 0,
        "strikethrough" => 1,
        "smallcaps" => 2,
        "superscript" => 4,
        "subscript" => 8,
        "uppercase" => 16,
        "lowercase" => 32,
        "titlecase" => 48,
        "wordunderline" => 64,
        "doubleunderline" => 128,
        "bold" => 256,
        "italic" => 512,
        "underline" => 1024,
        "highlightyellow" => 4096,
        "condense" => 8192,
        "extend" => 16384,
        "allstyles" => 32767,
        n => cal01::json_constant(n)?,
    };
    Some(Value::int(v))
}

/// Integer argument (counts, positions, precisions). Limited to ±2^53 so
/// callers can add and subtract small offsets without overflow.
pub fn to_index(v: &Value) -> Result<i64, EvalError> {
    const LIMIT: u64 = 1 << 53;
    num::to_i64(&v.num_or_zero())
        .filter(|i| i.unsigned_abs() <= LIMIT)
        .ok_or_else(|| EvalError::new(code::CANNOT_EVALUATE_NUMBER, "number out of range"))
}

impl<'a> Evaluator<'a> {
    pub fn new(ctx: &'a mut dyn Context) -> Self {
        let locale = LocaleScope::enter(ctx.locale());
        Evaluator {
            ctx,
            scopes: Vec::new(),
            prec: Precision::default(),
            sticky: None,
            _locale: locale,
        }
    }

    /// An argument: dates and times show in the file's locale wherever
    /// they came from (fields, Get, functions).
    pub fn eval(&mut self, e: &Expr) -> R {
        let r = match e {
            Expr::Value(r) => r.clone(),
            Expr::List(_) => Err(EvalError::new(
                code::OPERAND_EXPECTED,
                "list usage is not allowed here",
            )),
            Expr::Field {
                table: None,
                name,
                rep: None,
            } => match self.local(name) {
                Some(v) => Ok(v),
                None => self.ctx.field(None, name, 1),
            },
            Expr::Field { table, name, rep } => {
                let table = table.as_deref();
                match rep {
                    None => self.ctx.field(table, name, 1),
                    Some(e) => {
                        let n = to_index(&self.eval(e)?)?;
                        self.repetition(table, name, n)
                    }
                }
            }
            Expr::Call { name, args } => functions::call(self, name, args),
        };
        let loc = self.ctx.locale();
        r.map(|v| v.localized(loc))
    }

    /// `field[n]`, `GetRepetition ( field ; n )`: 0 or beyond the field's
    /// repetitions is `?` (CAL-16 §2.5, X01; code unobserved).
    pub fn repetition(&mut self, table: Option<&str>, name: &str, n: i64) -> R {
        let max = self.ctx.repetitions(table, name);
        match usize::try_from(n) {
            Ok(n) if (1..=max).contains(&n) => self.ctx.field(table, name, n),
            _ => Err(EvalError::new(
                code::NUMBER_DOMAIN,
                "this repetition does not exist",
            )),
        }
    }

    /// A bare name that is a Let name the bridge bound, or a constant.
    pub fn local(&self, name: &str) -> Option<Value> {
        let key = name.to_lowercase();
        self.scopes
            .iter()
            .rev()
            .find_map(|s| s.get(&key))
            .cloned()
            .or_else(|| constant(name))
    }

    /// Makes `vars` (lower-cased Let names) visible.
    pub(crate) fn push_scope(&mut self, vars: HashMap<String, Value>) {
        self.scopes.push(vars);
    }
}

fn temporal(v: &Value) -> bool {
    matches!(
        v.plain_ref(),
        Value::Date(_) | Value::Time(_) | Value::Timestamp(_)
    )
}

/// Base letter of common accented Latin letters, lower case.
fn base_letter(c: char) -> char {
    const FROM: &str = "àáâãäåçèéêëìíîïñòóôõöøùúûüýÿ";
    const TO: &str = "aaaaaaceeeeiiiinoooooouuuuyy";
    let l = c.to_lowercase().next().unwrap_or(c);
    FROM.chars()
        .position(|x| x == l)
        .and_then(|i| TO.chars().nth(i))
        .unwrap_or(l)
}

/// Case- and accent-insensitive key ("Straße" = "STRASSE").
pub fn base_key(s: &str) -> String {
    s.chars()
        .flat_map(|c| match base_letter(c) {
            'ß' => vec!['s', 's'],
            b => vec![b],
        })
        .collect()
}

/// When either side is text, values compare as text, ignoring case and
/// accents (`10 < "9"`, "é" is not after "e"); otherwise as numbers
/// (CAL-02 §2.9), and a date against a time or timestamp as CAL-15 orders
/// them.
// Not the index collation of REC-03c that CAL-02 §2.9 names: FileMaker
// gives `"æ" = "ae"` false (oracle), where every weighted index language
// expands `æ` to `ae`. Kept until the analyst settles which key the
// operators use.
pub fn compare(l: &Value, r: &Value) -> Ordering {
    let (l, r) = (l.plain_ref(), r.plain_ref());
    let text = |v: &Value| {
        matches!(
            v,
            Value::Text(_) | Value::Json { .. } | Value::Styled { .. }
        )
    };
    if text(l) || text(r) {
        return base_key(&l.to_text()).cmp(&base_key(&r.to_text()));
    }
    if temporal(l) || temporal(r) {
        return cal15::ordering(&to_cal(l), &to_cal(r), fmlocale::en_us());
    }
    num::cmp(&l.num_or_zero(), &r.num_or_zero())
}
