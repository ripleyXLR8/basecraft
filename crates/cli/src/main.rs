//! `basecraft-cli`: drive BaseCraft from scripts and AI agents.
//!
//! Every command prints one JSON document on stdout. Errors print
//! `{"error": "..."}` and exit with status 1. Nothing is written to disk
//! unless `-o <out.fmp12>` or `--in-place` is given. `--in-place` writes
//! the file it opened as FileMaker does: only the changed pages, in place
//! (STO-05); `--whole-file` writes it as a whole new file instead. A file
//! left open by a crash is checked at opening (`Recuperer.log` next to
//! it) and refused when damaged.
//!
//! ```text
//! basecraft-cli info    <file>
//! basecraft-cli records <file> <table> [--find Field=criterion]… [--omit Field=criterion]…
//!                       [--sort Field[:desc]]… [--limit N]
//! basecraft-cli eval    <file> <calculation> [--table T] [--record ID] [--find F=crit] [--sort F[:desc]]
//! basecraft-cli new     <file> <table> [Field=value]…        (-o out | --in-place; Container=@file inserts a file)
//! basecraft-cli set     <file> <table> <id> Field=value…      (-o out | --in-place)
//! basecraft-cli delete  <file> <table> <id>                   (-o out | --in-place)
//! basecraft-cli export  <file> <table> [-o out.csv|.tab|.mer|.xml|.htm|.xlsx|.dbf|.fmp12|.json]
//!                       [--format F] [--field F]… [--formatted [--layout L]] [--charset C]
//!                       [--group-by F]… [--find…] [--omit…] [--sort…]
//! basecraft-cli import  <file> <table> <source> [--format F] [--names] [--by-name | --map F…]
//!                       [--mode add|update|replace] [--match F]… [--add-remaining]
//!                       [--no-auto-enter] [--charset C] [--delimiter X] [--split-repetitions]
//!                       [--source-table T] [--find…] (-o out | --in-place)
//!                       A folder as <source>: [--text-files] [--subfolders] [--reference]
//!                       An XML source: [--xsl <file|url>] (a style sheet to FMPXMLRESULT)
//! basecraft-cli import  <file> <table> --odbc-dsn DSN --odbc-sql SQL [--odbc-user U] [mapping…]
//!                       (password from BASECRAFT_ODBC_PASSWORD or a prompt, never an argument)
//!                       (charsets: utf-8, utf-16, windows, mac, ascii)
//! basecraft-cli print-pdf <file> <layout> -o out.pdf [--paper letter|a4] [--landscape]
//!                       [--margin PT] [--find…] [--omit…] [--sort…]
//! basecraft-cli scripts <file>                                 list scripts and their steps
//! basecraft-cli run-script <file> <name|id> [--param P] [--layout L] [--answer N] [-o out | --in-place]
//! basecraft-cli schema add-table|add-field|set-options|add-occurrence|add-relationship|set-relationship|
//!                       add-valuelist|set-valuelist|rename|delete <file> …   (-o out | --in-place)
//! basecraft-cli accounts [add|set|delete] <file> …   privileges [add|set|delete] <file> …
//!                       (File › Manage › Security; see `security.rs`)
//! basecraft-cli functions [add|set|delete] <file> …   (File › Manage › Custom Functions;
//!                       see `functions.rs`)
//! basecraft-cli new-file <out.fmp12> [--table Name]
//! basecraft-cli check   <file>    File › Recover…'s consistency check (`recover.rs`)
//! basecraft-cli recover <file> [-o out] [--mode rebuild|logical|asis] [--no-schema]
//!                       [--no-structure] [--no-indexes] [--indexes-later] [--keep-cache]
//!                       [--bypass-startup]   (the source is never written)
//! basecraft-cli session <file>     JSON-lines commands on stdin, one reply per line
//! basecraft-cli mcp [file]         Model Context Protocol server on stdio (for AI agents)
//! ```
//!
//! A protected file (one that does not log in by itself) opens with
//! `--account NAME --password PW` anywhere on the line (or the password in
//! `BASECRAFT_PASSWORD`).
//!
//! A file with encryption at rest opens with its encryption password from
//! `BASECRAFT_ENCRYPTION_PASSWORD`, or, with `--encryption-password`, typed
//! on stdin after a prompt (the password is never printed). Saving it
//! writes it encrypted again with the same password.
//!
//! `--remote https://host/Database --account A --password-env VAR` runs
//! `info`, `records`, `find`, `new`, `set`, `delete` and `run-script` on a
//! file hosted by FileMaker Server, through its Data API (`hosted.rs`).

use std::io::{BufRead, Write};

mod functions;
mod hosted;
mod io;
mod mcp;
mod recover;
mod schema;
mod scripting;
mod security;

use engine::{Database, Order, Request};
use fmstore::session::{Session, SessionError, content_mark, same_file, write_atomic};
use serde_json::{Value as Json, json};

type Res<T> = Result<T, String>;

struct Doc {
    path: String,
    file: fmp12::File,
    db: Database,
    /// The file on disk as last read or written ([`content_mark`]).
    seen: u64,
    /// Script engine, created on first use; keeps `$$globals` across runs.
    engine: Option<script::Engine>,
}

impl Doc {
    fn open(path: &str, login: Option<&Login>) -> Res<Doc> {
        // A commit cut by a crash is undone first.
        fmstore::session::repair_path(std::path::Path::new(path));
        let bytes = fmstore::session::read_path(path).map_err(|e| format!("{path}: {e}"))?;
        let seen = content_mark(&bytes);
        // STO-05 §2.4.2: a file left open by a crash (flag `00`) is checked
        // and the check logged in `Recuperer.log`; a damaged one is not
        // opened.
        let p = std::path::Path::new(path);
        if let Some(r) = fmstore::session::recover_at_open(
            &mut fmstore::runtime::RealFs,
            p,
            &bytes,
            recover::now(),
        ) && !r.ok()
        {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy())
                .unwrap_or_default();
            return Err(fmstore::session::damaged_alert(&name));
        }
        let file = if fmp12::ear::is_encrypted(&bytes) {
            let pw = encryption_password(path, fmp12::ear::hint(&bytes))?;
            fmp12::File::from_encrypted_bytes(bytes, &pw)
        } else {
            fmp12::File::from_bytes(bytes)
        }
        .map_err(|e| format!("{path}: {e}"))?;
        calc::functions::set_encryption_state(file.encryption().map(|e| e.shared_id.clone()));
        let db = match login {
            Some(l) => Database::load_as(&file, &l.account, &l.password),
            None => Database::load(&file),
        }
        .map_err(|e| match e {
            fmp12::Error::LoginRequired => {
                format!("{path}: this file is protected: open it with --account NAME --password PW")
            }
            e => format!("{path}: {e}"),
        })?;
        let mut db = db;
        // Container files kept in open external storage next to the file.
        if let Some(dir) = std::path::Path::new(path).parent() {
            db.read_external_containers(dir);
        }
        Ok(Doc {
            path: path.to_string(),
            file,
            db,
            seen,
            engine: None,
        })
    }

    fn engine(&self) -> Res<script::Engine> {
        script::Engine::load(&self.file).map_err(|e| e.to_string())
    }

    fn take_engine(&mut self) -> Res<script::Engine> {
        match self.engine.take() {
            Some(e) => Ok(e),
            None => self.engine(),
        }
    }

    fn table(&self, name: &str) -> Res<&engine::Table> {
        self.db
            .tables
            .iter()
            .find(|t| t.name.eq_ignore_ascii_case(name))
            .or_else(|| {
                let o = self
                    .db
                    .occurrences
                    .iter()
                    .find(|o| o.name.eq_ignore_ascii_case(name))?;
                self.db.table(o.base_table)
            })
            .ok_or_else(|| format!("no table or occurrence named {name:?}"))
    }

    fn field_id(&self, table: &engine::Table, name: &str) -> Res<u32> {
        table
            .field_by_name(name)
            .map(|f| f.id)
            .ok_or_else(|| format!("no field {name:?} in table {:?}", table.name))
    }

    fn index_of(&self, table: u32, id: u32) -> Res<usize> {
        self.db
            .table(table)
            .and_then(|t| t.records.iter().position(|r| r.id == id))
            .ok_or_else(|| format!("no record with id {id}"))
    }

    /// Record `i` of `t`; summary fields over the found set `found`
    /// sorted by fields `sort` (running totals up to the record…).
    fn record_json(&self, t: &engine::Table, i: usize, found: Option<(&[usize], &[u32])>) -> Json {
        let mut fields = serde_json::Map::new();
        for f in &t.fields {
            let fs = found.map(|(records, sort)| engine::FoundSet {
                table: t.id,
                records,
                sort,
            });
            let v = self
                .db
                .shown_value(t.id, i, f.id, 1, fs)
                .unwrap_or_else(calc::Value::empty);
            fields.insert(f.name.clone(), value_json(&v));
        }
        json!({ "id": t.records[i].id, "fields": fields })
    }

    /// Refuses `out` when it names the open file: a copy, an export or an
    /// XML file there would destroy it.
    fn not_itself(&self, out: &str) -> Res<()> {
        match same_file(std::path::Path::new(out), std::path::Path::new(&self.path)) {
            true => Err(format!("{out}: this would replace the open file")),
            false => Ok(()),
        }
    }

    /// Save a Copy As (STO-07, `fmstore::copies`): `kind` copy,
    /// compacted, clone or self-contained; the open file is unchanged.
    fn save_copy(&mut self, out: &str, kind: &str) -> Res<Json> {
        use fmstore::copies::CopyKind;
        let k = match kind {
            "copy" => CopyKind::Copy,
            "compacted" => CopyKind::Compacted,
            "clone" => CopyKind::Clone,
            "self-contained" => CopyKind::SelfContained,
            _ => {
                return Err(format!(
                    "--kind {kind:?}: copy, compacted, clone or self-contained"
                ));
            }
        };
        let bytes = self.db.save(&self.file).map_err(|e| e.to_string())?;
        let copy = fmstore::copies::save_copy(&bytes, k).map_err(|e| e.to_string())?;
        let disk = self.file.to_disk(copy).map_err(|e| e.to_string())?;
        // A clone there would lose every record.
        self.not_itself(out)?;
        write_atomic(std::path::Path::new(out), &disk).map_err(|e| format!("{out}: {e}"))?;
        // A clone has no records, so no container data.
        if k != CopyKind::Clone
            && let Some(dir) = std::path::Path::new(out).parent()
        {
            self.db
                .write_external_containers(dir)
                .map_err(|e| format!("{out}: container files: {e}"))?;
        }
        Ok(json!({ "saved": out, "kind": kind }))
    }

    /// Save a Copy as XML (IO-07, `fmstore::xmlcopy`) to `out`; the open
    /// file is unchanged.
    fn save_xml(&mut self, out: &str) -> Res<Json> {
        // IO-07 §2: files open with full access only.
        if !self.db.full_access() {
            let code = engine::PRIVILEGES;
            return Err(format!("{} (error {code})", engine::DENIED_MESSAGE));
        }
        let bytes = self.db.save(&self.file).map_err(|e| e.to_string())?;
        let file = self.file.replaced(bytes).map_err(|e| e.to_string())?;
        let name = std::path::Path::new(&self.path)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let xml = script::xmlcopy::save_as_xml(&file, name, false, false)?;
        self.not_itself(out)?;
        std::fs::write(out, xml).map_err(|e| format!("{out}: {e}"))?;
        Ok(json!({ "saved": out }))
    }

    /// Writes the file to `out`. With `in_place` (the file it opened, no
    /// `-o`, no `--whole-file`), only the changed pages, in place, as
    /// FileMaker does (STO-05, `fmstore::session`), then closed; otherwise
    /// a whole file (also when no session opens on it). A write that fails
    /// leaves the file as it was; the file it opened is refused when
    /// another program changed it since.
    fn save(&mut self, out: &str, in_place: bool) -> Res<Json> {
        use std::io::ErrorKind::NotFound;
        let bytes = self.db.save(&self.file).map_err(|e| e.to_string())?;
        // An encrypted file is written encrypted again (FORMAT.md §17).
        let disk = self
            .file
            .to_disk(bytes.clone())
            .map_err(|e| e.to_string())?;
        let path = std::path::Path::new(out);
        let own = same_file(path, std::path::Path::new(&self.path));
        let check = |now: &[u8]| match own && content_mark(now) != self.seen {
            true => Err(format!("{out}: another program changed the file")),
            false => Ok(()),
        };
        let session = match in_place && own && !self.file.is_encrypted() {
            true => match Session::open_path(path) {
                Ok(s) => Some(s),
                // Deleted or moved since: written whole, below.
                Err(SessionError::Io(e)) if e.kind() == NotFound => None,
                Err(SessionError::Io(e)) => return Err(format!("{out}: {e}")),
                Err(_) => None,
            },
            false => None,
        };
        if let Some(mut s) = session {
            check(s.image())?;
            s.commit(|img| {
                img.clear();
                img.extend_from_slice(&bytes);
                Ok::<_, std::convert::Infallible>(())
            })
            .map_err(|e| format!("{out}: {e}"))?;
            self.seen = content_mark(s.image());
            s.close().map_err(|e| format!("{out}: {e}"))?;
        } else {
            if own {
                match std::fs::read(path) {
                    Ok(now) => check(&now)?,
                    Err(e) if e.kind() == NotFound => {}
                    Err(e) => return Err(format!("{out}: {e}")),
                }
            }
            write_atomic(path, &disk).map_err(|e| format!("{out}: {e}"))?;
            if own {
                self.seen = content_mark(&disk);
            }
        }
        if let Some(dir) = std::path::Path::new(out).parent() {
            self.db
                .write_external_containers(dir)
                .map_err(|e| format!("{out}: container files: {e}"))?;
        }
        self.file = self.file.replaced(bytes).map_err(|e| e.to_string())?;
        Ok(json!({ "saved": out }))
    }
}

/// `--encryption-password`: prompt for it when the variable is not set.
static ASK_ENCRYPTION_PASSWORD: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// The encryption password of an encrypted file: `BASECRAFT_ENCRYPTION_PASSWORD`,
/// else (with `--encryption-password`) one line of stdin. Never printed.
fn encryption_password(path: &str, hint: Option<String>) -> Res<String> {
    if let Ok(pw) = std::env::var("BASECRAFT_ENCRYPTION_PASSWORD") {
        return Ok(pw);
    }
    if !ASK_ENCRYPTION_PASSWORD.load(std::sync::atomic::Ordering::Relaxed) {
        return Err(format!(
            "{path}: this file is encrypted: set BASECRAFT_ENCRYPTION_PASSWORD or add --encryption-password"
        ));
    }
    let hint = hint.map(|h| format!(" (hint: {h})")).unwrap_or_default();
    eprint!("Encryption password for {path}{hint}: ");
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

/// Account name and password to open a protected file with.
pub struct Login {
    pub account: String,
    pub password: String,
}

/// Takes `--account A` and `--password P` out of `args`.
fn take_login(args: &mut Vec<String>) -> Res<Option<Login>> {
    let mut take = |name: &str| -> Res<Option<String>> {
        let Some(i) = args.iter().position(|a| a == name) else {
            return Ok(None);
        };
        if i + 1 >= args.len() {
            return Err(format!("{name} needs a value"));
        }
        let v = args.remove(i + 1);
        args.remove(i);
        Ok(Some(v))
    };
    let account = take("--account")?;
    let password = take("--password")?;
    Ok(account.map(|account| Login {
        account,
        password: password
            .or_else(|| std::env::var("BASECRAFT_PASSWORD").ok())
            .unwrap_or_default(),
    }))
}

/// An action the account's privileges refused (FileMaker's error code).
fn denied(d: &mut Doc) -> Res<()> {
    match d.db.last_denied() {
        Some(code) => Err(format!("{} (error {code})", engine::DENIED_MESSAGE)),
        None => Ok(()),
    }
}

fn value_json(v: &calc::Value) -> Json {
    match v {
        calc::Value::Number(n) => {
            let t = v.to_text();
            serde_json::from_str::<Json>(&t)
                .ok()
                .filter(Json::is_number)
                .unwrap_or_else(|| json!(calc::num::plain(n.value())))
        }
        _ => json!(v.to_text()),
    }
}

fn info(d: &Doc) -> Json {
    let db = &d.db;
    let to_name = |id: u32| {
        db.occurrences
            .iter()
            .find(|o| o.id == id)
            .map_or(String::new(), |o| o.name.clone())
    };
    json!({
        "file": d.path,
        "tables": db.tables.iter().map(|t| json!({
            "name": t.name,
            "records": t.records.len(),
            "fields": t.fields.iter().map(|f| json!({
                "name": f.name,
                "type": format!("{:?}", f.data_type),
                "kind": format!("{:?}", f.kind),
                "calculation": f.calc,
                "auto_enter": f.auto_calc,
                "comment": f.def.comment,
            })).collect::<Vec<_>>(),
        })).collect::<Vec<_>>(),
        "occurrences": db.occurrences.iter().map(|o| json!({
            "name": o.name,
            "table": db.table(o.base_table).map(|t| t.name.clone()),
        })).collect::<Vec<_>>(),
        "relationships": db.relationships.iter().map(|r| schema::relationship_json(db, r)).collect::<Vec<_>>(),
        "layouts": db.layouts.iter().filter(|l| l.table_occurrence != 0 && db.layout_access(l.id) != fmp12::security::NO_ACCESS).map(|l| json!({
            "name": l.name,
            "occurrence": to_name((l.table_occurrence & 0xFFF) as u32),
        })).collect::<Vec<_>>(),
        "accounts": if db.full_access() { db.accounts.iter().map(|a| json!({
            "name": a.name,
            "privilege_set": db.privilege_sets.iter().find(|p| p.id == a.privilege_set).map(|p| p.name.clone()),
        })).collect::<Vec<_>>() } else { Vec::new() },
        "logged_in": db.session().map(|s| json!({
            "account": s.account_name(),
            "privilege_set": s.privileges().name,
            "extended_privileges": s.extended(),
        })),
        "value_lists": db.value_lists.iter().map(|v| schema::value_list_json(db, v)).collect::<Vec<_>>(),
    })
}

/// `Field=value` pairs.
fn pairs(args: &[String]) -> Res<Vec<(String, String)>> {
    args.iter()
        .map(|a| {
            a.split_once('=')
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .ok_or_else(|| format!("expected Field=value, got {a:?}"))
        })
        .collect()
}

/// Options shared by the record commands.
struct Query {
    find: Vec<(String, String)>,
    omit: Vec<(String, String)>,
    sort: Vec<(String, Order)>,
    limit: Option<usize>,
}

fn records(d: &Doc, table: &str, q: &Query) -> Res<Json> {
    let t = d.table(table)?;
    let found = found_set(d, t, q)?;
    let sort: Vec<u32> = sort_keys(d, t, q)?.iter().map(|(f, _)| *f).collect();
    let shown = &found[..found.len().min(q.limit.unwrap_or(usize::MAX))];
    Ok(json!({
        "table": t.name,
        "found": found.len(),
        "records": shown.iter().map(|&i| d.record_json(t, i, Some((&found, &sort)))).collect::<Vec<_>>(),
    }))
}

/// Sort keys of `--sort` options.
fn sort_keys(d: &Doc, t: &engine::Table, q: &Query) -> Res<Vec<(u32, Order)>> {
    q.sort
        .iter()
        .map(|(f, o)| Ok((d.field_id(t, f)?, *o)))
        .collect()
}

/// Records matching `--find`/`--omit` (all records without them), in `--sort` order.
fn found_set(d: &Doc, t: &engine::Table, q: &Query) -> Res<Vec<usize>> {
    let crit = |list: &[(String, String)]| -> Res<Vec<(u32, String)>> {
        list.iter()
            .map(|(f, c)| Ok((d.field_id(t, f)?, c.clone())))
            .collect()
    };
    let mut found: Vec<usize> = if q.find.is_empty() && q.omit.is_empty() {
        (0..t.records.len()).collect()
    } else {
        let mut reqs = vec![Request {
            criteria: crit(&q.find)?,
            omit: false,
        }];
        if !q.omit.is_empty() {
            reqs.push(Request {
                criteria: crit(&q.omit)?,
                omit: true,
            });
        }
        // Nothing found (401) is an empty found set; a refused criterion
        // (400) is an error.
        match engine::find(&d.db, t.id, &reqs) {
            Ok(f) => f,
            Err(e) if e.keeps_found_set() => return Err(format!("{} ({e})", e.code())),
            Err(_) => Vec::new(),
        }
    };
    let keys = sort_keys(d, t, q)?;
    if !keys.is_empty() {
        engine::sort(&d.db, t.id, &mut found, &keys);
    }
    Ok(found)
}

/// Evaluates `src` for a record of the found set of `--find`/`--sort`
/// (every record without them): the record `record`, else the first one.
fn eval(d: &Doc, src: &str, table: Option<&str>, record: Option<u32>, q: &Query) -> Res<Json> {
    let t = match table {
        Some(n) => d.table(n)?,
        None => d.db.tables.first().ok_or("file has no tables")?,
    };
    let to =
        d.db.occurrences
            .iter()
            .find(|o| table.is_some_and(|n| o.name.eq_ignore_ascii_case(n)))
            .or_else(|| d.db.occurrences.iter().find(|o| o.base_table == t.id))
            .map_or(0, |o| o.id);
    let found = found_set(d, t, q)?;
    let sort: Vec<u32> = sort_keys(d, t, q)?.iter().map(|(f, _)| *f).collect();
    let rec = match record {
        Some(id) => Some(d.index_of(t.id, id)?),
        None => found.first().copied(),
    };
    let scope = engine::Scope {
        found: Some(engine::FoundSet {
            table: t.id,
            records: &found,
            sort: &sort,
        }),
        self_value: None,
    };
    let v =
        d.db.eval_source_in(src, t.id, to, rec, &scope)
            .unwrap_or_else(|_| calc::Value::text("?"));
    Ok(json!({ "result": value_json(&v) }))
}

fn set_fields(d: &mut Doc, table: u32, idx: usize, values: &[(String, String)]) -> Res<()> {
    let t = d.db.table(table).ok_or("no table")?;
    let mut ids: Vec<(u32, String)> = Vec::new();
    // `Container=@path`: inserts that file, as Insert File does.
    let mut files: Vec<(u32, String)> = Vec::new();
    for (f, v) in values {
        let id = d.field_id(t, f)?;
        let container = t
            .field(id)
            .is_some_and(|x| x.data_type == fmp12::schema::DataType::Container);
        match v.strip_prefix('@') {
            Some(p) if container => files.push((id, p.to_string())),
            _ => ids.push((id, v.clone())),
        }
    }
    d.db.set_values(table, idx, &ids);
    for (id, p) in files {
        let data = std::fs::read(&p).map_err(|e| format!("{p}: {e}"))?;
        let name = std::path::Path::new(&p)
            .file_name()
            .map_or(p.clone(), |n| n.to_string_lossy().into_owned());
        d.db.insert_file(table, idx, id, 1, &name, data);
    }
    denied(d)
}

fn new_record(d: &mut Doc, table: &str, values: &[(String, String)]) -> Res<Json> {
    let tid = d.table(table)?.id;
    let idx = match d.db.new_record(tid) {
        Some(i) => i,
        None => return denied(d).and(Err("no table".into())),
    };
    set_fields(d, tid, idx, values)?;
    // Created and committed at once: its serials on commit (REC-06 §2.1).
    d.db.assign_serials(tid, idx, engine::When::Commit);
    let errs = d.db.validate(tid, idx);
    let t = d.db.table(tid).ok_or("no table")?;
    Ok(
        json!({ "record": d.record_json(t, idx, None), "validation_errors": invalid_json(t, &errs) }),
    )
}

fn invalid_json(t: &engine::Table, errs: &[engine::Invalid]) -> Json {
    errs.iter()
        .map(|e| {
            json!({
                "field": t.field(e.field).map(|f| f.name.clone()),
                "rule": format!("{:?}", e.rule),
            })
        })
        .collect()
}

fn set(d: &mut Doc, table: &str, id: u32, values: &[(String, String)]) -> Res<Json> {
    let tid = d.table(table)?.id;
    let idx = d.index_of(tid, id)?;
    set_fields(d, tid, idx, values)?;
    let errs = d.db.validate(tid, idx);
    let t = d.db.table(tid).ok_or("no table")?;
    Ok(
        json!({ "record": d.record_json(t, idx, None), "validation_errors": invalid_json(t, &errs) }),
    )
}

fn delete(d: &mut Doc, table: &str, id: u32) -> Res<Json> {
    let tid = d.table(table)?.id;
    let idx = d.index_of(tid, id)?;
    let gone = d.db.delete_record(tid, idx);
    denied(d)?;
    let also: Vec<Json> = gone
        .iter()
        .skip(1)
        .map(|(t, r)| json!({ "table": d.db.table(*t).map(|t| t.name.clone()), "id": r }))
        .collect();
    Ok(json!({ "deleted": id, "related_deleted": also }))
}

/// Parses `records`/`eval` options and the output target out of `args`.
struct Opts {
    rest: Vec<String>,
    query: Query,
    table: Option<String>,
    record: Option<u32>,
    param: Option<String>,
    layout: Option<String>,
    answer: usize,
    out: Option<String>,
    in_place: bool,
    /// `--whole-file`: write the opened file as a whole new file.
    whole_file: bool,
    kind: Option<String>,
    // export / import / print-pdf
    format: Option<String>,
    fields: Vec<String>,
    formatted: bool,
    names: bool,
    by_name: bool,
    map: Vec<String>,
    mode: Option<String>,
    matches: Vec<String>,
    add_remaining: bool,
    no_auto_enter: bool,
    charset: Option<String>,
    delimiter: Option<char>,
    split_repetitions: bool,
    group_by: Vec<String>,
    source_table: Option<String>,
    text_files: bool,
    subfolders: bool,
    reference: bool,
    paper: Option<String>,
    landscape: bool,
    margin: Option<f64>,
    // import: XML style sheet, ODBC query (the password from the environment)
    xsl: Option<String>,
    odbc_dsn: Option<String>,
    odbc_user: Option<String>,
    odbc_sql: Option<String>,
}

fn opts(args: &[String]) -> Res<Opts> {
    let mut o = Opts {
        rest: Vec::new(),
        query: Query {
            find: Vec::new(),
            omit: Vec::new(),
            sort: Vec::new(),
            limit: None,
        },
        table: None,
        record: None,
        param: None,
        layout: None,
        answer: 1,
        out: None,
        in_place: false,
        whole_file: false,
        kind: None,
        format: None,
        fields: Vec::new(),
        formatted: false,
        names: false,
        by_name: false,
        map: Vec::new(),
        mode: None,
        matches: Vec::new(),
        add_remaining: false,
        no_auto_enter: false,
        charset: None,
        delimiter: None,
        split_repetitions: false,
        group_by: Vec::new(),
        source_table: None,
        text_files: false,
        subfolders: false,
        reference: false,
        paper: None,
        landscape: false,
        margin: None,
        xsl: None,
        odbc_dsn: None,
        odbc_user: None,
        odbc_sql: None,
    };
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let mut val = |name: &str| {
            it.next()
                .cloned()
                .ok_or_else(|| format!("{name} needs a value"))
        };
        match a.as_str() {
            "--find" => o.query.find.extend(pairs(&[val("--find")?])?),
            "--omit" => o.query.omit.extend(pairs(&[val("--omit")?])?),
            "--sort" => {
                let v = val("--sort")?;
                let (f, ord) = match v.rsplit_once(':') {
                    Some((f, "desc")) => (f.to_string(), Order::Descending),
                    Some((f, "asc")) => (f.to_string(), Order::Ascending),
                    _ => (v, Order::Ascending),
                };
                o.query.sort.push((f, ord));
            }
            "--limit" => {
                let v = val("--limit")?;
                match v.parse() {
                    Ok(n) => o.query.limit = Some(n),
                    // `privileges --limit "Table:view=calculation"`.
                    Err(_) if v.contains(':') => o.rest.extend(["--limit".to_string(), v]),
                    Err(_) => return Err("bad --limit".into()),
                }
            }
            "--table" => o.table = Some(val("--table")?),
            "--record" => o.record = Some(val("--record")?.parse().map_err(|_| "bad --record")?),
            "-o" | "--out" => o.out = Some(val("-o")?),
            "--param" => o.param = Some(val("--param")?),
            "--layout" => o.layout = Some(val("--layout")?),
            "--answer" => o.answer = val("--answer")?.parse().map_err(|_| "bad --answer")?,
            "--in-place" => o.in_place = true,
            "--whole-file" => o.whole_file = true,
            "--kind" => o.kind = Some(val("--kind")?),
            "--format" => o.format = Some(val("--format")?),
            "--field" => o.fields.push(val("--field")?),
            "--formatted" => o.formatted = true,
            "--names" => o.names = true,
            "--by-name" => o.by_name = true,
            "--map" => o.map.push(val("--map")?),
            "--mode" => o.mode = Some(val("--mode")?),
            "--match" => o.matches.push(val("--match")?),
            "--add-remaining" => o.add_remaining = true,
            "--no-auto-enter" => o.no_auto_enter = true,
            "--charset" => o.charset = Some(val("--charset")?),
            "--delimiter" => {
                let v = val("--delimiter")?;
                o.delimiter = Some(match v.as_str() {
                    "tab" | "\\t" => '\t',
                    "space" => ' ',
                    _ => {
                        let mut c = v.chars();
                        match (c.next(), c.next()) {
                            (Some(ch), None) => ch,
                            _ => {
                                return Err(
                                    "--delimiter needs one character (or tab, space)".into()
                                );
                            }
                        }
                    }
                });
            }
            "--split-repetitions" => o.split_repetitions = true,
            "--group-by" => o.group_by.push(val("--group-by")?),
            "--source-table" => o.source_table = Some(val("--source-table")?),
            "--text-files" => o.text_files = true,
            "--subfolders" => o.subfolders = true,
            "--reference" => o.reference = true,
            "--paper" => o.paper = Some(val("--paper")?.to_ascii_lowercase()),
            "--landscape" => o.landscape = true,
            "--margin" => o.margin = Some(val("--margin")?.parse().map_err(|_| "bad --margin")?),
            "--xsl" => o.xsl = Some(val("--xsl")?),
            "--odbc-dsn" => o.odbc_dsn = Some(val("--odbc-dsn")?),
            "--odbc-user" => o.odbc_user = Some(val("--odbc-user")?),
            "--odbc-sql" => o.odbc_sql = Some(val("--odbc-sql")?),
            // Command lines end up in shell histories and process lists.
            "--odbc-password" => {
                return Err("--odbc-password is not accepted: set BASECRAFT_ODBC_PASSWORD (or type it at the prompt)".into());
            }
            _ => o.rest.push(a.clone()),
        }
    }
    Ok(o)
}

/// Runs one command against an open document. `save_to` decides writes.
fn run(d: &mut Doc, cmd: &str, o: &Opts) -> Res<Json> {
    let arg = |i: usize, what: &str| {
        o.rest
            .get(i)
            .cloned()
            .ok_or_else(|| format!("{cmd}: missing {what}"))
    };
    let id = |i: usize| -> Res<u32> {
        arg(i, "record id")?
            .parse()
            .map_err(|_| "bad record id".into())
    };
    match cmd {
        "info" => Ok(info(d)),
        "records" => records(d, &arg(0, "table")?, &o.query),
        "eval" => eval(
            d,
            &arg(0, "calculation")?,
            o.table.as_deref(),
            o.record,
            &o.query,
        ),
        "new" => new_record(d, &arg(0, "table")?, &pairs(&o.rest[1..])?),
        "set" => set(
            d,
            &arg(0, "table")?,
            id(1)?,
            &pairs(o.rest.get(2..).unwrap_or(&[]))?,
        ),
        "delete" => delete(d, &arg(0, "table")?, id(1)?),
        "export" => io::export(d, &arg(0, "table")?, o),
        "import" => io::import_file(d, &arg(0, "table")?, o.rest.get(1).map(String::as_str), o),
        "print-pdf" => io::print_pdf(d, &arg(0, "layout")?, o),
        "scripts" => scripting::list(d),
        "schema" => schema::run(d, &o.rest),
        "functions" => functions::run(d, &o.rest),
        "accounts" => security::accounts(d, &o.rest),
        "privileges" => security::privileges(d, &o.rest),
        "run-script" => scripting::run(
            d,
            &arg(0, "script name or id")?,
            o.param.as_deref(),
            o.layout.as_deref(),
            o.answer,
        ),
        "save" => {
            let out = o.out.clone().unwrap_or_else(|| d.path.clone());
            d.save(&out, !o.whole_file && o.out.is_none())
        }
        "save-xml" => {
            let out = o.out.clone().ok_or("save-xml: give -o <out.xml>")?;
            d.save_xml(&out)
        }
        "save-copy" => {
            let out = o.out.clone().ok_or("save-copy: give -o <copy.fmp12>")?;
            d.save_copy(&out, o.kind.as_deref().unwrap_or("copy"))
        }
        _ => Err(format!("unknown command {cmd:?}")),
    }
}

/// JSON-lines session: each input line is `{"cmd": "...", "args": [...]}`
/// with the same arguments as the command line (without the file).
fn session(d: &mut Doc) -> Res<Json> {
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    for line in stdin.lock().lines() {
        let line = line.map_err(|e| e.to_string())?;
        if line.trim().is_empty() {
            continue;
        }
        let reply = (|| -> Res<Json> {
            let req: Json = serde_json::from_str(&line).map_err(|e| format!("bad JSON: {e}"))?;
            let cmd = req["cmd"].as_str().ok_or("missing \"cmd\"")?;
            if cmd == "quit" {
                return Ok(json!({ "bye": true }));
            }
            let args: Vec<String> = req["args"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
                        .collect()
                })
                .unwrap_or_default();
            run(d, cmd, &opts(&args)?)
        })();
        let text = match &reply {
            Ok(v) => v.to_string(),
            Err(e) => json!({ "error": e }).to_string(),
        };
        writeln!(out, "{text}").map_err(|e| e.to_string())?;
        out.flush().map_err(|e| e.to_string())?;
        if reply.is_ok_and(|v| v.get("bye").is_some()) {
            break;
        }
    }
    Ok(json!({ "session": "closed" }))
}

fn main_inner() -> Res<Json> {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let login = take_login(&mut args)?;
    if let Some(i) = args.iter().position(|a| a == "--encryption-password") {
        args.remove(i);
        ASK_ENCRYPTION_PASSWORD.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    // A file hosted by FileMaker Server (`hosted.rs`).
    if let Some(c) = hosted::conn(&mut args, login.as_ref())? {
        let (cmd, rest) = args.split_first().ok_or("usage: basecraft-cli <command> --remote https://host/Database --account A --password-env VAR …")?;
        return hosted::run(&c, cmd, rest);
    }
    if args.first().map(String::as_str) == Some("mcp") {
        mcp::serve(args.get(1).map(String::as_str), login.as_ref())?;
        std::process::exit(0);
    }
    if args.first().map(String::as_str) == Some("new-file") {
        let o = opts(&args[1..])?;
        let out = o
            .rest
            .first()
            .or(o.out.as_ref())
            .ok_or("usage: basecraft-cli new-file <out.fmp12> [--table Name]")?;
        return schema::new_file(out, o.table.as_deref().unwrap_or("Table"));
    }
    // File › Recover…: the file may be too damaged to open.
    match args.as_slice() {
        [c, file] if c == "check" => return recover::check(file),
        [c, file, rest @ ..] if c == "recover" => return recover::recover(file, rest),
        _ => {}
    }
    // `schema <sub> <file> …`: the file comes after the sub-command (also
    // `accounts` and `privileges`, whose list form is `accounts <file>`).
    let sec_sub = |s: &str| matches!(s, "add" | "set" | "delete" | "list");
    let args = match args.as_slice() {
        [s, sub, file, rest @ ..]
            if s == "schema"
                || (matches!(s.as_str(), "accounts" | "privileges" | "functions")
                    && sec_sub(sub)) =>
        {
            [vec![s.clone(), file.clone(), sub.clone()], rest.to_vec()].concat()
        }
        _ => args,
    };
    let [cmd, file, rest @ ..] = args.as_slice() else {
        return Err("usage: basecraft-cli <info|records|eval|new|set|delete|export|import|print-pdf|scripts|run-script|save-copy|save-xml|schema|check|recover|session|mcp> <file.fmp12> [args] (see README)".into());
    };
    let mut d = Doc::open(file, login.as_ref())?;
    if cmd == "session" {
        return session(&mut d);
    }
    let o = opts(rest)?;
    let result = run(&mut d, cmd, &o)?;
    let security_write = matches!(cmd.as_str(), "accounts" | "privileges" | "functions")
        && o.rest.first().is_some_and(|s| s != "list");
    if security_write
        || matches!(
            cmd.as_str(),
            "new" | "set" | "delete" | "run-script" | "import" | "schema"
        )
    {
        let target = match (&o.out, o.in_place || o.whole_file) {
            (Some(p), _) => p.clone(),
            (None, true) => file.clone(),
            (None, false) => {
                return Ok(json!({ "result": result, "saved": null,
                    "note": "dry run: add -o <out.fmp12>, --in-place or --whole-file to write" }));
            }
        };
        d.save(&target, !o.whole_file && o.out.is_none())?;
        return Ok(json!({ "result": result, "saved": target }));
    }
    Ok(result)
}

fn main() {
    match main_inner() {
        Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()),
        Err(e) => {
            println!("{}", json!({ "error": e }));
            std::process::exit(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_options() {
        let a: Vec<String> = [
            "T",
            "--find",
            "Name=ad",
            "--sort",
            "Name:desc",
            "--limit",
            "5",
            "-o",
            "x.fmp12",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        let o = opts(&a).unwrap();
        assert_eq!(o.rest, ["T"]);
        assert_eq!(o.query.find, [("Name".to_string(), "ad".to_string())]);
        assert_eq!(o.query.sort[0].1, Order::Descending);
        assert_eq!(o.query.limit, Some(5));
        assert_eq!(o.out.as_deref(), Some("x.fmp12"));
        // The `privileges` command's own --limit goes through to it.
        let a = ["add", "F", "Lim", "--limit", "T:view=T::A = 1"].map(String::from);
        let o = opts(&a).unwrap();
        assert_eq!(o.rest, a);
        assert_eq!(o.query.limit, None);
        assert!(opts(&["--limit".to_string(), "x".to_string()]).is_err());
    }

    #[test]
    fn rejects_bad_pairs() {
        assert!(pairs(&["novalue".to_string()]).is_err());
    }

    fn temp(name: &str) -> (std::path::PathBuf, String) {
        let dir = std::env::temp_dir().join(format!("basecraft-cli-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("Shop.fmp12").to_string_lossy().into_owned();
        schema::new_file(&p, "Shop").unwrap();
        (dir, p)
    }

    /// Two sessions on one file: the second to save is refused, and the
    /// first can save again.
    #[test]
    fn a_file_changed_since_is_not_overwritten() {
        let (dir, p) = temp("changed");
        for in_place in [true, false] {
            let (mut a, mut b) = (Doc::open(&p, None).unwrap(), Doc::open(&p, None).unwrap());
            for d in [&mut a, &mut b] {
                let t = d.db.tables[0].id;
                d.db.new_record(t).unwrap();
            }
            a.save(&p, in_place).unwrap();
            let theirs = std::fs::read(&p).unwrap();
            assert!(b.save(&p, in_place).is_err());
            assert!(std::fs::read(&p).unwrap() == theirs);
            a.save(&p, in_place).unwrap();
            b.save(&format!("{p}.other.fmp12"), false).unwrap();
            // Deleted since: nothing there to protect, written again.
            std::fs::remove_file(&p).unwrap();
            a.save(&p, in_place).unwrap();
            assert!(Doc::open(&p, None).is_ok());
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A write that fails (no temporary file can be made) and a clone onto
    /// the open file leave the files there as they were.
    #[test]
    fn failed_saves_keep_the_original() {
        let (dir, p) = temp("failed");
        let before = std::fs::read(&p).unwrap();
        let mut d = Doc::open(&p, None).unwrap();
        for kind in ["clone", "copy"] {
            assert!(d.save_copy(&p, kind).is_err());
        }
        assert!(d.save_xml(&p).is_err());
        let to_itself = ["Shop", "--format", "fmp12", "-o", &p].map(String::from);
        assert!(run(&mut d, "export", &opts(&to_itself).unwrap()).is_err());
        assert!(std::fs::read(&p).unwrap() == before);
        let blocked = dir.join("Shop.fmp12.basecraft-tmp");
        std::fs::create_dir(&blocked).unwrap();
        let t = d.db.tables[0].id;
        d.db.new_record(t).unwrap();
        assert!(d.save(&p, false).is_err());
        assert!(schema::new_file(&p, "Other").is_err());
        assert!(std::fs::read(&p).unwrap() == before);
        // Another program holds the file: no fall back to a whole write.
        #[cfg(windows)]
        {
            let held = Session::open_path(&p).unwrap();
            assert!(d.save(&p, true).is_err());
            drop(held);
        }
        assert!(std::fs::read(&p).unwrap() == before);
        let _ = std::fs::remove_dir_all(dir);
    }
}
