//! Execute FileMaker Data API on the current file (SCR-25 v1.0 §2.1): a
//! JSON request in, `{"response":{…},"messages":[{"code":"n","message":…}]}`
//! out, with no spaces, the keys in FileMaker's order. Actions: `read`
//! (all records, `recordId`, `query` with omit requests and related
//! fields, `sort`, `offset`, `limit`, `layout.response`, `portal`,
//! `offset.<portal>`, `limit.<portal>`), `metaData` (the layout's fields,
//! a field placed twice listed twice), `create`, `update`, `delete`,
//! `duplicate` (`fieldData`; `options.entrymode` "script" skips
//! validation). `layouts` is required for every action (1708). `modId` is
//! the record's modification count; an update adds one. Dates in
//! `fieldData` are `MM/DD/YYYY`, numbers JSON numbers. FileMaker's own
//! error messages are in French (101, 102, 105), the Data API's in English.
//!
//! Not done (SCR-25 🔸): `portalData` written to a portal of the layout
//! (only a key naming no portal is checked: 102), a `modId` that does not
//! match, `version` differences, `prohibitmode`.

use serde_json::{Map, Value as Json};

use super::*;

const TABLE_MISSING: u32 = 106;
const BAD_VALUE: u32 = 1708;
const BAD_JSON: u32 = 1710;

/// The message FileMaker's Data API gives with a code (SCR-25 §2.1: the
/// application's language for FileMaker's codes, English for the Data
/// API's own).
pub fn message(code: u32) -> &'static str {
    match code {
        0 => "OK",
        3 => "Command is unavailable",
        101 => "Enregistrement manquant",
        102 => "Rubrique manquante",
        105 => "Modèle manquant",
        106 => "Table is missing",
        401 => "No records match the request",
        500..=511 => "Field value does not meet validation entry options",
        1708 => "Parameter value is invalid",
        1710 => "JSON input is not syntactically valid",
        _ => "Unknown error",
    }
}

/// A failure: its code, and the Data API's own message when it has one.
struct Fail(u32, Option<String>);

impl From<u32> for Fail {
    fn from(c: u32) -> Fail {
        Fail(c, None)
    }
}

fn bad_value(msg: impl Into<String>) -> Fail {
    Fail(BAD_VALUE, Some(msg.into()))
}

/// JSON text of a string.
fn q(s: &str) -> String {
    Json::String(s.to_string()).to_string()
}

/// A JSON object written with its keys in the order given (values are
/// JSON text).
fn obj<K: AsRef<str>>(kv: impl IntoIterator<Item = (K, String)>) -> String {
    let items: Vec<String> = kv
        .into_iter()
        .map(|(k, v)| format!("{}:{v}", q(k.as_ref())))
        .collect();
    format!("{{{}}}", items.join(","))
}

fn arr(items: impl IntoIterator<Item = String>) -> String {
    format!("[{}]", items.into_iter().collect::<Vec<_>>().join(","))
}

/// Runs a request; returns the error code, the reply text and the message.
pub fn execute(host: &mut dyn Host, file: &str, request: &str) -> (u32, String, String) {
    let (code, response, msg) = match run(host, file, request) {
        Ok(r) => (0, r, None),
        Err(Fail(c, m)) => (c, "{}".to_string(), m),
    };
    let msg = msg.unwrap_or_else(|| message(code).to_string());
    let messages = arr([obj([("code", q(&code.to_string())), ("message", q(&msg))])]);
    let out = obj([("response", response), ("messages", messages)]);
    (code, out, msg)
}

/// A field as the Data API names it: (name, occurrence, field).
type Named = (String, u32, u32);

/// A layout's fields and portals as the Data API shows them.
struct Shape {
    fields: Vec<Named>,
    /// (portal name, occurrence, its fields).
    portals: Vec<(String, u32, Vec<Named>)>,
}

fn layout<'a>(db: &'a Database, name: &str) -> Result<&'a fmp12::layouts::Layout, u32> {
    let l = db
        .layouts
        .iter()
        .find(|l| l.name == name && l.table_occurrence != 0)
        .ok_or(error::LAYOUT_MISSING)?;
    if db.layout_access(l.id) == fmp12::security::NO_ACCESS {
        return Err(engine::PRIVILEGES); // 🔸 as Go to Layout
    }
    Ok(l)
}

/// The code of a record action that made nothing: the privileges' one, or
/// `other`.
fn refused(db: &mut Database, other: u32) -> u32 {
    db.last_denied().unwrap_or(other)
}

/// Takes back record `r`, just created by the request (the last one): no
/// Delete privilege is needed.
fn uncreate(db: &mut Database, table: u32, r: usize) {
    if let Some(t) = db.tables.iter_mut().find(|t| t.id == table) {
        t.records.truncate(r);
    }
}

fn to_name(db: &Database, to: u32) -> String {
    db.occurrences
        .iter()
        .find(|o| o.id == to)
        .map(|o| o.name.clone())
        .unwrap_or_default()
}

fn shape(db: &Database, l: &fmp12::layouts::Layout) -> Shape {
    let home = (l.table_occurrence & 0xFFF) as u32;
    let field_of = |o: &fmp12::layouts::LayoutObject, qualify: bool| {
        let (to, f, rep) = o.field?;
        let to = (to & 0xFFF) as u32;
        if rep > 1 {
            return None;
        }
        let name = db.table_of(to)?.field(f as u32)?.name.clone();
        let name = if qualify || to != home {
            format!("{}::{name}", to_name(db, to))
        } else {
            name
        };
        Some((name, to, f as u32))
    };
    let mut s = Shape {
        fields: Vec::new(),
        portals: Vec::new(),
    };
    let portals: Vec<&fmp12::layouts::LayoutObject> =
        l.objects.iter().filter(|o| o.portal.is_some()).collect();
    for o in &l.objects {
        let in_portal = o.parent.is_some_and(|p| portals.iter().any(|x| x.id == p));
        if !in_portal && let Some(f) = field_of(o, false).filter(|f| !s.fields.contains(f)) {
            s.fields.push(f);
        }
    }
    for p in portals {
        let Some((to, ..)) = p.portal else { continue };
        let to = (to & 0xFFF) as u32;
        let name = if p.name.is_empty() {
            to_name(db, to)
        } else {
            p.name.clone()
        };
        let fields = l
            .objects
            .iter()
            .filter(|o| o.parent == Some(p.id))
            .filter_map(|o| field_of(o, true))
            .collect();
        s.portals.push((name, to, fields));
    }
    s
}

/// A field's value as the Data API gives it: numbers as JSON numbers,
/// containers as their file name, the rest as text.
fn json_value(db: &Database, table: u32, record: usize, field: u32) -> Json {
    let v = db
        .shown_value(table, record, field, 1, None)
        .unwrap_or_else(Value::empty);
    let dt = db
        .table(table)
        .and_then(|t| t.field(field))
        .map(|f| f.data_type);
    match (dt, &v) {
        (_, Value::Container(c)) => Json::String(c.name.clone()),
        // SCR-25 §2.1: `MM/DD/YYYY`, whatever the file's format.
        (Some(fmp12::schema::DataType::Date), Value::Date(d)) => {
            let (y, m, d) = calc::value::civil(*d);
            Json::String(format!("{m:02}/{d:02}/{y:04}"))
        }
        (Some(fmp12::schema::DataType::Number), _) => {
            let t = v.to_text();
            match serde_json::from_str::<Json>(&t) {
                Ok(n @ Json::Number(_)) => n,
                _ => Json::String(t),
            }
        }
        _ => Json::String(v.to_text()),
    }
}

fn record_id(db: &Database, table: u32, r: usize) -> String {
    db.table(table)
        .and_then(|t| t.records.get(r))
        .map_or(String::new(), |x| x.id.to_string())
}

/// `modId`: the record's modification count (SCR-25 §2.1).
fn mod_id(db: &Database, table: u32, r: usize) -> String {
    db.table(table)
        .and_then(|t| t.records.get(r))
        .map_or(String::new(), |x| x.modifications.to_string())
}

/// A number in the request: JSON number or numeric text.
fn number(j: &Json, key: &str, default: usize) -> Result<usize, u32> {
    match j.get(key) {
        None | Some(Json::Null) => Ok(default),
        Some(Json::Number(n)) => n.as_u64().map(|n| n as usize).ok_or(BAD_VALUE),
        Some(Json::String(s)) => s.trim().parse().map_err(|_| BAD_VALUE),
        _ => Err(BAD_VALUE),
    }
}

/// The text of a JSON value as a criterion or field value.
fn text(j: &Json) -> String {
    match j {
        Json::String(s) => s.clone(),
        Json::Null => String::new(),
        j => j.to_string(),
    }
}

/// A field name of a request: `Field` of the layout's table or
/// `Occurrence::Field`; (occurrence, field).
fn field_ref(db: &Database, home: u32, name: &str) -> Result<(u32, u32), u32> {
    let (to, fname) = match name.split_once("::") {
        Some((t, f)) => (
            db.occurrences
                .iter()
                .find(|o| o.name == t)
                .map(|o| o.id)
                .ok_or(error::FIELD_MISSING)?,
            f,
        ),
        None => (home, name),
    };
    let f = db
        .table_of(to)
        .and_then(|t| t.field_by_name(fname))
        .ok_or(error::FIELD_MISSING)?;
    Ok((to, f.id))
}

/// A request's value: a JSON object, or text holding one (`query` and
/// `sort` are often passed as text).
fn object_or_text(j: Option<&Json>) -> Result<Option<Json>, u32> {
    match j {
        None | Some(Json::Null) => Ok(None),
        Some(Json::String(s)) if s.trim().is_empty() => Ok(None),
        Some(Json::String(s)) => serde_json::from_str(s).map(Some).map_err(|_| BAD_JSON),
        Some(j) => Ok(Some(j.clone())),
    }
}

/// 1710's message: the byte offset where the JSON goes wrong.
fn json_error(request: &str, e: &serde_json::Error) -> Fail {
    let line = e.line().saturating_sub(1);
    let offset: usize = request
        .split('\n')
        .take(line)
        .map(|l| l.len() + 1)
        .sum::<usize>()
        + e.column().saturating_sub(1);
    Fail(BAD_JSON, Some(format!("Invalid value at offset {offset}")))
}

fn run(host: &mut dyn Host, file: &str, request: &str) -> Result<String, Fail> {
    let req: Json = serde_json::from_str(request).map_err(|e| json_error(request, &e))?;
    if !req.is_object() {
        return Err(Fail(BAD_JSON, Some("Invalid value at offset 0".into())));
    }
    let action = match req.get("action") {
        None => "read".to_string(),
        Some(Json::String(a)) => a.clone(),
        Some(a) => return Err(bad_value(format!("Unknown action ({a})"))),
    };
    let known = [
        "read",
        "metaData",
        "create",
        "update",
        "delete",
        "duplicate",
    ];
    let Some(action) = known.iter().find(|k| k.eq_ignore_ascii_case(&action)) else {
        return Err(bad_value(format!("Unknown action ({action})")));
    };
    let lname = match req.get("layouts") {
        Some(Json::String(s)) if !s.is_empty() => s.clone(),
        _ => return Err(bad_value("Layout name required")),
    };
    let db = host.db();
    let l = layout(db, &lname)?.clone();
    let l = &l;
    let home = (l.table_occurrence & 0xFFF) as u32;
    let table = db.table_of(home).ok_or(TABLE_MISSING)?.id;
    if !matches!(*action, "read" | "metaData") && db.foreign(table).is_some() {
        return Err(engine::RECORD_DENIED.into());
    }
    let by_id = |db: &Database| -> Result<usize, u32> {
        let id = text(req.get("recordId").ok_or(error::RECORD_MISSING)?);
        let id: u32 = id.trim().parse().map_err(|_| BAD_VALUE)?;
        db.table(table)
            .and_then(|t| t.records.iter().position(|r| r.id == id))
            .ok_or(error::RECORD_MISSING)
    };
    match *action {
        "read" => Ok(read(db, file, &req, l, home, table)?),
        "metaData" => Ok(metadata(db, l, home)),
        "create" | "update" => {
            let fields = match req.get("fieldData") {
                Some(Json::Object(m)) => m.clone(),
                None => Map::new(),
                _ => return Err(BAD_VALUE.into()),
            };
            // §2.1: `modId` from 1; 🔸 one that does not match.
            if *action == "update"
                && let Some(m) = req.get("modId")
                && !text(m).trim().parse::<u64>().is_ok_and(|n| n >= 1)
            {
                return Err(bad_value(
                    "Value must be an integer with a value of 1 through 72624976668147839",
                ));
            }
            let mut values = Vec::new();
            for (k, v) in &fields {
                let (to, f) = field_ref(db, home, k)?;
                if to != home {
                    return Err(error::FIELD_MISSING.into()); // ponytail: related fields not written
                }
                values.push((engine::rep_key(f, 1), text(v)));
            }
            let (r, created) = if *action == "create" {
                match db.new_record(table) {
                    Some(r) => (r, true),
                    None => return Err(refused(db, TABLE_MISSING).into()),
                }
            } else {
                (by_id(db)?, false)
            };
            // §2.1: a `portalData` key naming no portal of the layout fails
            // the whole create; the record id it took is not reused.
            if let Some(Json::Object(pd)) = req.get("portalData") {
                let sh = shape(host.db(), l);
                if pd.keys().any(|k| !sh.portals.iter().any(|p| p.0 == *k)) {
                    if created {
                        uncreate(host.db(), table, r);
                    }
                    return Err(error::FIELD_MISSING.into());
                }
            }
            let db = host.db();
            let old = db.table(table).and_then(|t| t.records.get(r)).cloned();
            db.set_values(table, r, &values);
            if let Some(code) = db.last_denied() {
                if created {
                    uncreate(db, table, r);
                }
                return Err(code.into());
            }
            let script = req
                .pointer("/options/entrymode")
                .and_then(Json::as_str)
                .is_some_and(|m| m.eq_ignore_ascii_case("script"));
            if !script {
                let bad = db.validate(table, r).first().map(|b| b.rule.code());
                if let Some(code) = bad {
                    if created {
                        uncreate(host.db(), table, r);
                    } else if let (Some(t), Some(old)) =
                        (host.db().tables.iter_mut().find(|t| t.id == table), old)
                    {
                        t.records[r] = old;
                    }
                    return Err(code.into());
                }
            }
            let db = host.db();
            if created {
                db.assign_serials(table, r, engine::When::Commit);
                return Ok(obj([
                    ("recordId", q(&record_id(db, table, r))),
                    ("modId", q("0")),
                ]));
            }
            db.commit_record(table, r);
            Ok(obj([("modId", q(&mod_id(db, table, r)))]))
        }
        "duplicate" => {
            let r = by_id(db)?;
            let Some(n) = db.duplicate_record(table, r) else {
                return Err(refused(db, error::RECORD_MISSING).into());
            };
            db.assign_serials(table, n, engine::When::Commit);
            Ok(obj([
                ("recordId", q(&record_id(db, table, n))),
                ("modId", q("0")),
            ]))
        }
        _ => {
            let r = by_id(db)?;
            delete_records(host, table, &[r]);
            match host.db().last_denied() {
                Some(code) => Err(code.into()),
                None => Ok("{}".into()),
            }
        }
    }
}

/// `metaData` (§2.1): one entry per field object of the layout, a field
/// placed twice listed twice; the portals' fields by portal.
// ponytail: `displayType` is always `editText` and `timeOfDay` false, the
// only values the spec saw; read the control style once specified.
fn metadata(db: &Database, l: &fmp12::layouts::Layout, home: u32) -> String {
    let entry = |to: u32, f: u32, name: &str| -> Option<String> {
        let fd = db.table_of(to)?.field(f)?;
        let o = fd.def.store_options();
        let b = |v: bool| v.to_string();
        let reps = engine::repetitions(fd).max(1);
        let result = match fd.data_type {
            fmp12::schema::DataType::Number => "number",
            fmp12::schema::DataType::Date => "date",
            fmp12::schema::DataType::Time => "time",
            fmp12::schema::DataType::Timestamp => "timeStamp",
            fmp12::schema::DataType::Container => "container",
            _ => "text",
        };
        let ty = match fd.kind {
            fmp12::schema::FieldKind::Calculated => "calculation",
            fmp12::schema::FieldKind::Summary => "summary",
            _ => "normal",
        };
        let max = if o.max_chars() { o.max_length() } else { 0 };
        Some(obj([
            ("name", q(name)),
            ("type", q(ty)),
            ("displayType", q("editText")),
            ("result", q(result)),
            ("global", b(o.global())),
            ("autoEnter", b(o.has_auto_enter())),
            ("fourDigitYear", b(o.four_digit_year())),
            ("maxRepeat", reps.to_string()),
            ("maxCharacters", max.to_string()),
            ("notEmpty", b(o.not_empty())),
            ("numeric", b(o.numeric_only())),
            ("timeOfDay", b(false)),
            ("repetitionStart", "1".into()),
            ("repetitionEnd", reps.to_string()),
        ]))
    };
    let portals: Vec<&fmp12::layouts::LayoutObject> =
        l.objects.iter().filter(|o| o.portal.is_some()).collect();
    let mut fields = Vec::new();
    for o in &l.objects {
        if o.parent.is_some_and(|p| portals.iter().any(|x| x.id == p)) {
            continue;
        }
        let Some((to, f, _)) = o.field else { continue };
        let to = (to & 0xFFF) as u32;
        let Some(name) = db
            .table_of(to)
            .and_then(|t| t.field(f as u32))
            .map(|x| x.name.clone())
        else {
            continue;
        };
        let name = if to == home {
            name
        } else {
            format!("{}::{name}", to_name(db, to))
        };
        fields.extend(entry(to, f as u32, &name));
    }
    let sh = shape(db, l);
    let pm = sh.portals.iter().map(|(pname, _, pf)| {
        let list = pf.iter().filter_map(|(n, to, f)| entry(*to, *f, n));
        (pname.clone(), arr(list))
    });
    obj([
        ("fieldMetaData", arr(fields)),
        ("portalMetaData", obj(pm)),
        ("table", q(&to_name(db, home))),
    ])
}

fn read(
    db: &Database,
    file: &str,
    req: &Json,
    l: &fmp12::layouts::Layout,
    home: u32,
    table: u32,
) -> Result<String, u32> {
    let total = db.table(table).map_or(0, |t| t.records.len());
    let mut found: Vec<usize> = if req.get("recordId").is_some() {
        if req.get("query").is_some() {
            return Err(BAD_VALUE);
        }
        let id: u32 = text(&req["recordId"])
            .trim()
            .parse()
            .map_err(|_| BAD_VALUE)?;
        let r = db
            .table(table)
            .and_then(|t| t.records.iter().position(|r| r.id == id))
            .ok_or(error::RECORD_MISSING)?;
        vec![r]
    } else if let Some(q) = object_or_text(req.get("query"))? {
        let Json::Array(q) = q else {
            return Err(BAD_VALUE);
        };
        let mut reqs = Vec::new();
        for item in &q {
            let Json::Object(m) = item else {
                return Err(BAD_VALUE);
            };
            let mut r = Request {
                criteria: Vec::new(),
                omit: false,
            };
            for (k, v) in m {
                if k.eq_ignore_ascii_case("omit") {
                    r.omit = text(v).eq_ignore_ascii_case("true");
                    continue;
                }
                let (to, f) = field_ref(db, home, k)?;
                let key = if to == home {
                    f
                } else {
                    engine::related_key(to, f)
                };
                r.criteria.push((key, text(v)));
            }
            reqs.push(r);
        }
        engine::find_from(db, home, &reqs).map_err(|e| u32::from(e.code()))?
    } else {
        (0..total).collect()
    };
    if let Some(sort) = object_or_text(req.get("sort"))? {
        let Json::Array(sort) = sort else {
            return Err(BAD_VALUE);
        };
        let mut keys = Vec::new();
        for k in &sort {
            let name = k.get("fieldName").map(text).ok_or(BAD_VALUE)?;
            let (to, f) = field_ref(db, home, &name)?;
            if to != home {
                return Err(BAD_VALUE);
            }
            let order = match k.get("sortOrder").map(text).as_deref() {
                None | Some("ascend") => engine::Order::Ascending,
                Some("descend") => engine::Order::Descending,
                Some(_) => return Err(BAD_VALUE),
            };
            keys.push((f, order));
        }
        engine::sort(db, table, &mut found, &keys);
    }
    let offset = number(req, "offset", 1)?.max(1);
    let limit = number(req, "limit", 100)?;
    let out_layout = match req.get("layout.response").map(text) {
        Some(n) if !n.is_empty() => layout(db, &n)?,
        _ => l,
    };
    let sh = shape(db, out_layout);
    let wanted: Option<Vec<String>> = match object_or_text(req.get("portal"))? {
        Some(Json::Array(a)) => Some(a.iter().map(text).collect()),
        Some(_) => return Err(BAD_VALUE),
        None => None,
    };
    let mut data = Vec::new();
    for &r in found.iter().skip(offset - 1).take(limit) {
        let mut fd = Vec::new();
        for (name, to, f) in &sh.fields {
            let v = if *to == home {
                json_value(db, table, r, *f)
            } else {
                match (db.table_of(*to), db.related(home, r, *to).first()) {
                    (Some(t), Some(&x)) => json_value(db, t.id, x, *f),
                    _ => Json::String(String::new()),
                }
            };
            fd.push((name.clone(), v.to_string()));
        }
        let mut pd = Vec::new();
        for (pname, to, fields) in &sh.portals {
            if wanted.as_ref().is_some_and(|w| !w.contains(pname)) {
                continue;
            }
            let Some(pt) = db.table_of(*to).map(|t| t.id) else {
                continue;
            };
            let po = number(req, &format!("offset.{pname}"), 1)?.max(1);
            let pl = number(req, &format!("limit.{pname}"), 50)?;
            let rows: Vec<String> = db
                .related(home, r, *to)
                .into_iter()
                .skip(po - 1)
                .take(pl)
                .map(|x| {
                    let mut row = vec![("recordId".to_string(), q(&record_id(db, pt, x)))];
                    for (n, _, f) in fields {
                        row.push((n.clone(), json_value(db, pt, x, *f).to_string()));
                    }
                    row.push(("modId".into(), q(&mod_id(db, pt, x))));
                    obj(row)
                })
                .collect();
            pd.push((pname.clone(), arr(rows)));
        }
        data.push(obj([
            ("fieldData", obj(fd)),
            ("portalData", obj(pd)),
            ("recordId", q(&record_id(db, table, r))),
            ("modId", q(&mod_id(db, table, r))),
        ]));
    }
    let n = data.len();
    let info = obj([
        ("database", q(file)),
        ("layout", q(&l.name)),
        ("table", q(&to_name(db, home))),
        ("totalRecordCount", total.to_string()),
        ("foundCount", found.len().to_string()),
        ("returnedCount", n.to_string()),
    ]);
    Ok(obj([("dataInfo", info), ("data", arr(data))]))
}
