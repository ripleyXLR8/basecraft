//! Import Records from comma-separated text, tab-separated text, custom-
//! separated text, Merge, Excel `.xlsx`, FMPXMLRESULT XML, dBASE DBF,
//! another FileMaker file or a folder of files: map source columns to fields
//! by name or by order, then add records, update matching records, or
//! replace the found set's data.
//!
//! A source value holding group separators (0x1D, as FileMaker exports a
//! repeating field) or several `DATA` elements (FMPXMLRESULT) goes into the
//! target field's repetitions, or into separate records with
//! [`Options::split_repetitions`].

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::Path;

use fmp12::schema::{DataType, FieldKind};
use fmstore::runtime::FileSystem;
use fmstore::textio::FolderOptions;

use crate::charset::{self, Charset};
use crate::export::{Format, GROUP_SEPARATOR, VERTICAL_TAB};
use crate::{Database, Rule, rep_key, repetitions, stored_text};

/// Parses a UTF-8 source file into rows of cells (see [`read_rows_in`]).
pub fn read_rows(format: Format, bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    read_rows_in(format, bytes, Charset::Utf8, None)
}

/// Parses a source file in `charset` (a byte order mark overrides it) into
/// rows of cells. A vertical tab inside a value becomes a return again.
/// `delimiter`: custom-separated text, values separated by that character
/// (quoted values as in CSV). XML (FMPXMLRESULT) and DBF sources start with
/// a row of their field names; a repeating value's repetitions are joined
/// with the group separator.
pub fn read_rows_in(
    format: Format,
    bytes: &[u8],
    cs: Charset,
    delimiter: Option<char>,
) -> Result<Vec<Vec<String>>, String> {
    let text = || charset::decode(bytes, cs);
    let vt = |s: &str| s.replace(VERTICAL_TAB, "\r");
    let delimited = |d: char| {
        csv(&text(), d)
            .into_iter()
            .map(|r| r.iter().map(|c| vt(c)).collect())
            .collect()
    };
    match (format, delimiter) {
        (Format::Csv | Format::Merge | Format::Tab, Some(d)) => Ok(delimited(d)),
        (Format::Csv, None) => Ok(fmstore::textio::parse(
            &text(),
            fmstore::textio::Format::Csv,
        )),
        (Format::Merge, None) => Ok(fmstore::textio::parse(
            &text(),
            fmstore::textio::Format::Merge,
        )),
        (Format::Tab, None) => Ok(fmstore::textio::parse(
            &text(),
            fmstore::textio::Format::Tab,
        )),
        // IO-02 §2.6: the first sheet; a cell as written (a number's
        // digits), typed per field in `convert`. A missing cell is empty.
        (Format::Xlsx, _) => {
            use fmstore::xlsx::{CONVERT_ALERT, XCell, read_xlsx};
            let wb = read_xlsx(bytes).ok_or(CONVERT_ALERT)?;
            Ok(wb
                .rows
                .into_iter()
                .map(|r| {
                    r.into_iter()
                        .map(|c| match c {
                            Some(XCell::Text(s) | XCell::Num(s)) => s,
                            None => String::new(),
                        })
                        .collect()
                })
                .collect())
        }
        (Format::Xml, _) => xml_rows(bytes).map_err(|e| e.alert()),
        (Format::Dbf, _) => crate::dbf::read(bytes, cs),
        (Format::Json | Format::Html | Format::Fmp12, _) => Err(format!(
            "importing {format:?} is not supported here (FileMaker files: fmp12_source)"
        )),
    }
}

/// Rows of an FMPXMLRESULT document (IO-03 v1.2 §2.4, read by
/// [`fmstore::xmlimport`]): the `METADATA` field names, then one row per
/// `ROW`, a `COL`'s `DATA` texts joined with the group separator. The
/// text is kept as written (no conversion); CR LF and LF become returns.
/// Another grammar is 717, a document that does not parse 718.
pub fn xml_rows(bytes: &[u8]) -> Result<Vec<Vec<String>>, fmstore::xmlimport::XmlImportError> {
    let doc = fmstore::xmlimport::read_fmpxmlresult(bytes)?;
    let cell = |data: Vec<String>| {
        let mut v = data.join(&GROUP_SEPARATOR.to_string());
        v.truncate(v.trim_end_matches(GROUP_SEPARATOR).len());
        v.replace("\r\n", "\r").replace('\n', "\r")
    };
    let mut rows = vec![doc.fields];
    rows.extend(
        doc.rows
            .into_iter()
            .map(|r| r.into_iter().map(cell).collect()),
    );
    Ok(rows)
}

/// A folder source (IO-06, listed by [`fmstore::folderimport::scan`]): a
/// row of the source field names, then one row per file.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct FolderSource {
    pub rows: Vec<Vec<String>>,
    /// The embedded pictures (name, bytes) by source line (the names row
    /// is line 1); give them to [`Options::pictures`]. Their cell holds
    /// the file name.
    pub pictures: BTreeMap<usize, (String, Vec<u8>)>,
    /// Files of the other kind, not imported (error 700).
    pub skipped: usize,
}

/// Reads folder `dir` with IO-06's options: 100 when it is missing, 708
/// when it holds no file of the kind.
pub fn read_folder(fs: &dyn FileSystem, dir: &Path, o: FolderOptions) -> Result<FolderSource, u16> {
    use fmstore::folderimport::{Cell, PICTURE_SOURCES, TEXT_SOURCES, scan};
    let scan = scan(fs, dir, o)?;
    let names: &[&str] = if o.pictures {
        &PICTURE_SOURCES
    } else {
        &TEXT_SOURCES
    };
    let mut src = FolderSource {
        rows: vec![names.iter().map(|s| s.to_string()).collect()],
        skipped: scan.skipped,
        ..Default::default()
    };
    for row in scan.rows {
        let line = src.rows.len() + 1;
        let mut cells = Vec::new();
        for c in row {
            cells.push(match c {
                Cell::Text(t) => t,
                Cell::Embed { name, bytes } => {
                    src.pictures.insert(line, (name.clone(), bytes));
                    name
                }
            });
        }
        src.rows.push(cells);
    }
    Ok(src)
}

/// A table of a FileMaker import source: its name and rows.
pub type SourceTable = (String, Vec<Vec<String>>);

/// A FileMaker file as an import source: per table, its name and rows (a
/// row of field names, then one row per record). Values are written in
/// `locale` (the destination file's formats), so dates and numbers keep
/// their meaning between files of different languages; a repeating field's
/// repetitions are joined with the group separator. Summary and container
/// fields are left out.
pub fn fmp12_source(
    bytes: &[u8],
    locale: &fmp12::schema::Locale,
) -> Result<Vec<SourceTable>, String> {
    let file = fmp12::File::from_bytes(bytes.to_vec()).map_err(|e| e.to_string())?;
    let src = Database::load(&file).map_err(|e| e.to_string())?;
    Ok(src
        .tables
        .iter()
        .map(|t| {
            let fields: Vec<&crate::Field> = t
                .fields
                .iter()
                .filter(|f| f.kind != FieldKind::Summary && f.data_type != DataType::Container)
                .collect();
            let mut rows = vec![fields.iter().map(|f| f.name.clone()).collect()];
            rows.extend((0..t.records.len()).map(|r| {
                fields
                    .iter()
                    .map(|f| {
                        let mut reps: Vec<String> = (1..=repetitions(f))
                            .map(|n| stored_text(&src.value_rep(t.id, r, f.id, n), locale))
                            .collect();
                        while reps.len() > 1 && reps.last().is_some_and(|s| s.is_empty()) {
                            reps.pop();
                        }
                        reps.join(&GROUP_SEPARATOR.to_string())
                    })
                    .collect()
            }));
            (t.name.clone(), rows)
        })
        .collect())
}

/// Values separated by `delim` (comma-separated values): quoted values may
/// hold the delimiter, doubled quotes and line breaks; records end with CR,
/// LF or CR LF.
fn csv(s: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = s.chars().peekable();
    let mut any = false;
    while let Some(c) = chars.next() {
        any = true;
        match (quoted, c) {
            (true, '"') if chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            (true, '"') => quoted = false,
            (true, c) => cell.push(c),
            (false, '"') => quoted = true,
            (false, c) if c == delim => row.push(std::mem::take(&mut cell)),
            (false, '\r' | '\n') => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                row.push(std::mem::take(&mut cell));
                rows.push(std::mem::take(&mut row));
                any = false;
            }
            (false, c) => cell.push(c),
        }
    }
    if any {
        row.push(cell);
        rows.push(row);
    }
    rows
}

/// Which field each source column goes to.
#[derive(Debug, Clone, PartialEq, Default)]
pub enum Mapping {
    /// Columns go to the fields named in the first row (needs
    /// `first_row_names`); unknown names are skipped.
    #[default]
    ByName,
    /// Column *i* goes to the *i*-th of these field names (an empty name
    /// skips the column), or, when the list is empty, to the *i*-th field
    /// of the table in definition order.
    ByOrder(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Mode {
    /// Add every row as a new record.
    #[default]
    Add,
    /// Update the records of the found set whose match fields equal the
    /// row's; rows without a match are added when `add_remaining`. A row
    /// whose match fields are all empty matches no record.
    Update {
        match_fields: Vec<String>,
        add_remaining: bool,
    },
    /// Replace the data of the found set's records, row *i* into record *i*;
    /// rows beyond the found set are added when `add_remaining`.
    Replace { add_remaining: bool },
}

/// Import Records' options, as its dialogs and the script step's stored
/// options give them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Options {
    pub format: Format,
    pub first_row_names: bool,
    pub mapping: Mapping,
    pub mode: Mode,
    /// Apply auto-enter options (serials, stamps, calculations) to new and
    /// changed records.
    pub auto_enter: bool,
    /// Source character set (text formats, DBF); a byte order mark wins.
    pub charset: Charset,
    /// Custom-separated values: the field delimiter.
    pub delimiter: Option<char>,
    /// "Split values into separate records": a source value's repetitions
    /// become one record each (the other fields repeated in each), instead
    /// of "Keep values in the original record" (into the field's repetitions).
    pub split_repetitions: bool,
    /// A folder import's embedded pictures ([`FolderSource::pictures`]):
    /// the first column of their line goes into a container field as the
    /// picture, into another field as its name.
    pub pictures: BTreeMap<usize, (String, Vec<u8>)>,
    /// XML source: the XSL style sheet applied before reading (its text).
    pub stylesheet: Option<String>,
    /// An ODBC source (IO-05 §2.5): text into a date, time or timestamp
    /// field is read as typed entry ([`crate::odbc::entry`]).
    pub odbc: bool,
}

/// Parses a source file with `opts`' format, character set and delimiter.
/// An XML source with a style sheet is transformed first.
pub fn read_source(opts: &Options, bytes: &[u8]) -> Result<Vec<Vec<String>>, String> {
    if let (Format::Xml, Some(xsl)) = (opts.format, &opts.stylesheet) {
        let out = xslt(&charset::decode(bytes, opts.charset), xsl)?;
        return xml_rows(out.as_bytes()).map_err(|e| e.alert());
    }
    read_rows_in(opts.format, bytes, opts.charset, opts.delimiter)
}

/// XSL style sheets are not applied in the web build.
#[cfg(target_arch = "wasm32")]
pub fn xslt(_xml: &str, _xsl: &str) -> Result<String, String> {
    Err("XSL style sheets are not available in the browser".into())
}

/// Applies an XSL style sheet to an XML document (Import Records › XML
/// Data Source, "Specify XSL style sheet"); the result must be
/// FMPXMLRESULT to be imported. `xsl:include` and `xsl:import` are not
/// resolved.
#[cfg(not(target_arch = "wasm32"))]
pub fn xslt(xml: &str, xsl: &str) -> Result<String, String> {
    use xrust::item::{Item, Node, SequenceTrait};
    use xrust::parser::ParseError;
    use xrust::transform::context::StaticContextBuilder;
    use xrust::trees::smite::RNode;
    use xrust::xdmerror::{Error, ErrorKind};
    fn doc(s: &str) -> Result<RNode, Error> {
        let d = RNode::new_document();
        // Only the document's own namespace declarations.
        let undeclared = |_: &_| {
            Err(ParseError::MissingNameSpace {
                prefix: None,
                nsuri: None,
                message: None,
            })
        };
        xrust::parser::xml::parse(d.clone(), s, Some(undeclared))?;
        Ok(d)
    }
    let e = |e: Error| e.to_string();
    let src = doc(xml).map_err(e)?;
    let mut ctx = xrust::xslt::from_document(doc(xsl).map_err(e)?, None, doc, |_| {
        Err(Error::new(ErrorKind::NotImplemented, "not supported"))
    })
    .map_err(e)?;
    ctx.context(vec![Item::Node(src)], 0);
    ctx.result_document(RNode::new_document());
    let mut sc = StaticContextBuilder::new()
        .message(|_| Ok(()))
        .external(|_| Err(Error::new(ErrorKind::NotImplemented, "not supported")))
        .parser(|_| Err(Error::new(ErrorKind::NotImplemented, "not supported")))
        .build();
    Ok(ctx.evaluate(&mut sc).map_err(e)?.to_xml())
}

/// A validation failure on one source row.
#[derive(Debug, Clone, PartialEq)]
pub struct RowError {
    /// 1-based row number in the source (header row included).
    pub row: usize,
    pub field: u32,
    pub rule: Rule,
    /// The record was not imported (the field validates "always").
    pub skipped: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    /// Record ids of the added and updated records.
    pub added: Vec<u32>,
    pub updated: Vec<u32>,
    /// Rows not imported (no match, no room, or failed validation).
    pub skipped: usize,
    pub errors: Vec<RowError>,
    /// Indexes of the imported records: the found set FileMaker shows after an import.
    pub found: Vec<usize>,
}

/// The refusal of a source value the file has no key for.
pub const TOO_MANY_REPETITIONS: &str = "A source value has more than 255 repetitions, more than a file can store: nothing is imported.";

/// The last repetition a file can store (`fmstore::record::field_key`).
pub(crate) const LAST_REPETITION: u32 = 255;

/// Imports `rows` into `table`. `found` is the found set that Update and
/// Replace act on.
pub fn import(
    db: &mut Database,
    table: u32,
    found: &[usize],
    mut rows: Vec<Vec<String>>,
    opts: &Options,
) -> Result<Report, String> {
    let t = db.table(table).ok_or("no such table")?;
    let header = if opts.first_row_names && !rows.is_empty() {
        Some(rows.remove(0))
    } else {
        None
    };
    let first_row = if header.is_some() { 2 } else { 1 };
    let importable = |name: &str| {
        t.field_by_name(name)
            .filter(|f| f.kind == FieldKind::Normal)
            .map(|f| (f.id, f.data_type, repetitions(f)))
    };
    // Target (field, type, repetitions) per source column.
    let targets: Vec<Option<(u32, DataType, u32)>> = match &opts.mapping {
        Mapping::ByName => header
            .as_ref()
            .ok_or("mapping by name needs the first row to hold field names")?
            .iter()
            .map(|n| importable(n.trim()))
            .collect(),
        Mapping::ByOrder(names) if names.is_empty() => t
            .fields
            .iter()
            .filter(|f| f.kind == FieldKind::Normal)
            .map(|f| Some((f.id, f.data_type, repetitions(f))))
            .collect(),
        Mapping::ByOrder(names) => names
            .iter()
            .map(|n| {
                if n.is_empty() {
                    return Ok(None);
                }
                importable(n)
                    .map(Some)
                    .ok_or_else(|| format!("no importable field {n:?} in table {:?}", t.name))
            })
            .collect::<Result<_, String>>()?,
    };
    let match_ids: Vec<u32> = match &opts.mode {
        Mode::Update { match_fields, .. } => {
            if match_fields.is_empty() {
                return Err("update needs at least one match field".into());
            }
            match_fields
                .iter()
                .map(|n| {
                    let id = importable(n).ok_or_else(|| format!("no field {n:?}"))?.0;
                    targets
                        .iter()
                        .any(|x| x.is_some_and(|(f, _, _)| f == id))
                        .then_some(id)
                        .ok_or_else(|| format!("match field {n:?} is not mapped to a column"))
                })
                .collect::<Result<_, String>>()?
        }
        _ => Vec::new(),
    };
    let adds = match &opts.mode {
        Mode::Add => true,
        Mode::Update { add_remaining, .. } | Mode::Replace { add_remaining } => *add_remaining,
    };
    // A mapped field that may not be modified is left as it is, with no
    // message (FileMaker 26). 🔸 A match field with no access is refused:
    // the rows that match would tell its values.
    let access = |f: u32| db.field_access(table, f);
    let fixed: BTreeSet<u32> = (targets.iter().flatten().map(|x| x.0))
        .filter(|&f| access(f) != fmp12::security::MODIFIABLE)
        .collect();
    let no_access = |&f: &u32| access(f) == fmp12::security::NO_ACCESS;
    let denied = if match_ids.iter().any(no_access) {
        Some(crate::FIELD_DENIED)
    } else {
        (db.foreign(table).is_some() || adds && !db.can(crate::Action::Create, table, None))
            .then_some(crate::RECORD_DENIED)
    };
    if denied.is_some() {
        db.access.denied = denied;
        return Err(crate::DENIED_MESSAGE.into());
    }
    let ti = db
        .tables
        .iter()
        .position(|x| x.id == table)
        .ok_or("no such table")?;
    // Source line of each row (1-based, header included).
    let mut lines: Vec<usize> = (0..rows.len()).map(|k| first_row + k).collect();
    if opts.split_repetitions {
        let mut split = Vec::new();
        let mut split_lines = Vec::new();
        for (row, line) in rows.iter().zip(&lines) {
            let parts: Vec<Vec<&str>> = row
                .iter()
                .map(|c| c.split(GROUP_SEPARATOR).collect())
                .collect();
            let n = parts.iter().map(|p| p.len()).max().unwrap_or(1);
            for i in 0..n {
                split.push(
                    parts
                        .iter()
                        .map(|p| match p.as_slice() {
                            [one] => one.to_string(),
                            _ => p.get(i).map_or(String::new(), |s| s.to_string()),
                        })
                        .collect(),
                );
                split_lines.push(*line);
            }
        }
        rows = split;
        lines = split_lines;
    }
    // Before any record changes: a field may be defined with more
    // repetitions than its records can store.
    let beyond = |(tg, v): (&Option<(u32, DataType, u32)>, &String)| {
        tg.is_some_and(|(_, _, reps)| reps > LAST_REPETITION)
            && v.split(GROUP_SEPARATOR)
                .skip(LAST_REPETITION as usize)
                .any(|p| !p.is_empty())
    };
    if rows.iter().any(|r| targets.iter().zip(r).any(beyond)) {
        return Err(TOO_MANY_REPETITIONS.into());
    }
    let loc = db.locale.clone();
    let mut report = Report::default();
    let mut known = db.known(table);
    // Update mode: the found set's positions by match values, in order, so
    // that a row does not look at every record.
    let key_of = |vals: &BTreeMap<u32, String>| -> Vec<String> {
        match_ids
            .iter()
            .map(|f| {
                vals.get(f)
                    .map_or_else(String::new, |s| s.to_ascii_lowercase())
            })
            .collect()
    };
    let mut by_key: HashMap<Vec<String>, BTreeSet<usize>> = HashMap::new();
    let mut place: HashMap<usize, Vec<usize>> = HashMap::new();
    if matches!(opts.mode, Mode::Update { .. }) {
        for (i, &r) in found.iter().enumerate() {
            if !db.can(crate::Action::View, table, Some(r)) {
                continue;
            }
            by_key
                .entry(key_of(&db.tables[ti].records[r].values))
                .or_default()
                .insert(i);
            place.entry(r).or_default().push(i);
        }
    }
    for (k, row) in rows.iter().enumerate() {
        let line = lines[k];
        // (field, repetitions, stored text per repetition)
        let mut values: Vec<(u32, u32, Vec<String>)> = Vec::new();
        for (col, (tg, v)) in targets.iter().zip(row).enumerate() {
            let Some((f, dt, reps)) = *tg else { continue };
            let picture = opts
                .pictures
                .get(&line)
                .filter(|_| col == 0 && dt == DataType::Container);
            let mut texts = Vec::new();
            for p in v.split(GROUP_SEPARATOR).take(reps as usize) {
                texts.push(match picture {
                    Some((name, data)) => {
                        let c = calc::value::Container {
                            name: name.clone(),
                            data: data.clone(),
                            ..Default::default()
                        };
                        db.store_value(table, f, &calc::Value::Container(c))
                    }
                    None if opts.odbc
                        && matches!(dt, DataType::Date | DataType::Time | DataType::Timestamp) =>
                    {
                        crate::odbc::entry(p, dt, &loc)
                    }
                    None => convert(p, dt, opts.format, &loc),
                });
            }
            values.push((f, reps, texts));
        }
        let get = |f: u32| {
            values
                .iter()
                .find(|(x, _, _)| *x == f)
                .and_then(|(_, _, v)| v.first())
                .map_or("", |v| v.as_str())
        };
        let no_match = match_ids.iter().all(|&f| get(f).is_empty());
        // Records this row goes to; None = add a new one.
        let dest: Vec<usize> = match &opts.mode {
            Mode::Add => Vec::new(),
            Mode::Update { .. } if no_match => Vec::new(),
            Mode::Update { .. } => {
                let key: Vec<String> = match_ids
                    .iter()
                    .map(|&f| get(f).to_ascii_lowercase())
                    .collect();
                let hits = by_key.get(&key).into_iter().flatten();
                hits.map(|&i| found[i]).collect()
            }
            Mode::Replace { .. } => found.get(k).copied().into_iter().collect(),
        };
        let add = dest.is_empty() && adds;
        if dest.is_empty() && !add {
            report.skipped += 1;
            continue;
        }
        let targets_now: Vec<(usize, bool)> = if add {
            let r = db
                .new_record_with(table, opts.auto_enter)
                .ok_or(crate::DENIED_MESSAGE)?;
            vec![(r, true)]
        } else {
            dest.into_iter().map(|r| (r, false)).collect()
        };
        let mut skipped_row = false;
        for (r, new) in targets_now {
            if !new && !db.can(crate::Action::Edit, table, Some(r)) {
                db.access.denied = Some(crate::RECORD_DENIED);
                skipped_row = true;
                continue;
            }
            let before = db.tables[ti].records[r].values.clone();
            values.retain(|v| !fixed.contains(&v.0));
            for (f, reps, texts) in &values {
                for n in 1..=*reps {
                    let key = rep_key(*f, n);
                    let vals = &mut db.tables[ti].records[r].values;
                    match texts.get(n as usize - 1).filter(|s| !s.is_empty()) {
                        Some(v) => vals.insert(key, v.clone()),
                        None => vals.remove(&key),
                    };
                }
            }
            if opts.auto_enter {
                // Lookups whose match fields were imported, as FileMaker does.
                let changed: Vec<u32> = values.iter().map(|(f, _, _)| *f).collect();
                db.apply_lookups(table, r, Some(&changed));
                if !new {
                    db.touch(table, r);
                }
            }
            // Stored calculations follow the values imported (CAL-03).
            let keys = crate::stored::changed_keys(&before, &db.tables[ti].records[r].values);
            db.recalc(table, r, &keys);
            let old = (!new).then_some(&before);
            known.moved(old, Some(&db.tables[ti].records[r].values));
            db.release(table, r);
            let mut rejected = false;
            for e in db.validate_known(table, r, &known) {
                rejected |= e.always;
                report.errors.push(RowError {
                    row: line,
                    field: e.field,
                    rule: e.rule,
                    skipped: e.always,
                });
            }
            if rejected {
                skipped_row = true;
                known.moved(Some(&db.tables[ti].records[r].values), old);
                if new {
                    db.tables[ti].records.remove(r);
                } else {
                    db.tables[ti].records[r].values = before;
                }
                continue;
            }
            // A lookup or an auto-enter calculation may write a match field.
            if let Some(at) = place.get(&r) {
                let (was, is) = (key_of(&before), key_of(&db.tables[ti].records[r].values));
                if was != is {
                    for i in at {
                        by_key.entry(was.clone()).or_default().remove(i);
                        by_key.entry(is.clone()).or_default().insert(*i);
                    }
                }
            }
            let id = db.tables[ti].records[r].id;
            if new {
                report.added.push(id);
            } else {
                report.updated.push(id);
            }
            report.found.push(r);
        }
        if skipped_row {
            report.skipped += 1;
        }
    }
    Ok(report)
}

/// A source value as stored text: the first repetition only, Excel serials
/// and numbers rewritten in the file's formats.
fn convert(v: &str, dt: DataType, format: Format, loc: &fmp12::schema::Locale) -> String {
    let v = v.split(GROUP_SEPARATOR).next().unwrap_or("");
    // DBF dates are `YYYYMMDD`.
    if format == Format::Dbf && dt == DataType::Date && v.len() == 8 {
        let n = |r: std::ops::Range<usize>| v.get(r).and_then(|s| s.parse::<i64>().ok());
        if let (Some(y), Some(m), Some(d)) = (n(0..4), n(4..6), n(6..8)) {
            let day = calc::value::day_number(y, m, d);
            return stored_text(&calc::Value::Date(day), loc);
        }
    }
    // ponytail: the rows keep no cell types, so a text cell holding a
    // number is read as a number cell; keep XCell in the rows if that matters.
    if format != Format::Xlsx || v.parse::<f64>().is_err() {
        return v.to_string();
    }
    let cell = fmstore::xlsx::XCell::Num(v.to_string());
    let ty = crate::export::store_type(dt);
    fmstore::xlsx::import_text(&cell, ty, crate::format::elements(loc))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::{Export, columns};
    use crate::tests::{AMOUNT, CITY, NAME, NOTE, T, sample};

    fn opts(format: Format, mode: Mode) -> Options {
        Options {
            format,
            first_row_names: true,
            mapping: Mapping::ByName,
            mode,
            auto_enter: true,
            ..Default::default()
        }
    }

    #[test]
    fn parses_each_format() {
        type Case = (Format, &'static [u8], Vec<Vec<&'static str>>);
        let cases: [Case; 4] = [
            (
                Format::Csv,
                b"\"a\",\"b,c\"\r\n\"d \"\"q\"\"\",\"x\x0by\"\r\n",
                vec![vec!["a", "b,c"], vec!["d \"q\"", "x\ry"]],
            ),
            (
                Format::Csv,
                b"1,2\n3,\"4\n5\"",
                // IO-01: a line break inside quotes is a return (¶).
                vec![vec!["1", "2"], vec!["3", "4\r5"]],
            ),
            (
                Format::Tab,
                b"a\tb\r\nc\t\r\n",
                vec![vec!["a", "b"], vec!["c", ""]],
            ),
            (
                Format::Merge,
                b"\"N\"\r\n\"v\"\r\n",
                vec![vec!["N"], vec!["v"]],
            ),
        ];
        for (f, bytes, want) in cases {
            assert_eq!(read_rows(f, bytes).unwrap(), want, "{f:?}");
        }
        assert!(read_rows(Format::Json, b"[]").is_err());
    }

    /// Export every format that can be imported, import it into an empty
    /// copy, and compare the records.
    #[test]
    fn round_trip() {
        for format in [Format::Csv, Format::Tab, Format::Merge, Format::Xlsx] {
            let src = sample();
            let cols = columns(&src, T, &[]).unwrap();
            let found: Vec<usize> = (0..5).collect();
            let bytes = Export {
                db: &src,
                to: T,
                found: &found,
                columns: &cols,
                formatted: false,
                file_name: "",
                group_by: &[],
                charset: Default::default(),
                layout: None,
            }
            .write(format)
            .unwrap();
            let mut dst = sample();
            dst.tables[0].records.clear();
            let header = matches!(format, Format::Merge | Format::Xlsx);
            let o = Options {
                format,
                first_row_names: header,
                mapping: if header {
                    Mapping::ByName
                } else {
                    Mapping::ByOrder(Vec::new())
                },
                mode: Mode::Add,
                auto_enter: false,
                ..Default::default()
            };
            let rows = read_rows(format, &bytes).unwrap();
            let r = import(&mut dst, T, &[], rows, &o).unwrap();
            assert_eq!(r.added.len(), 5, "{format:?}");
            let want: Vec<_> = src.tables[0].records.iter().map(|r| &r.values).collect();
            let got: Vec<_> = dst.tables[0].records.iter().map(|r| &r.values).collect();
            // Tabs inside fields become spaces in tab-separated text, as in FileMaker.
            if format == Format::Tab {
                assert_eq!(got[3][&NOTE], "tab here");
                assert_eq!(got[..3], want[..3]);
            } else {
                assert_eq!(got, want, "{format:?}");
            }
        }
    }

    #[test]
    fn update_and_replace() {
        let mut db = sample();
        let rows = read_rows(Format::Csv, b"Name,City\r\nada,Turin\r\nZed,Nice\r\n").unwrap();
        let all: Vec<usize> = (0..5).collect();
        let mode = Mode::Update {
            match_fields: vec!["Name".into()],
            add_remaining: false,
        };
        let r = import(&mut db, T, &all, rows.clone(), &opts(Format::Csv, mode)).unwrap();
        assert_eq!((r.updated, r.added.len(), r.skipped), (vec![1], 0, 1));
        assert_eq!(db.tables[0].records[0].values[&CITY], "Turin");
        assert_eq!(db.tables[0].records[0].values[&AMOUNT], "10");

        let mode = Mode::Update {
            match_fields: vec!["Name".into()],
            add_remaining: true,
        };
        let r = import(&mut db, T, &all, rows.clone(), &opts(Format::Csv, mode)).unwrap();
        assert_eq!(r.added, vec![6]);

        let mut db = sample();
        let r = import(
            &mut db,
            T,
            &[3, 4],
            rows,
            &opts(
                Format::Csv,
                Mode::Replace {
                    add_remaining: false,
                },
            ),
        )
        .unwrap();
        assert_eq!(r.updated, vec![4, 5]);
        assert_eq!(db.tables[0].records[3].values[&NAME], "ada");
        assert_eq!(db.tables[0].records[4].values[&CITY], "Nice");
    }

    #[test]
    fn validation_and_auto_enter() {
        let mut db = sample();
        // Name: not empty, validated always; Amount: auto-enter serial.
        let name = &mut db.tables[0].fields[0].def.options;
        name.resize(26, 0);
        name[14] |= 1 << 2;
        name[15] |= 1 << 3;
        let amount = &mut db.tables[0].fields[1].def.options;
        amount.resize(26, 0);
        amount[11] |= 1 << 1;
        // Its next value (REC-06 `0C`).
        db.tables[0].fields[1].def.serial_next = "41".into();
        let rows = read_rows(Format::Csv, b"Name,City\r\nNew,Oslo\r\n,Nowhere\r\n").unwrap();
        let r = import(&mut db, T, &[], rows.clone(), &opts(Format::Csv, Mode::Add)).unwrap();
        assert_eq!(r.added, vec![6]);
        assert_eq!(r.skipped, 1);
        assert_eq!(
            r.errors,
            vec![RowError {
                row: 3,
                field: NAME,
                rule: Rule::NotEmpty,
                skipped: true
            }]
        );
        assert_eq!(db.tables[0].records.len(), 6);
        assert_eq!(db.tables[0].records[5].values[&AMOUNT], "41");
        let mut o = opts(Format::Csv, Mode::Add);
        o.auto_enter = false;
        import(&mut db, T, &[], rows, &o).unwrap();
        assert!(!db.tables[0].records[6].values.contains_key(&AMOUNT));
    }

    #[test]
    fn xml_dbf_delimiters_and_charsets() {
        // FMPXMLRESULT as exported, back into an empty copy (repetitions too).
        let src = crate::export::tests::repeating_sample();
        let o = crate::export::Options {
            format: Format::Xml,
            fields: vec!["Name".into(), "Note".into()],
            ..Default::default()
        };
        let xml = crate::export::export(&src, T, &[0, 1], None, "", &o).unwrap();
        let rows = read_rows(Format::Xml, &xml).unwrap();
        assert_eq!(rows[0], ["Name", "Note"]);
        assert_eq!(rows[1], ["Ada", "line 1\rline 2\u{1d}\u{1d}third"]);
        assert_eq!(rows[2], ["Bob \"B\"", ""]);
        let mut dst = crate::export::tests::repeating_sample();
        dst.tables[0].records.clear();
        let r = import(&mut dst, T, &[], rows, &opts(Format::Xml, Mode::Add)).unwrap();
        assert_eq!(r.added.len(), 2);
        assert_eq!(dst.tables[0].records[0].values, {
            let mut v = src.tables[0].records[0].values.clone();
            v.retain(|k, _| [NAME, NOTE, rep_key(NOTE, 3)].contains(k));
            v
        });
        assert!(read_rows(Format::Xml, b"<FMPDSORESULT/>").is_err());

        // DBF: names and dates as dBASE writes them.
        let o = crate::export::Options {
            format: Format::Dbf,
            fields: vec!["Name".into(), "Born".into()],
            ..Default::default()
        };
        let dbf = crate::export::export(&src, T, &[0], None, "", &o).unwrap();
        let rows = read_rows(Format::Dbf, &dbf).unwrap();
        assert_eq!(rows[1], ["Ada", "18151210"]);
        let mut dst = sample();
        let mut op = opts(Format::Dbf, Mode::Add);
        op.mapping = Mapping::ByOrder(vec!["Name".into(), "Born".into()]);
        import(&mut dst, T, &[], rows, &op).unwrap();
        assert_eq!(
            dst.tables[0].records[5].values[&crate::tests::BORN],
            "12/10/1815"
        );

        // Custom delimiter and Windows ANSI.
        let mut o = Options {
            format: Format::Tab,
            delimiter: Some(';'),
            charset: Charset::WindowsAnsi,
            ..Default::default()
        };
        let rows = read_source(&o, b"Zo\xEB;\"a;b\"\r\nx;y").unwrap();
        assert_eq!(rows, [vec!["Zoë", "a;b"], vec!["x", "y"]]);
        o.delimiter = None;
        o.charset = Charset::MacRoman;
        assert_eq!(read_source(&o, b"Zo\x91\tb").unwrap(), [vec!["Zoë", "b"]]);
    }

    #[test]
    fn repetitions_keep_or_split_and_empty_matches() {
        let mut db = crate::export::tests::repeating_sample();
        let rows = vec![
            vec!["Name".to_string(), "Note".to_string()],
            vec!["Zed".into(), "a\u{1d}b\u{1d}c\u{1d}d".into()],
        ];
        // Kept in one record: as many repetitions as the field has.
        let r = import(&mut db, T, &[], rows.clone(), &opts(Format::Csv, Mode::Add)).unwrap();
        let rec = &db.tables[0].records[r.found[0]].values;
        assert_eq!(
            [
                &rec[&NOTE],
                &rec[&rep_key(NOTE, 2)],
                &rec[&rep_key(NOTE, 3)]
            ],
            ["a", "b", "c"]
        );
        // Split: one record per value, the other fields repeated.
        let mut o = opts(Format::Csv, Mode::Add);
        o.split_repetitions = true;
        let r = import(&mut db, T, &[], rows, &o).unwrap();
        assert_eq!(r.added.len(), 4);
        let notes: Vec<_> = r
            .found
            .iter()
            .map(|&i| db.tables[0].records[i].values[&NOTE].clone())
            .collect();
        assert_eq!(notes, ["a", "b", "c", "d"]);
        assert!(
            r.found
                .iter()
                .all(|&i| db.tables[0].records[i].values[&NAME] == "Zed")
        );
        // A field of 300 repetitions: value 256 has no key in the file.
        let mut db = crate::export::tests::repeating_sample();
        db.tables[0].fields[4].def.options[24..26].copy_from_slice(&300u16.to_be_bytes());
        assert_eq!(repetitions(&db.tables[0].fields[4]), 300);
        let count = db.tables[0].records.len();
        let mut of = |n: usize| {
            let rows = vec![vec!["Note".into()], vec![vec!["a"; n].join("\u{1d}")]];
            import(&mut db, T, &[], rows, &opts(Format::Csv, Mode::Add)).map(|r| r.added.len())
        };
        assert_eq!(of(256), Err(TOO_MANY_REPETITIONS.into()));
        assert_eq!(of(255), Ok(1));
        assert_eq!(db.tables[0].records.len(), count + 1);
        // A row with empty match fields updates nothing.
        let mut db = sample();
        let all: Vec<usize> = (0..5).collect();
        let mode = Mode::Update {
            match_fields: vec!["Born".into()],
            add_remaining: false,
        };
        let rows = read_rows(Format::Csv, b"Born,City\r\n,Nowhere\r\n").unwrap();
        let r = import(&mut db, T, &all, rows, &opts(Format::Csv, mode)).unwrap();
        assert_eq!((r.updated.len(), r.skipped), (0, 1));
    }

    /// IO-06 through `fmstore::folderimport` on an in-memory folder:
    /// pictures by name then subfolders, the other kind skipped, embedded
    /// or by reference.
    #[test]
    fn folder_of_files() {
        use fmstore::runtime::MemFs;
        let dir = Path::new("/imp");
        let png = b"\x89PNG\r\n\x1a\n rest".to_vec();
        let mut fs = MemFs::default();
        for (p, b) in [
            ("/imp/b.png", png.clone()),
            ("/imp/a.png", png.clone()),
            ("/imp/t.txt", b"l1\r\nl2".to_vec()),
            ("/imp/sub/c.png", png.clone()),
        ] {
            fs.files.insert(p.into(), b);
        }
        let mut o = FolderOptions {
            subfolders: true,
            pictures: true,
            by_reference: false,
        };
        let src = read_folder(&fs, dir, o).unwrap();
        assert_eq!(src.rows[0], fmstore::folderimport::PICTURE_SOURCES);
        let names: Vec<&str> = src.rows[1..].iter().map(|r| r[1].as_str()).collect();
        assert_eq!(names, ["a.png", "b.png", "c.png"]);
        assert_eq!((src.skipped, src.pictures.len()), (1, 3));
        assert_eq!(src.rows[1][2], "file://imp/a.png");

        // The picture into a container field, the name and path as text.
        let mut db = sample();
        db.tables[0].fields[4] = crate::tests::field(NOTE, "Photo", 1, 6);
        let mut io = opts(Format::Tab, Mode::Add);
        io.mapping = Mapping::ByOrder(vec!["Photo".into(), "Name".into(), "City".into()]);
        io.pictures = src.pictures.clone();
        let r = import(&mut db, T, &[], src.rows.clone(), &io).unwrap();
        assert_eq!(r.added.len(), 3);
        let rec = r.found[0];
        let calc::Value::Container(p) = db.value(T, rec, NOTE) else {
            panic!("not a container");
        };
        assert_eq!((p.name.as_str(), p.data.as_slice()), ("a.png", &png[..]));
        assert_eq!(db.tables[0].records[rec].values[&NAME], "a.png");

        // Only a reference: `image:/` and the path.
        o.by_reference = true;
        let src = read_folder(&fs, dir, o).unwrap();
        assert!(src.pictures.is_empty());
        assert_eq!(src.rows[1][0], "image:/imp/a.png");

        // Text files; none in the subfolder (708); a missing folder (100).
        o.pictures = false;
        let src = read_folder(&fs, dir, o).unwrap();
        assert_eq!(src.rows[0], fmstore::folderimport::TEXT_SOURCES);
        assert_eq!(src.rows[1][..2], ["l1\rl2", "t.txt"]);
        assert_eq!(src.skipped, 3);
        assert_eq!(read_folder(&fs, Path::new("/imp/sub"), o), Err(708));
        assert_eq!(read_folder(&fs, Path::new("/nope"), o), Err(100));
    }

    #[test]
    fn mapping_errors() {
        let mut db = sample();
        let rows = vec![vec!["x".to_string()]];
        let mut o = opts(Format::Csv, Mode::Add);
        o.first_row_names = false;
        assert!(import(&mut db, T, &[], rows.clone(), &o).is_err());
        o.mapping = Mapping::ByOrder(vec!["Nope".into()]);
        assert!(import(&mut db, T, &[], rows, &o).is_err());
    }

    /// An XML source of another grammar, turned into FMPXMLRESULT by a
    /// style sheet (for-each, value-of on attributes and children).
    #[test]
    fn xml_with_style_sheet() {
        let xml = r#"<?xml version="1.0"?>
<people>
  <person city="Paris"><name>Ann</name></person>
  <person city="Lyon"><name>Bob</name></person>
</people>"#;
        let xsl = r#"<?xml version="1.0"?>
<xsl:stylesheet version="1.0" xmlns:xsl="http://www.w3.org/1999/XSL/Transform">
  <xsl:template match="/">
    <FMPXMLRESULT xmlns="http://www.filemaker.com/fmpxmlresult">
      <METADATA>
        <FIELD NAME="Name"/>
        <FIELD NAME="City"/>
      </METADATA>
      <RESULTSET>
        <xsl:for-each select="people/person">
          <ROW>
            <COL><DATA><xsl:value-of select="name"/></DATA></COL>
            <COL><DATA><xsl:value-of select="@city"/></DATA></COL>
          </ROW>
        </xsl:for-each>
      </RESULTSET>
    </FMPXMLRESULT>
  </xsl:template>
</xsl:stylesheet>"#;
        let mut o = opts(Format::Xml, Mode::Add);
        o.stylesheet = Some(xsl.into());
        assert_eq!(
            read_source(&o, xml.as_bytes()).unwrap(),
            vec![
                vec!["Name", "City"],
                vec!["Ann", "Paris"],
                vec!["Bob", "Lyon"]
            ]
        );
        let mut db = sample();
        let rows = read_source(&o, xml.as_bytes()).unwrap();
        let rep = import(&mut db, T, &[], rows, &o).unwrap();
        assert_eq!(rep.added.len(), 2);
        // Not a style sheet, or not FMPXMLRESULT once transformed.
        o.stylesheet = Some("<x/>".into());
        assert!(read_source(&o, xml.as_bytes()).is_err());
        o.stylesheet = Some(xsl.replace("FMPXMLRESULT", "OTHER"));
        assert!(read_source(&o, xml.as_bytes()).is_err());
    }

    /// IO-03 v1.2 §2.4 (M04–M08): only FMPXMLRESULT is read. FMPDSORESULT
    /// and other vocabularies are 717, a malformed document 718 with the
    /// parser's line and column; values are kept as written; a COL with
    /// several DATA keeps them as repetitions.
    #[test]
    fn xml_grammar_and_errors() {
        let dso = br#"<FMPDSORESULT><ROW><Name>Ann</Name></ROW></FMPDSORESULT>"#;
        assert_eq!(xml_rows(dso).unwrap_err().code(), 717);
        assert_eq!(xml_rows(b"<root><item/></root>").unwrap_err().code(), 717);
        let bad = "<FMPXMLRESULT><METADATA><FIELD NAME=\"t\">\n</METADATA></FMPXMLRESULT>";
        let e = xml_rows(bad.as_bytes()).unwrap_err();
        assert_eq!(e.code(), 718);
        assert!(
            e.alert().starts_with("Erreur d'analyse XML : "),
            "{}",
            e.alert()
        );
        assert_eq!(xml_rows(b"").unwrap_err().code(), 718);
        assert_eq!(
            read_rows(Format::Xml, dso).unwrap_err(),
            fmstore::xmlimport::GRAMMAR_ALERT
        );
        let ok = "<FMPXMLRESULT><METADATA><FIELD NAME=\"zz\"/><FIELD NAME=\"Amount\"/></METADATA>\
            <RESULTSET><ROW><COL><DATA>A</DATA><DATA>r2</DATA></COL><COL><DATA>1.5</DATA></COL></ROW>\
            </RESULTSET></FMPXMLRESULT>";
        let rows = xml_rows(ok.as_bytes()).unwrap();
        assert_eq!(rows, [vec!["zz", "Amount"], vec!["A\u{1d}r2", "1.5"]]);
    }
}
