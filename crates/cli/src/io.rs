//! Export Records, Import Records and print to PDF (CLI `export`, `import`,
//! `print-pdf`; MCP `export_records`, `import_records`, `print_pdf`).

use engine::charset::Charset;
use engine::export::{Format, columns};
use engine::import::{Mapping, Mode, Options, import};
use serde_json::{Value as Json, json};

use crate::{Doc, Opts, Res, found_set, sort_keys};

/// Occurrence a table name refers to: the occurrence of that name, else
/// the first occurrence of the table.
fn occurrence(d: &Doc, name: &str, table: u32) -> Res<u32> {
    d.db.occurrences
        .iter()
        .find(|o| o.name.eq_ignore_ascii_case(name) && o.base_table == table)
        .or_else(|| d.db.occurrences.iter().find(|o| o.base_table == table))
        .map(|o| o.id)
        .ok_or_else(|| format!("table {name:?} has no table occurrence"))
}

fn format_of(explicit: Option<&str>, path: Option<&str>) -> Res<Format> {
    match (explicit, path) {
        (Some(f), _) => Format::from_name(f).ok_or_else(|| format!("unknown format {f:?}")),
        (None, Some(p)) => Format::from_name(p).ok_or_else(|| {
            format!("cannot tell the format of {p:?}: add --format csv|tab|mer|xml|xlsx|json")
        }),
        (None, None) => Ok(Format::Csv),
    }
}

/// `--charset` (UTF-8 by default).
fn charset(o: &Opts) -> Res<Charset> {
    match o.charset.as_deref() {
        None => Ok(Charset::Utf8),
        Some(c) => Charset::from_name(c).ok_or_else(|| {
            format!("unknown character set {c:?} (utf-8, utf-16, windows, mac, ascii)")
        }),
    }
}

pub fn export(d: &Doc, table: &str, o: &Opts) -> Res<Json> {
    if !d.db.can_export() {
        return Err(format!(
            "{} (error {})",
            engine::DENIED_MESSAGE,
            engine::RECORD_DENIED
        ));
    }
    let t = d.table(table)?;
    let to = occurrence(d, table, t.id)?;
    let mut found = found_set(d, t, &o.query)?;
    found.truncate(o.query.limit.unwrap_or(usize::MAX));
    let format = format_of(o.format.as_deref(), o.out.as_deref())?;
    let cols = columns(&d.db, to, &o.fields)?;
    let file_name = std::path::Path::new(&d.path)
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());
    // The layout whose field formats --formatted applies (--layout, else
    // the table's first layout).
    let layout =
        d.db.layouts
            .iter()
            .filter(|l| (l.table_occurrence & 0xFFF) as u32 == to)
            .find(|l| {
                o.layout
                    .as_deref()
                    .is_none_or(|n| l.name.eq_ignore_ascii_case(n))
            })
            .map(|l| l.id);
    let opts = engine::export::Options {
        format,
        charset: charset(o)?,
        formatted: o.formatted,
        fields: o.fields.clone(),
        group_by: o.group_by.clone(),
    };
    let bytes = engine::export::export(&d.db, to, &found, layout, &file_name, &opts)?;
    let fields: Vec<&str> = cols.iter().map(|c| c.name.as_str()).collect();
    let summary =
        json!({ "exported": found.len(), "format": format!("{format:?}"), "fields": fields });
    match &o.out {
        Some(path) => {
            d.not_itself(path)?;
            std::fs::write(path, &bytes).map_err(|e| format!("{path}: {e}"))?;
            Ok(json!({ "path": path, "bytes": bytes.len(), "export": summary }))
        }
        None if matches!(format, Format::Xlsx | Format::Dbf | Format::Fmp12) => {
            Err(format!("{format:?} export needs -o <file>"))
        }
        None => Ok(json!({ "export": summary, "content": String::from_utf8_lossy(&bytes) })),
    }
}

/// `--odbc-dsn`: the query's rows (column labels first); an error names
/// IO-05's code (802 the data source, 1408 the query).
fn odbc_rows(d: &Doc, dsn: &str, o: &Opts) -> Res<Vec<Vec<String>>> {
    if !engine::odbc::AVAILABLE {
        return Err(
            "ODBC import is not in this build (build basecraft-cli with --features odbc)".into(),
        );
    }
    let sql = o.odbc_sql.as_deref().ok_or("--odbc-dsn needs --odbc-sql")?;
    let user = o.odbc_user.as_deref().unwrap_or("");
    let password = odbc_password(dsn)?;
    engine::odbc::query(dsn, user, &password, sql, &d.db.locale)
        .map_err(|(code, m)| format!("{m} (error {code})"))
}

/// `BASECRAFT_ODBC_PASSWORD`, else a line typed at a prompt (only on a
/// terminal: a `session` reads its commands from stdin), else none.
/// Never printed.
fn odbc_password(dsn: &str) -> Res<String> {
    use std::io::IsTerminal;
    if let Ok(pw) = std::env::var("BASECRAFT_ODBC_PASSWORD") {
        return Ok(pw);
    }
    if !std::io::stdin().is_terminal() {
        return Ok(String::new());
    }
    eprint!("ODBC password for {dsn}: ");
    let mut line = String::new();
    std::io::stdin()
        .read_line(&mut line)
        .map_err(|e| e.to_string())?;
    Ok(line.trim_end_matches(['\r', '\n']).to_string())
}

/// `import`: a file, a folder, or (`source` `None`) an ODBC query.
pub fn import_file(d: &mut Doc, table: &str, source: Option<&str>, o: &Opts) -> Res<Json> {
    let tid = d.table(table)?.id;
    let cs = charset(o)?;
    let (source, rows) = match (source, o.odbc_dsn.as_deref()) {
        (None, Some(dsn)) => (dsn, Some(odbc_rows(d, dsn, o)?)),
        (Some(s), None) => (s, None),
        (None, None) => return Err("import: missing source file (or --odbc-dsn)".into()),
        _ => return Err("import: give a source file or --odbc-dsn, not both".into()),
    };
    let odbc = rows.is_some();
    let folder = !odbc && std::path::Path::new(source).is_dir();
    let format = if folder || odbc {
        Format::Tab
    } else {
        format_of(o.format.as_deref(), Some(source))?
    };
    // The style sheet's text (a file or an HTTP URL).
    let xsl = match &o.xsl {
        Some(_) if format != Format::Xml => return Err("--xsl needs an XML source".into()),
        Some(x) => Some(engine::charset::decode(
            &remote::http::read(x)?,
            Charset::Utf8,
        )),
        None => None,
    };
    // A folder (IO-06): its pictures and the files of the other kind.
    let mut pictures = Default::default();
    let mut skipped_files = 0;
    let rows = if let Some(rows) = rows {
        rows
    } else if folder {
        let f = fmstore::textio::FolderOptions {
            subfolders: o.subfolders,
            pictures: !o.text_files,
            by_reference: o.reference,
        };
        let src =
            engine::import::read_folder(&fmstore::runtime::RealFs, std::path::Path::new(source), f)
                .map_err(|code| match code {
                    fmstore::folderimport::NONE_FOUND => {
                        format!("{} (error {code})", fmstore::folderimport::NONE_FOUND_ALERT)
                    }
                    _ => format!("{source}: folder not found (error {code})"),
                })?;
        pictures = src.pictures;
        skipped_files = src.skipped;
        src.rows
    } else {
        let bytes = fmstore::session::read_path(source).map_err(|e| format!("{source}: {e}"))?;
        if format == Format::Fmp12 {
            // One table of another FileMaker file (--source-table, else the first).
            let tables = engine::import::fmp12_source(&bytes, &d.db.locale)?;
            let pick = tables.into_iter().find(|t| {
                o.source_table
                    .as_deref()
                    .is_none_or(|n| t.0.eq_ignore_ascii_case(n))
            });
            pick.ok_or_else(|| format!("{source}: no such source table"))?
                .1
        } else {
            let read = Options {
                format,
                charset: cs,
                delimiter: o.delimiter,
                stylesheet: xsl,
                ..Default::default()
            };
            engine::import::read_source(&read, &bytes)?
        }
    };
    // FileMaker files, XML, DBF, folders and ODBC name their fields in the first row.
    let names =
        o.names || folder || odbc || matches!(format, Format::Fmp12 | Format::Xml | Format::Dbf);
    let mapping = if o.by_name || (names && o.map.is_empty()) {
        Mapping::ByName
    } else {
        Mapping::ByOrder(o.map.clone())
    };
    let mode = match o.mode.as_deref().unwrap_or("add") {
        "add" => Mode::Add,
        "update" => Mode::Update {
            match_fields: o.matches.clone(),
            add_remaining: o.add_remaining,
        },
        "replace" => Mode::Replace {
            add_remaining: o.add_remaining,
        },
        m => return Err(format!("unknown import mode {m:?} (add, update, replace)")),
    };
    let found = found_set(d, d.table(table)?, &o.query)?;
    let opts = Options {
        format,
        first_row_names: names,
        mapping,
        mode,
        auto_enter: !o.no_auto_enter,
        charset: cs,
        delimiter: o.delimiter,
        split_repetitions: o.split_repetitions,
        pictures,
        stylesheet: None,
        odbc,
    };
    let r = import(&mut d.db, tid, &found, rows, &opts);
    // Records the account may not change are counted as skipped.
    let code = d.db.last_denied();
    let r = r.map_err(|e| match code {
        Some(c) => format!("{e} (error {c})"),
        None => e,
    })?;
    let t = d.db.table(tid).ok_or("no table")?;
    Ok(json!({
        "table": t.name,
        "added": r.added.len(),
        "updated": r.updated.len(),
        "skipped": r.skipped,
        "skipped_files": skipped_files,
        "added_ids": r.added,
        "updated_ids": r.updated,
        "validation_errors": r.errors.iter().map(|e| json!({
            "row": e.row,
            "field": t.field(e.field).map(|f| f.name.clone()),
            "rule": format!("{:?}", e.rule),
            "record_skipped": e.skipped,
        })).collect::<Vec<_>>(),
    }))
}

pub fn print_pdf(d: &Doc, layout: &str, o: &Opts) -> Res<Json> {
    if !d.db.can_print() {
        return Err(format!(
            "{} (error {})",
            engine::DENIED_MESSAGE,
            engine::RECORD_DENIED
        ));
    }
    let l =
        d.db.layouts
            .iter()
            .find(|l| l.name.eq_ignore_ascii_case(layout) && l.table_occurrence != 0)
            .filter(|l| d.db.layout_access(l.id) != fmp12::security::NO_ACCESS)
            .ok_or_else(|| format!("no layout named {layout:?}"))?;
    let t =
        d.db.table_of((l.table_occurrence & 0xFFF) as u32)
            .ok_or("layout has no table")?;
    let mut found = found_set(d, t, &o.query)?;
    found.truncate(o.query.limit.unwrap_or(usize::MAX));
    let sort = sort_keys(d, t, &o.query)?;
    let mut paper = match o.paper.as_deref().unwrap_or("letter") {
        "letter" => print::Paper::letter(),
        "a4" => print::Paper::a4(),
        p => return Err(format!("unknown paper {p:?} (letter, a4)")),
    };
    if o.landscape {
        paper = paper.landscape();
    }
    if let Some(m) = o.margin {
        paper = paper.with_margins(m);
    }
    let out = o.out.as_deref().ok_or("print-pdf needs -o <file.pdf>")?;
    // The layouts carry their charts (`fmstore::charts`).
    let charts = print::Charts::new();
    let (bytes, pages) = print::pdf(&d.db, &charts, l.id, &found, &sort, &paper, None)?;
    std::fs::write(out, &bytes).map_err(|e| format!("{out}: {e}"))?;
    Ok(json!({ "path": out, "pages": pages, "records": found.len(), "layout": l.name }))
}

#[cfg(test)]
mod tests {
    use crate::{Doc, opts, run};

    fn args(v: &[&str]) -> crate::Opts {
        opts(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap()
    }

    /// `import --xsl`: an XML source of another grammar through a style
    /// sheet; `--xsl` without XML and a file with `--odbc-dsn` refused.
    #[test]
    fn import_xml_with_style_sheet() {
        let dir = std::env::temp_dir().join(format!("basecraft-xsl-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = |n: &str| dir.join(n).to_str().unwrap().to_string();
        crate::schema::new_file(&p("db.fmp12"), "People").unwrap();
        let mut d = Doc::open(&p("db.fmp12"), None).unwrap();
        run(&mut d, "schema", &args(&["add-field", "People", "Name"])).unwrap();
        run(&mut d, "schema", &args(&["add-field", "People", "City"])).unwrap();
        std::fs::write(
            p("in.xml"),
            r#"<people><person city="Paris"><name>Ann</name></person><person city="Lyon"><name>Bob</name></person></people>"#,
        )
        .unwrap();
        std::fs::write(
            p("in.xsl"),
            r#"<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
  <xsl:template match="/">
    <FMPXMLRESULT xmlns="http://www.filemaker.com/fmpxmlresult">
      <METADATA><FIELD NAME="Name"/><FIELD NAME="City"/></METADATA>
      <RESULTSET>
        <xsl:for-each select="people/person">
          <ROW><COL><DATA><xsl:value-of select="name"/></DATA></COL><COL><DATA><xsl:value-of select="@city"/></DATA></COL></ROW>
        </xsl:for-each>
      </RESULTSET>
    </FMPXMLRESULT>
  </xsl:template>
</xsl:stylesheet>"#,
        )
        .unwrap();
        let r = run(
            &mut d,
            "import",
            &args(&["People", &p("in.xml"), "--xsl", &p("in.xsl")]),
        )
        .unwrap();
        assert_eq!(r["added"], 2, "{r}");
        let r = run(&mut d, "records", &args(&["People", "--find", "City=Lyon"])).unwrap();
        assert!(r.to_string().contains("Bob"), "{r}");
        std::fs::write(p("in.csv"), "a,b\r\n").unwrap();
        let bad = |a: &[&str]| {
            run(
                &mut Doc::open(&p("db.fmp12"), None).unwrap(),
                "import",
                &args(a),
            )
        };
        assert!(bad(&["People", &p("in.csv"), "--xsl", &p("in.xsl")]).is_err());
        assert!(bad(&["People", &p("in.csv"), "--odbc-dsn", "Invented"]).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    /// SEC-02: a read-only account changes no schema, gets no XML copy and
    /// imports nothing, through any command; the schema of a file opened
    /// with full access changes.
    #[test]
    fn commands_keep_to_the_privileges() {
        use fmp12::security::{Account, Security, save};
        let dir = std::env::temp_dir().join(format!("basecraft-priv-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = |n: &str| dir.join(n).to_str().unwrap().to_string();
        let blank = include_bytes!("../../fmp12/assets/blank.fmp12").to_vec();
        let f = fmp12::File::from_bytes(blank).unwrap();
        let s = Security::load(&f).unwrap();
        let mut new = s.clone();
        new.add_account(Account::new("ro", "test123", 3));
        std::fs::write(
            p("db.fmp12"),
            save(&f, &s.login("Admin", "").unwrap(), &new).unwrap(),
        )
        .unwrap();
        std::fs::write(p("in.csv"), "x\r\n").unwrap();
        let mut admin = Doc::open(&p("db.fmp12"), None).unwrap();
        let table = admin.db.tables[0].name.clone();
        run(&mut admin, "schema", &args(&["add-field", &table, "Extra"])).unwrap();
        let login = crate::Login {
            account: "ro".into(),
            password: "test123".into(),
        };
        let mut d = Doc::open(&p("db.fmp12"), Some(&login)).unwrap();
        let before = d.file.bytes().to_vec();
        for (cmd, a) in [
            ("schema", vec!["add-field", &*table, "Extra"]),
            ("schema", vec!["add-table", "Extra"]),
            ("import", vec![&*table, &p("in.csv")]),
        ] {
            let e = run(&mut d, cmd, &args(&a)).unwrap_err();
            assert!(e.contains(engine::DENIED_MESSAGE), "{cmd}: {e}");
        }
        assert!(d.save_xml(&p("out.xml")).is_err());
        assert!(!dir.join("out.xml").exists());
        assert_eq!(*d.file.bytes(), before[..]);
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn odbc_options() {
        let o = args(&[
            "People",
            "--odbc-dsn",
            "Invented DSN",
            "--odbc-user",
            "someone",
            "--odbc-sql",
            "SELECT 1",
        ]);
        assert_eq!(o.rest, ["People"]);
        assert_eq!(o.odbc_dsn.as_deref(), Some("Invented DSN"));
        assert_eq!(o.odbc_user.as_deref(), Some("someone"));
        assert_eq!(o.odbc_sql.as_deref(), Some("SELECT 1"));
        let pw = ["People", "--odbc-password", "invented"].map(String::from);
        assert!(opts(&pw).is_err());
        // No --odbc-sql: refused before any driver is asked.
        let mut d = {
            let dir = std::env::temp_dir().join(format!("basecraft-odbc-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let f = dir.join("db.fmp12").to_str().unwrap().to_string();
            crate::schema::new_file(&f, "People").unwrap();
            Doc::open(&f, None).unwrap()
        };
        let e = run(
            &mut d,
            "import",
            &args(&["People", "--odbc-dsn", "Invented"]),
        );
        assert!(e.is_err());
    }

    /// Import, export and print through the command dispatcher (skipped
    /// without the FileMaker templates).
    #[test]
    fn import_export_print_on_template() {
        let path = r"C:\Program Files\FileMaker\FileMaker Pro\DynamicTemplates\Contacts\en.fmp12";
        if !std::path::Path::new(path).exists() {
            return;
        }
        let dir = std::env::temp_dir().join(format!("basecraft-io-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let csv = dir.join("in.csv");
        std::fs::write(
            &csv,
            "First Name,Last Name\r\nAda,Lovelace\r\nAlan,Turing\r\n",
        )
        .unwrap();
        let mut d = Doc::open(path, None).unwrap();
        let args = |v: &[&str]| opts(&v.iter().map(|s| s.to_string()).collect::<Vec<_>>()).unwrap();
        let r = run(
            &mut d,
            "import",
            &args(&["Contacts", csv.to_str().unwrap(), "--names"]),
        )
        .unwrap();
        assert_eq!(r["added"], 2);
        // Custom delimiter and Mac Roman; a DBF export read back.
        let semi = dir.join("in.txt");
        std::fs::write(&semi, b"First Name;Last Name\r\nZo\x91;Curie\r\n").unwrap();
        let src = semi.to_str().unwrap();
        let flags = ["--names", "--delimiter", ";", "--charset", "mac"];
        let r = run(
            &mut d,
            "import",
            &args(&[&["Contacts", src][..], &flags].concat()),
        )
        .unwrap();
        assert_eq!(r["added"], 1);
        let dbf = dir.join("out.dbf");
        let out = dbf.to_str().unwrap();
        let find = ["--find", "Last Name=Curie", "--field", "First Name"];
        run(
            &mut d,
            "export",
            &args(&[&["Contacts", "-o", out][..], &find].concat()),
        )
        .unwrap();
        let rows =
            engine::import::read_rows(engine::export::Format::Dbf, &std::fs::read(&dbf).unwrap());
        assert_eq!(rows.unwrap()[1], ["Zoë"]);
        let r = run(
            &mut d,
            "export",
            &args(&[
                "Contacts",
                "--field",
                "Last Name",
                "--sort",
                "Last Name:desc",
                "--format",
                "tab",
            ]),
        )
        .unwrap();
        assert_eq!(r["content"], "Turing\r\nLovelace\r\nCurie\r\n");
        // eval runs in the found set of --find/--sort (Get flags answered).
        let r = run(
            &mut d,
            "eval",
            &args(&[
                "Get ( RecordNumber ) & \"/\" & Get ( FoundCount ) & \" \" & GetNthRecord ( ${Last Name} ; 2 )",
                "--table",
                "Contacts",
                "--sort",
                "Last Name:desc",
            ]),
        )
        .unwrap();
        assert_eq!(r["result"], "1/3 Lovelace");
        let pdf = dir.join("out.pdf");
        let r = run(
            &mut d,
            "print-pdf",
            &args(&["Contact List", "-o", pdf.to_str().unwrap(), "--paper", "a4"]),
        )
        .unwrap();
        assert_eq!(r["pages"], 1);
        assert!(std::fs::read(&pdf).unwrap().starts_with(b"%PDF-"));
        std::fs::remove_dir_all(&dir).ok();
    }
}
