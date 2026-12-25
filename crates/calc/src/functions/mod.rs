//! Function registry and the logic/aggregate functions that need
//! unevaluated arguments.

mod crypt;
mod datetime;
mod design;
mod encode;
pub(crate) mod host;
mod json;
mod number;
mod sql;
mod system;
mod text;

pub use datetime::{builtin_get, set_user_name, user_name};
pub use json::to_cal01;
pub(crate) use number::random_u64;
pub use system::{
    APPLICATION_VERSION, fm_folder, fm_path, ip_addresses, next_cache_number, nic_addresses,
    set_application_language, set_cache_number, set_encryption_state, set_page,
    set_use_system_formats, storage_available, use_system_formats, utc_offset_secs,
};

use crate::ast::Expr;
use crate::error::{EvalError, code};
use crate::eval::{Evaluator, R, to_index};
use crate::num::{self, Num};
use crate::value::{Container, Value};

pub type EagerFn = fn(&mut Evaluator, &[Value]) -> R;
pub type LazyFn = fn(&mut Evaluator, &[Expr]) -> R;

pub enum Imp {
    /// Arguments are evaluated first; any error propagates.
    Eager(EagerFn),
    /// Receives the argument expressions (short-circuit, field references).
    Lazy(LazyFn),
    /// Arguments are evaluated first, then the clean-room `cal01` runs it.
    Cal01,
    /// cal01's evaluator runs it on the formula itself (`crate::bridge`);
    /// calc's own version, if any, only where the bridge keeps it.
    Native(Option<LazyFn>),
}

pub struct Func {
    pub name: &'static str,
    pub min: usize,
    pub max: usize,
    pub imp: Imp,
}

/// No maximum number of parameters.
pub const N: usize = usize::MAX;

const fn e(name: &'static str, min: usize, max: usize, f: EagerFn) -> Func {
    Func {
        name,
        min,
        max,
        imp: Imp::Eager(f),
    }
}

const fn c(name: &'static str, min: usize, max: usize) -> Func {
    Func {
        name,
        min,
        max,
        imp: Imp::Cal01,
    }
}

const fn n(name: &'static str, min: usize, max: usize) -> Func {
    Func {
        name,
        min,
        max,
        imp: Imp::Native(None),
    }
}

const fn n_or(name: &'static str, min: usize, max: usize, f: LazyFn) -> Func {
    Func {
        name,
        min,
        max,
        imp: Imp::Native(Some(f)),
    }
}

const fn l(name: &'static str, min: usize, max: usize, f: LazyFn) -> Func {
    Func {
        name,
        min,
        max,
        imp: Imp::Lazy(f),
    }
}

/// Every implemented function. Names listed in the reference but missing
/// here parse fine and evaluate to error 1223 (not implemented).
pub static FUNCTIONS: &[Func] = &[
    // logic
    n("If", 2, 3),
    n("Case", 2, N),
    n("Choose", 2, N),
    n("Let", 2, 2),
    n("While", 4, 4),
    n("Evaluate", 1, 2),
    n("EvaluationError", 1, 1),
    n("IsEmpty", 1, 1),
    n("IsValid", 1, 1),
    n("IsValidExpression", 1, 1),
    n("SetPrecision", 2, 2),
    n("SetRecursion", 2, 2),
    l("Get", 1, 1, get),
    // fields and repetitions
    n("GetField", 1, 1),
    n("GetFieldName", 1, 1),
    l("GetRepetition", 2, 2, get_repetition),
    l("Extend", 1, 1, extend),
    n_or("Last", 1, 1, last),
    // aggregates
    n_or("Sum", 1, N, sum),
    n_or("Average", 1, N, average),
    n_or("Count", 1, N, count),
    n("Min", 1, N),
    n("Max", 1, N),
    n_or("StDev", 1, N, stdev),
    n_or("StDevP", 1, N, stdevp),
    n_or("Variance", 1, N, variance),
    n_or("VarianceP", 1, N, variancep),
    n_or("List", 1, N, list),
    l("NPV", 2, 2, npv),
    // number
    c("Abs", 1, 1),
    c("Acos", 1, 1),
    c("Asin", 1, 1),
    c("Atan", 1, 1),
    c("Ceiling", 1, 1),
    c("Combination", 2, 2),
    c("Cos", 1, 1),
    c("Degrees", 1, 1),
    c("Div", 2, 2),
    c("Exp", 1, 1),
    c("Factorial", 1, 2),
    c("Floor", 1, 1),
    c("FV", 3, 3),
    c("Int", 1, 1),
    c("Lg", 1, 1),
    c("Ln", 1, 1),
    c("Log", 1, 1),
    c("Mod", 2, 2),
    e("Pi", 0, 0, number::pi),
    c("PMT", 3, 3),
    c("PV", 3, 3),
    c("Radians", 1, 1),
    e("Random", 0, 0, number::random),
    c("RGB", 3, 3),
    c("Round", 2, 2),
    c("Sign", 1, 1),
    c("Sin", 1, 1),
    c("Sqrt", 1, 1),
    c("Tan", 1, 1),
    c("Truncate", 2, 2),
    // text
    c("Char", 1, 1),
    c("Code", 1, 1),
    c("Exact", 2, 2),
    c("Filter", 2, 2),
    c("FilterValues", 2, 2),
    c("GetValue", 2, 2),
    c("Hiragana", 1, 1),
    c("Katakana", 1, 1),
    c("Left", 2, 2),
    c("LeftValues", 2, 2),
    c("LeftWords", 2, 2),
    c("Length", 1, 1),
    c("Lower", 1, 1),
    c("Middle", 3, 3),
    c("MiddleValues", 3, 3),
    c("MiddleWords", 3, 3),
    c("PatternCount", 2, 2),
    c("Position", 4, 4),
    c("Proper", 1, 1),
    c("Quote", 1, 1),
    c("Replace", 4, 4),
    c("Right", 2, 2),
    c("RightValues", 2, 2),
    c("RightWords", 2, 2),
    c("RomanHankaku", 1, 1),
    c("RomanZenkaku", 1, 1),
    c("SerialIncrement", 2, 2),
    c("SortValues", 1, 3),
    l("Substitute", 2, N, text::substitute),
    c("Trim", 1, 1),
    c("TrimAll", 3, 3),
    c("UniqueValues", 1, 3),
    c("Upper", 1, 1),
    c("ValueCount", 1, 1),
    c("WordCount", 1, 1),
    // styled text
    c("TextColor", 2, 2),
    c("TextColorRemove", 1, 2),
    c("TextFont", 2, 3),
    c("TextFontRemove", 1, 3),
    c("TextFormatRemove", 1, 1),
    c("TextSize", 2, 2),
    c("TextSizeRemove", 1, 2),
    c("TextStyleAdd", 2, 2),
    c("TextStyleRemove", 2, 2),
    // date and time
    e("Date", 3, 3, datetime::date),
    e("Day", 1, 1, datetime::day),
    e("DayName", 1, 1, datetime::day_name),
    c("DayNameJ", 1, 1),
    e("DayOfWeek", 1, 1, datetime::day_of_week),
    e("DayOfYear", 1, 1, datetime::day_of_year),
    e("Hour", 1, 1, datetime::hour),
    e("Minute", 1, 1, datetime::minute),
    e("Month", 1, 1, datetime::month),
    e("MonthName", 1, 1, datetime::month_name),
    e("Seconds", 1, 1, datetime::seconds),
    e("Time", 3, 3, datetime::time),
    e("Timestamp", 2, 2, datetime::timestamp),
    e("WeekOfYear", 1, 1, datetime::week_of_year),
    e("WeekOfYearFiscal", 2, 2, datetime::week_of_year_fiscal),
    e("Year", 1, 1, datetime::year),
    // conversion
    c("GetAsBoolean", 1, 1),
    e("GetAsDate", 1, 1, datetime::get_as_date),
    c("GetAsNumber", 1, 1),
    c("GetAsText", 1, 1),
    e("GetAsTime", 1, 1, datetime::get_as_time),
    e("GetAsTimestamp", 1, 1, datetime::get_as_timestamp),
    c("GetAsURLEncoded", 1, 1),
    // encoding and crypto
    c("Base64Decode", 1, 2),
    c("Base64Encode", 1, 1),
    c("Base64EncodeRFC", 2, 2),
    c("HexDecode", 1, 2),
    c("HexEncode", 1, 1),
    c("CryptDigest", 2, 2),
    e("CryptAuthCode", 3, 3, encode::crypt_auth_code),
    c("TextEncode", 3, 3),
    c("TextDecode", 2, 2),
    // JSON
    l("JSONSetElement", 2, N, json::set_element),
    e("JSONGetElement", 2, 2, json::get_element),
    e("JSONGetElementType", 2, 2, json::get_element_type),
    e("JSONDeleteElement", 2, 2, json::delete_element),
    e("JSONListKeys", 2, 2, json::list_keys),
    e("JSONListValues", 2, 2, json::list_values),
    e("JSONFormatElements", 1, 1, json::format_elements),
    e("JSONMakeArray", 3, 3, json::make_array),
    e("JSONParse", 1, 1, json::json_parse),
    e("JSONParsedState", 1, 1, json::json_parsed_state),
    c("JSONValueExists", 3, 3),
    c("JSONValueCount", 3, 3),
    c("JSONAnyValuesExist", 3, 3),
    c("JSONRemoveValues", 3, 4),
    c("JSONUniqueValues", 2, 3),
    // styled text as HTML/SVG
    c("GetAsCSS", 1, 1),
    c("GetAsSVG", 1, 1),
    // Japanese
    c("KanaHankaku", 1, 1),
    c("KanaZenkaku", 1, 1),
    c("KanjiNumeral", 1, 1),
    c("NumToJText", 3, 3),
    c("YearName", 2, 2),
    c("MonthNameJ", 1, 1),
    // encryption and signatures
    e("CryptEncrypt", 2, 2, crypt::crypt_encrypt),
    e("CryptDecrypt", 2, 2, crypt::crypt_decrypt),
    e("CryptEncryptBase64", 2, 2, crypt::crypt_encrypt_base64),
    e("CryptDecryptBase64", 2, 2, crypt::crypt_decrypt_base64),
    e(
        "CryptGenerateSignature",
        4,
        4,
        crypt::crypt_generate_signature,
    ),
    e("CryptVerifySignature", 4, 4, crypt::crypt_verify_signature),
    // SQL
    e("ExecuteSQL", 3, N, sql::execute_sql),
    e("ExecuteSQLe", 3, N, sql::execute_sql_e),
    // design (schema through Context::schema; `c` ones on cal01::design)
    c("BaseTableComment", 2, 2),
    // SCH-05: the files a script opened through a data source too.
    c("DatabaseNames", 0, 0),
    // SCH-05 v1.2: every open file's windows, or one file's.
    c("WindowNames", 0, 1),
    c("BaseTableIDs", 1, 1),
    c("BaseTableNames", 1, 1),
    e("FieldAnnotation", 2, 2, design::field_annotation),
    c("FieldBounds", 3, 3),
    c("FieldComment", 2, 2),
    e("FieldDisplayNames", 2, 2, design::field_display_names),
    c("FieldIDs", 2, 2),
    c("FieldNames", 2, 2),
    c("FieldRepetitions", 3, 3),
    c("FieldStyle", 3, 3),
    c("FieldType", 2, 2),
    l("GetBaseTableName", 1, 1, design::get_base_table_name),
    e("GetFieldsOnLayout", 1, 1, design::get_fields_on_layout),
    e("GetNextSerialValue", 2, 2, design::get_next_serial_value),
    e("GetTableDDL", 2, 2, design::get_table_ddl),
    c("LayoutIDs", 1, 1),
    c("LayoutNames", 1, 1),
    e("LayoutObjectNames", 2, 2, design::layout_object_names),
    e("RelationInfo", 2, 2, design::relation_info),
    c("ScriptIDs", 1, 1),
    c("ScriptNames", 1, 1),
    c("TableIDs", 1, 1),
    c("TableNames", 1, 1),
    c("ValueListIDs", 1, 1),
    c("ValueListItems", 2, 2),
    c("ValueListNames", 1, 1),
    // records (through Context)
    n("GetNthRecord", 2, 2),
    l("GetSummary", 2, 2, design::get_summary),
    n("Lookup", 1, 2),
    n("LookupNext", 2, 2),
    n("GetRecordIDsFromFoundSet", 1, 2),
    e("Self", 0, 0, design::self_),
    l("Status", 1, 1, design::status),
    // containers, embeddings and paths
    e("GetContainerAttribute", 2, 2, host::get_container_attribute),
    e("GetHeight", 1, 1, host::get_height),
    e("GetWidth", 1, 1, host::get_width),
    e("VerifyContainer", 1, 1, host::verify_container),
    e("CosineSimilarity", 2, 2, host::cosine_similarity),
    e("AddEmbeddings", 2, 2, host::add_embeddings),
    e("SubtractEmbeddings", 2, 2, host::subtract_embeddings),
    e("NormalizeEmbedding", 1, 2, host::normalize_embedding),
    e("GetEmbeddingAsText", 1, 1, host::get_embedding_as_text),
    e("GetEmbeddingAsFile", 1, 2, host::get_embedding_as_file),
    c("ConvertFromFileMakerPath", 2, 2),
    c("ConvertToFileMakerPath", 2, 2),
    // platform and services: the Mobile ones (CAL-22, desktop) and
    // Furigana are cal01's, the rest Context::host_function's ("not
    // available" by default)
    c("Location", 1, 2),
    c("LocationValues", 1, 2),
    c("GetSensor", 1, 2),
    c("RangeBeacons", 1, 4),
    c("Furigana", 1, 2),
    e("GetLiveText", 2, 2, host::get_live_text),
    e("GetLiveTextAsJSON", 2, 2, host::get_live_text_as_json),
    c("ReadQRCode", 1, 1),
    e("GetTextFromPDF", 1, 1, host::get_text_from_pdf),
    e("GetThumbnail", 3, 3, host::get_thumbnail),
    c("GetAVPlayerAttribute", 1, 2),
    e("GetAddonInfo", 1, 1, host::get_addon_info),
    e("GetPersistentData", 2, 2, host::get_persistent_data),
    e(
        "ListPersistentDataIDs",
        1,
        1,
        host::list_persistent_data_ids,
    ),
    e(
        "GetLayoutObjectAttribute",
        2,
        4,
        host::get_layout_object_attribute,
    ),
    e(
        "GetLayoutObjectOwnerInfo",
        1,
        1,
        host::get_layout_object_owner_info,
    ),
    e("GetEmbedding", 3, 3, host::get_embedding),
    e("GetTokenCount", 1, 1, host::get_token_count),
    e("ComputeModel", 1, N, host::compute_model),
    e("PredictFromModel", 2, 2, host::predict_from_model),
    e("GetModelAttributes", 1, 1, host::get_model_attributes),
    e("GetRAGSpaceInfo", 1, 2, host::get_rag_space_info),
];

/// The function signatures extracted from FileMaker Pro 26.
pub const REFERENCE: &str = include_str!("../../../../docs/reference/functions.txt");
/// The `Get()` flags extracted from FileMaker Pro 26.
pub const GET_REFERENCE: &str = include_str!("../../../../docs/reference/get_functions.txt");

/// Name part of a reference line: `Left ( text ; n )` -> `Left`.
pub fn reference_name(line: &str) -> &str {
    line.split(|c: char| c == '(' || c.is_whitespace())
        .next()
        .unwrap_or("")
}

pub fn lookup(name: &str) -> Option<&'static Func> {
    // The canonical name (what cal01's parser gives) by hash; any other
    // spelling by a scan.
    static BY_NAME: std::sync::OnceLock<std::collections::HashMap<&'static str, usize>> =
        std::sync::OnceLock::new();
    let map = BY_NAME.get_or_init(|| {
        FUNCTIONS
            .iter()
            .enumerate()
            .map(|(i, f)| (f.name, i))
            .collect()
    });
    match map.get(name) {
        Some(&i) => Some(&FUNCTIONS[i]),
        None => FUNCTIONS.iter().find(|f| f.name.eq_ignore_ascii_case(name)),
    }
}

/// A function calc evaluates beyond cal01's own, for the parser: its
/// name and parameter counts. A reference function not implemented takes
/// any count (error 1223 when evaluated).
pub fn signature(name: &str) -> Option<(&'static str, usize, usize)> {
    if let Some(f) = lookup(name) {
        return Some((f.name, f.min, f.max));
    }
    REFERENCE
        .lines()
        .map(reference_name)
        .find(|n| n.eq_ignore_ascii_case(name))
        .map(|n| (n, 0, N))
}

/// The canonical name of a `Get` parameter of FileMaker Pro 26.
pub fn get_parameter(flag: &str) -> Option<&'static str> {
    GET_REFERENCE
        .lines()
        .map(|l| {
            l.trim()
                .trim_start_matches("Get")
                .trim()
                .trim_start_matches('(')
                .trim_end_matches(')')
                .trim()
        })
        .find(|k| k.eq_ignore_ascii_case(flag) && *k != "flag")
}

/// Whether `name` is a FileMaker function (implemented or not).
pub fn exists(name: &str) -> bool {
    lookup(name).is_some()
        || REFERENCE
            .lines()
            .any(|l| reference_name(l).eq_ignore_ascii_case(name))
}

pub fn call(ev: &mut Evaluator, name: &str, args: &[Expr]) -> R {
    let Some(f) = lookup(name) else {
        let known = REFERENCE
            .lines()
            .any(|l| reference_name(l).eq_ignore_ascii_case(name));
        return Err(if known {
            EvalError::new(
                code::NOT_IMPLEMENTED,
                format!("function {name} is not implemented yet"),
            )
        } else {
            EvalError::new(
                code::NO_SUCH_FUNCTION,
                format!("function {name} does not exist"),
            )
        });
    };
    if args.is_empty() && f.min > 0 {
        return Err(EvalError::new(
            code::OPERAND_EXPECTED,
            format!("{} ( ) needs a parameter", f.name),
        ));
    }
    if args.len() < f.min {
        return Err(EvalError::new(
            code::TOO_FEW_PARAMS,
            format!("too few parameters in {}", f.name),
        ));
    }
    if args.len() > f.max {
        return Err(EvalError::new(
            code::TOO_MANY_PARAMS,
            format!("too many parameters in {}", f.name),
        ));
    }
    let r = match f.imp {
        Imp::Lazy(g) => g(ev, args),
        Imp::Eager(g) => {
            let vals = args
                .iter()
                .map(|a| ev.eval(a))
                .collect::<Result<Vec<_>, _>>()?;
            g(ev, &vals)
        }
        Imp::Native(Some(g)) => g(ev, args),
        Imp::Native(None) => unreachable_native(f.name),
        Imp::Cal01 => {
            let vals = args
                .iter()
                .map(|a| ev.eval(a))
                .collect::<Result<Vec<_>, _>>()?;
            cal01(ev, f.name, &vals)
        }
    };
    // Design functions answer a missing file, table, layout, field or
    // value list with empty text, not an error.
    match r {
        Err(e)
            if EMPTY_WHEN_MISSING.contains(&f.name)
                && matches!(
                    e.code,
                    code::FILE_MISSING
                        | code::FIELD_MISSING
                        | code::LAYOUT_MISSING
                        | code::TABLE_MISSING
                ) =>
        {
            Ok(Value::empty())
        }
        r => r,
    }
}

/// `name` on cal01, in the calculation's locale and precision.
fn cal01(ev: &mut Evaluator, name: &str, a: &[Value]) -> R {
    if cal01::design::FUNCTIONS.iter().any(|(n, _)| *n == name) {
        return sql::design(ev, name, a);
    }
    let loc = crate::value::current_locale();
    let mut args: Vec<cal01::Value> = a.iter().map(json::to_cal01).collect();
    // UniqueValues and SortValues with no `locale` use the file's language
    // (cal01 takes English), as calc did.
    if matches!(name, "UniqueValues" | "SortValues") && a.get(2).is_none_or(Value::is_empty) {
        let lang = crate::collate::file_language(loc).name().to_string();
        if args.len() < 2 {
            args.push(cal01::Value::number(num::int(1)));
        }
        args.truncate(2);
        args.push(cal01::Value::Text(lang));
    }
    let out = cal01::call_outcome(name, &args, loc, ev.prec);
    if out.result.is_ok() && out.error != 0 {
        ev.sticky.get_or_insert(EvalError::new(out.error, name));
    }
    match out.result {
        Ok(v) => Ok(from_cal01(v, loc)),
        Err(c) => Err(EvalError::new(c, name)),
    }
}

/// A cal01 value as this engine's: numbers, containers and styled text
/// keep their kind, anything else is its text in `loc`.
pub fn from_cal01(v: cal01::Value, loc: crate::Locale) -> Value {
    match v {
        cal01::Value::Number(Some(n)) => Value::Number(n),
        cal01::Value::Container { name, bytes } => Value::Container(Container {
            name,
            data: bytes,
            ..Default::default()
        }),
        cal01::Value::Styled(runs) => Value::Styled {
            text: runs.iter().map(|r| r.text.as_str()).collect(),
            runs,
        },
        v => Value::Text(v.to_text(loc)),
    }
}

/// `Get ( param )` answered by cal01 (CAL-32, CAL-34, CAL-37): its result
/// type and its value without a host, `host` giving the machine's and the
/// window's values. `None` when cal01 does not know `param`.
pub fn cal01_get(param: &str, host: &mut dyn cal01::Context) -> Option<Value> {
    let loc = crate::value::current_locale();
    let out = cal01::evaluate(&format!("Get ( {param} )"), loc, host);
    match out.result.ok()? {
        cal01::Value::Temporal(t) => crate::value::from_cal(t, loc).ok(),
        v => Some(from_cal01(v, loc)),
    }
}

const EMPTY_WHEN_MISSING: [&str; 25] = [
    "BaseTableComment",
    "BaseTableIDs",
    "BaseTableNames",
    "FieldAnnotation",
    "FieldBounds",
    "FieldComment",
    "FieldDisplayNames",
    "FieldIDs",
    "FieldNames",
    "FieldRepetitions",
    "FieldStyle",
    "FieldType",
    "GetNextSerialValue",
    "LayoutIDs",
    "LayoutNames",
    "LayoutObjectNames",
    "RelationInfo",
    "ScriptIDs",
    "ScriptNames",
    "TableIDs",
    "TableNames",
    "ValueListIDs",
    "ValueListItems",
    "ValueListNames",
    "GetFieldsOnLayout",
];

// ---- small argument helpers shared by the function modules -------------

pub(crate) fn txt(a: &[Value], i: usize) -> String {
    a.get(i).map(Value::to_text).unwrap_or_default()
}

pub(crate) fn int(a: &[Value], i: usize) -> Result<i64, EvalError> {
    a.get(i).map(to_index).unwrap_or(Ok(0))
}

// ---- logic ----------------------------------------------------------------

/// Records an error a function absorbs (the first one wins): FileMaker
/// goes on with "?" for the failed value. Missing fields and tables (what
/// FileMaker finds before evaluating) and the limits are not absorbed.
fn absorb(ev: &mut Evaluator, e: EvalError) -> R {
    if matches!(e.code, code::FIELD_MISSING | code::TABLE_MISSING) {
        return Err(e);
    }
    ev.sticky.get_or_insert(e);
    Ok(Value::empty())
}

fn get(ev: &mut Evaluator, a: &[Expr]) -> R {
    let Expr::Field {
        table: None,
        name: flag,
        rep: None,
    } = &a[0]
    else {
        return Err(EvalError::new(code::BAD_GET_PARAM, "invalid Get parameter"));
    };
    let Some(canonical) = get_parameter(flag) else {
        return Err(EvalError::new(
            code::BAD_GET_PARAM,
            format!("{flag} is not a Get parameter"),
        ));
    };
    get_value(&mut *ev.ctx, canonical).ok_or_else(|| {
        EvalError::new(
            code::NOT_SUPPORTED,
            format!("Get ( {canonical} ) needs a host"),
        )
    })
}

/// `Get ( canonical )`: the host's value, else the built-in one; `None`
/// when it needs a host.
pub(crate) fn get_value(ctx: &mut dyn crate::Context, canonical: &str) -> Option<Value> {
    if let Some(v) = ctx.get(canonical) {
        return Some(v);
    }
    // LOC-01 §2.8: the system locale's elements, `Misc.Active` from the
    // state (FileLocaleElements is cal01's, CAL-39 v1.1).
    match canonical {
        "SystemLocaleElements" => Some(Value::text(
            use_system_formats().system_locale_elements(ctx.system_locale()),
        )),
        _ => datetime::builtin_get(canonical),
    }
}

// ---- fields -----------------------------------------------------------------

fn get_repetition(ev: &mut Evaluator, a: &[Expr]) -> R {
    let n = to_index(&ev.eval(&a[1])?)?;
    match &a[0] {
        Expr::Field { table, name, .. } => ev.repetition(table.as_deref(), name, n),
        // CAL-16 §2.1 v1.1: `GetRepetition ( 5 ; 1 )` is 1214.
        _ => field_alone(&a[..1]).map(|_| Value::empty()),
    }
}

fn extend(ev: &mut Evaluator, a: &[Expr]) -> R {
    field_alone(a)?;
    match &a[0] {
        Expr::Field {
            table,
            name,
            rep: None,
        } if table.is_some() || ev.local(name).is_none() => ev.ctx.extended(table.as_deref(), name),
        e => ev.eval(e),
    }
}

fn last(ev: &mut Evaluator, a: &[Expr]) -> R {
    field_alone(a)?;
    let vals = expand(ev, &a[0])?;
    Ok(vals
        .into_iter()
        .rev()
        .find(|v| !v.is_empty())
        .unwrap_or_else(Value::empty))
}

// ---- aggregates ---------------------------------------------------------------

/// A bare field reference stands for all its values (related records or
/// repetitions); any other expression for its single value.
fn expand(ev: &mut Evaluator, e: &Expr) -> Result<Vec<Value>, EvalError> {
    match e {
        Expr::Field {
            table,
            name,
            rep: None,
        } => {
            // A Let variable or constant shadows the field.
            if let Some(v) = table.is_none().then(|| ev.local(name)).flatten() {
                return Ok(vec![v]);
            }
            ev.ctx.field_values(table.as_deref(), name)
        }
        e => Ok(vec![ev.eval(e)?]),
    }
}

/// An aggregate given a single value that is not a field: error 1214.
fn field_alone(a: &[Expr]) -> Result<(), EvalError> {
    match a {
        [Expr::Field { .. }] => Ok(()),
        [_] => Err(EvalError::new(
            code::FIELD_ALONE_NEEDED,
            "a field alone is needed here",
        )),
        _ => Ok(()),
    }
}

/// The values of an aggregate's arguments. One that fails is left out,
/// its error kept for EvaluationError (`Sum ( 1 ; 1/0 )` is 1, error 15).
fn values(ev: &mut Evaluator, a: &[Expr]) -> Result<Vec<Value>, EvalError> {
    Ok(values_or_errors(ev, a)?.into_iter().flatten().collect())
}

/// [`values`] with `None` for each argument that failed.
fn values_or_errors(ev: &mut Evaluator, a: &[Expr]) -> Result<Vec<Option<Value>>, EvalError> {
    Ok(tagged_values(ev, a)?.into_iter().map(|(v, _)| v).collect())
}

/// [`values_or_errors`], each value with whether a field reference gave it.
fn tagged_values(ev: &mut Evaluator, a: &[Expr]) -> Result<Vec<(Option<Value>, bool)>, EvalError> {
    field_alone(a)?;
    let mut out = Vec::new();
    for e in a {
        let whole;
        let e = match e {
            // CAL-16 §2.1 v1.3: a lone `field[n]` is the whole field.
            Expr::Field { table, name, .. } if a.len() == 1 => {
                whole = Expr::Field {
                    table: table.clone(),
                    name: name.clone(),
                    rep: None,
                };
                &whole
            }
            e => e,
        };
        let field = matches!(e, Expr::Field { table, name, rep: None }
            if table.is_some() || ev.local(name).is_none());
        match expand(ev, e) {
            Ok(v) => out.extend(v.into_iter().map(|v| (Some(v), field))),
            Err(e) => {
                absorb(ev, e)?;
                out.push((None, false));
            }
        }
    }
    Ok(out)
}

fn numbers(ev: &mut Evaluator, a: &[Expr]) -> Result<Vec<Num>, EvalError> {
    Ok(values(ev, a)?.iter().filter_map(Value::to_num).collect())
}

fn sum(ev: &mut Evaluator, a: &[Expr]) -> R {
    Ok(Value::num(num::sum(&numbers(ev, a)?)?))
}

fn average(ev: &mut Evaluator, a: &[Expr]) -> R {
    let n = numbers(ev, a)?;
    if n.is_empty() {
        return Ok(Value::empty());
    }
    let total = num::sum(&n)?;
    Ok(Value::Number(num::div(
        &total,
        &num::int(n.len() as i64),
        &ev.prec,
    )?))
}

fn count(ev: &mut Evaluator, a: &[Expr]) -> R {
    Ok(Value::int(
        values(ev, a)?.iter().filter(|v| !v.is_empty()).count() as i64,
    ))
}

/// Sum of squared deviations / (n - sample).
fn var(ev: &mut Evaluator, a: &[Expr], sample: bool, root: bool) -> Result<Option<Num>, EvalError> {
    let n = numbers(ev, a)?;
    let count = n.len() as i64 - sample as i64;
    if n.is_empty() {
        return Ok(None);
    }
    // One value (CAL-16 §2.1 v1.1): StDevP 0, StDev, Variance and VarianceP
    // `?` (code unobserved, taken as 1/0's).
    if n.len() == 1 && (sample || !root) {
        return Err(EvalError::new(code::DIVIDE_BY_ZERO, "one value only"));
    }
    if count <= 0 {
        return Ok(Some(num::int(0)));
    }
    let w = ev.prec;
    let mean = num::div(&num::sum(&n)?, &num::int(n.len() as i64), &w)?;
    let squares = n
        .iter()
        .map(|x| num::sub(x, &mean).and_then(|d| num::mul(&d, &d)))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(Some(num::div(&num::sum(&squares)?, &num::int(count), &w)?))
}

fn variance_like(ev: &mut Evaluator, a: &[Expr], sample: bool, root: bool) -> R {
    let p = ev.prec;
    match var(ev, a, sample, root)? {
        None => Ok(Value::empty()),
        Some(v) if root => v.sqrt(&p).map(Value::Number).map_err(num::err),
        Some(v) => Ok(Value::Number(v)),
    }
}

fn stdev(ev: &mut Evaluator, a: &[Expr]) -> R {
    variance_like(ev, a, true, true)
}

fn stdevp(ev: &mut Evaluator, a: &[Expr]) -> R {
    variance_like(ev, a, false, true)
}

fn variance(ev: &mut Evaluator, a: &[Expr]) -> R {
    variance_like(ev, a, true, false)
}

fn variancep(ev: &mut Evaluator, a: &[Expr]) -> R {
    variance_like(ev, a, false, false)
}

/// An argument that fails is listed as "?" (`List ( 1 ; 1/0 ; 2 )`).
fn list(ev: &mut Evaluator, a: &[Expr]) -> R {
    let vals = values_or_errors(ev, a)?;
    let parts: Vec<String> = vals
        .iter()
        .map(|v| v.as_ref().map_or_else(|| "?".into(), Value::to_text))
        .filter(|v| !v.is_empty())
        .collect();
    Ok(Value::Text(parts.join("\r")))
}

/// Sum of payment_i / (1 + rate)^i, i starting at 1.
/// NPV over the payments' repetitions, on cal01 (CAL-14).
fn npv(ev: &mut Evaluator, a: &[Expr]) -> R {
    field_alone(&a[..1])?;
    let mut args = expand(ev, &a[0])?;
    args.push(ev.eval(&a[1])?);
    cal01(ev, "NPV", &args)
}

// ---- conversion ----------------------------------------------------------------

/// A function cal01's evaluator runs: never handed to calc
/// ([`crate::bridge`] keeps it unless its parameter count is wrong, which
/// [`call`] reports first).
fn unreachable_native(name: &str) -> R {
    Err(EvalError::new(
        code::GENERIC,
        format!("{name} is evaluated by cal01"),
    ))
}
