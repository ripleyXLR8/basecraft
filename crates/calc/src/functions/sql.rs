//! ExecuteSQL / ExecuteSQLe on the clean-room `cal01::sql` (CAL-41a,
//! CAL-41b), and the CAL-20 design functions on `cal01::design`. This
//! module only adapts the host: tables come from
//! [`Context::rows`](crate::Context::rows), typed by the schema's fields,
//! and the design from [`Context::schema`](crate::Context::schema).

use std::cell::RefCell;
use std::sync::Arc;

use super::builtin_get;
use super::json::to_cal01;
use crate::Context;
use crate::error::EvalError;
use crate::eval::{Evaluator, R};
use crate::schema::{DataType, LayoutObject, Schema, Storage};
use crate::value::{Value, current_locale};
use cal01::design::{self as d, Design};

fn type_name(t: DataType) -> &'static str {
    match t {
        DataType::Text => "Text",
        DataType::Number => "Number",
        DataType::Date => "Date",
        DataType::Time => "Time",
        DataType::Timestamp => "Timestamp",
        DataType::Container => "Container",
    }
}

/// The schema as cal01's design functions and system tables read it.
pub(super) struct SchemaDesign {
    schema: Arc<Schema>,
    file: String,
    /// The current occurrence's id.
    current: Option<u32>,
}

/// A layout object of a layout on occurrence `to`, its field as ids.
/// The object's kind is not known, so LayoutObjectNames stays in calc.
fn object(s: &Schema, o: &LayoutObject, to: &str) -> d::LayoutObject {
    let style = if o.style.is_empty() {
        "Standard"
    } else {
        &o.style
    };
    d::LayoutObject {
        name: o.name.clone(),
        field: o
            .field
            .as_deref()
            .and_then(|f| s.field(f, Some(to)))
            .map(|(o, f)| (o.id as u32, f.id as u32)),
        container: o.is_group,
        children: o.children.iter().map(|c| object(s, c, to)).collect(),
        bounds: o.bounds.map(|x| x.round() as i64),
        rotation: o.rotation.round() as i64,
        repetitions: o.repetitions_shown.max(1),
        vertical: o.vertical,
        // FieldStyle names the value list after the style.
        style: if o.value_list.is_empty() {
            style.to_string()
        } else {
            format!("{style} {}", o.value_list)
        },
        ..Default::default()
    }
}

/// The current file's design, named by `Get ( FileName )`.
pub(super) fn schema_design(ctx: &mut dyn Context) -> Option<SchemaDesign> {
    let schema = ctx.schema("")?;
    let file = ctx
        .get("FileName")
        .map(|v| v.to_text())
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| schema.file.clone());
    let current = ctx
        .current_occurrence()
        .and_then(|n| schema.occurrence(&n).map(|o| o.id as u32));
    Some(SchemaDesign {
        schema,
        file,
        current,
    })
}

impl Design for SchemaDesign {
    fn file_name(&self) -> String {
        self.file.clone()
    }
    fn database_names(&self) -> Vec<String> {
        vec![self.file.clone()]
    }
    fn window_names(&self) -> Vec<String> {
        Vec::new()
    }
    fn context_occurrence(&self) -> Option<u32> {
        self.current
    }
    fn tables(&self) -> Vec<d::BaseTable> {
        let s = &self.schema;
        s.base_tables
            .iter()
            .map(|t| d::BaseTable {
                id: t.id as u32,
                name: t.name.clone(),
                comment: t.comment.clone(),
            })
            .collect()
    }
    fn occurrences(&self) -> Vec<d::Occurrence> {
        let s = &self.schema;
        s.occurrences
            .iter()
            .map(|o| d::Occurrence {
                id: o.id as u32,
                name: o.name.clone(),
                table: s.table_behind(o).map_or(0, |t| t.id as u32),
                file: o.source.clone(),
            })
            .collect()
    }
    fn fields(&self, table: u32) -> Vec<d::Field> {
        let s = &self.schema;
        let Some(t) = s.table(u64::from(table)) else {
            return Vec::new();
        };
        t.fields
            .iter()
            .map(|f| d::Field {
                id: f.id as u32,
                name: f.name.clone(),
                kind: match f.storage {
                    Storage::StoredCalc => "StoredCalc",
                    Storage::UnstoredCalc => "UnstoredCalc",
                    Storage::Summary => "Summary",
                    Storage::Global => "Global",
                    Storage::Standard => "Standard",
                    // FileMaker_Fields reads both as `Normal`.
                    Storage::ExternalSecure => "External(Secure)",
                    Storage::ExternalOpen => "External(Open)",
                }
                .into(),
                data_type: type_name(f.data_type).into(),
                indexed: f.indexed,
                repetitions: f.repetitions.max(1),
                comment: f.comment.clone(),
            })
            .collect()
    }
    fn layouts(&self) -> Vec<d::Layout> {
        let s = &self.schema;
        s.layouts
            .iter()
            .map(|l| d::Layout {
                id: l.id as u32,
                name: l.name.clone(),
                occurrence: s.occurrence(&l.occurrence).map_or(0, |o| o.id as u32),
            })
            .collect()
    }
    fn layout_objects(&self, layout: u32) -> Vec<d::LayoutObject> {
        let s = &self.schema;
        let Some(l) = s.layouts.iter().find(|l| l.id as u32 == layout) else {
            return Vec::new();
        };
        l.objects
            .iter()
            .map(|o| object(s, o, &l.occurrence))
            .collect()
    }
    /// The host's catalog as it is (a separator as `-`).
    fn scripts(&self) -> Vec<(u32, String)> {
        let s = &self.schema;
        s.scripts
            .iter()
            .map(|x| (x.id as u32, x.name.clone()))
            .collect()
    }
    fn value_lists(&self) -> Vec<(u32, String)> {
        let s = &self.schema;
        s.value_lists
            .iter()
            .map(|v| (v.id as u32, v.name.clone()))
            .collect()
    }
    fn value_list_items(&self, id: u32) -> Vec<String> {
        let s = &self.schema;
        s.value_lists
            .iter()
            .find(|v| v.id as u32 == id)
            .map_or_else(Vec::new, |v| v.items.clone())
    }
    fn relationships(&self) -> Vec<d::Relationship> {
        Vec::new()
    }
    fn value_list_source(&self, id: u32) -> String {
        let s = &self.schema;
        s.value_lists
            .iter()
            .find(|v| v.id as u32 == id)
            .map_or_else(String::new, |v| v.source.clone())
    }
}

/// A calc host seen as a cal01 context: only what `cal01::sql` reads.
struct SqlHost<'a> {
    ctx: RefCell<&'a mut dyn Context>,
    design: Option<SchemaDesign>,
    now: cal01::Value,
}

impl cal01::Context for SqlHost<'_> {
    fn field(&self, _table: Option<&str>, _name: &str) -> Result<cal01::Value, u32> {
        Err(102)
    }
    fn variable(&self, _name: &str, _rep: i64) -> cal01::Value {
        cal01::Value::empty()
    }
    fn set_variable(&mut self, _name: &str, _rep: i64, _value: cal01::Value) {}
    fn current_year(&self) -> i32 {
        2000
    }
    fn get(&self, param: &str) -> cal01::Value {
        if param == "CurrentTimestamp" {
            return self.now.clone();
        }
        cal01::get_default(param)
    }
    fn design(&self) -> Option<&dyn Design> {
        self.design.as_ref().map(|d| d as &dyn Design)
    }
    /// All records of the occurrence's table, each column typed by its
    /// field (text when the schema does not know it).
    fn sql_table(&self, name: &str) -> Option<cal01::SqlTable> {
        let rows = self.ctx.borrow_mut().rows(name).ok()?;
        let table = self.design.as_ref().and_then(|d| {
            let s = &d.schema;
            s.occurrence_table(name).or_else(|| s.base_table(name))
        });
        let ty = |c: &str| {
            table
                .and_then(|t| t.field(c))
                .map_or("Text", |f| type_name(f.data_type))
        };
        Some(cal01::SqlTable {
            columns: rows
                .columns
                .iter()
                .map(|c| (c.clone(), ty(c).to_string()))
                .collect(),
            rows: rows
                .rows
                .iter()
                .map(|r| r.iter().map(to_cal01).collect())
                .collect(),
        })
    }
}

fn run(ev: &mut Evaluator, a: &[Value]) -> Result<String, cal01::SqlError> {
    let ctx = &mut *ev.ctx;
    let design = schema_design(ctx);
    let now = ctx
        .get("CurrentTimestamp")
        .or_else(|| builtin_get("CurrentTimestamp"))
        .map_or_else(cal01::Value::empty, |v| to_cal01(&v));
    let host = SqlHost {
        ctx: RefCell::new(ctx),
        design,
        now,
    };
    let args: Vec<cal01::Value> = a[3..].iter().map(to_cal01).collect();
    cal01::sql::execute(
        &a[0].to_text(),
        &a[1].to_text(),
        &a[2].to_text(),
        &args,
        &host,
        current_locale(),
    )
}

/// ExecuteSQL ( query ; fieldSeparator ; rowSeparator { ; arguments... } ):
/// an error is `?` with the FQL error's code (CAL-41a §2.7).
pub fn execute_sql(ev: &mut Evaluator, a: &[Value]) -> R {
    run(ev, a)
        .map(Value::Text)
        .map_err(|e| EvalError::new(e.code, e.text()))
}

/// A CAL-20 design function on `cal01::design`, over the current file.
pub fn design(ev: &mut Evaluator, name: &str, a: &[Value]) -> R {
    // SCH-05: the files a script opened through a data source, and
    // (v1.2) every open file's windows.
    if matches!(name, "DatabaseNames" | "WindowNames")
        && let Some(r) = ev.ctx.host_function(name, a)
    {
        return r;
    }
    let d = schema_design(&mut *ev.ctx);
    let args: Vec<String> = a.iter().map(Value::to_text).collect();
    Ok(Value::Text(cal01::design::call(
        name,
        &args,
        d.as_ref().map(|d| d as &dyn Design),
    )))
}

/// ExecuteSQLe: an error gives its `? ERROR: …` message, and its code to
/// EvaluationError (CAL-41a §2.7).
pub fn execute_sql_e(ev: &mut Evaluator, a: &[Value]) -> R {
    Ok(Value::Text(run(ev, a).unwrap_or_else(|e| {
        ev.sticky
            .get_or_insert(EvalError::new(e.code, "ExecuteSQLe"));
        e.text()
    })))
}
