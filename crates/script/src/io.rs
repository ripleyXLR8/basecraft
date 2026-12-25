//! Stored options of Import Records, Export Records, Insert Picture and
//! Insert File (FORMAT.md §8, decoded from steps FileMaker Pro 26 wrote),
//! and those steps run without a dialog when they name a file.
//!
//! * Import Records: bytes 22–23 the source (1 a file, 2 a folder, 4 XML,
//!   5 ODBC; the XML and ODBC sources in root key 134, [`import_source`]);
//!   step root key 132 = `len TO | action | options | charset | u16 n |
//!   n × (len 01 field, kind)`, one entry per source column, kind 0
//!   import, 1 skip, 2 match; root key 240 = `00 | u16 n | n × (len 01
//!   field, u8)` (a per-field option, not used); root key 134 = the
//!   source type (`TABS`…) and whether the first row is data, root key
//!   135 bytes 0–1 = the field names row (i16, -1 none).
//! * Export Records: root key 133 = `u16 n | n × (len TO, len 01 field,
//!   u16, len 01 id, len 01 summary field, u16) | u16 g | g × (len TO,
//!   len 01 field, u16, u8 selected) | formatting | charset | 01`.
//! * Insert Picture / Insert File: `0x800` store only a reference; Insert
//!   File's dialog options at [128] key 3 (storage), [129] key 3
//!   (compression), [130] key 3 (display), `0x200` when they are set.

use super::*;
use crate::datafiles::write_result;
use engine::export::Format;
use fmp12::scripts::RawParams;
use fmstore::textio::Map;

/// Option bits (record bytes 24–27).
pub const NO_DIALOG: u32 = 0x80;
/// Export Records: create folders.
pub const CREATE_FOLDERS: u32 = 0x200;
/// Insert Picture / Insert File: store only a reference.
pub const REFERENCE: u32 = 0x800;
/// Import Records: verify SSL certificates (HTTP sources).
pub const VERIFY_SSL: u32 = 0x1000_0000;
/// Import Records' sources (bytes 22–23).
pub const FOLDER: u16 = 2;
pub const XML: u16 = 4;
pub const ODBC: u16 = fmstore::odbcimport::SOURCE;
/// FileMaker's error codes: XSL transformation, ODBC client driver
/// initialization (no ODBC in this build), and IO-05's query rejected by
/// the driver (a data source that cannot be opened: 802). XML sources:
/// IO-03's 717 / 718 ([`fmstore::xmlimport`]).
pub const XSL_ERROR: u32 = 720;
pub const ODBC_UNAVAILABLE: u32 = engine::odbc::NOT_IN_BUILD as u32;
pub const ODBC_ERROR: u32 = fmstore::odbcimport::QUERY_ERROR as u32;

/// Import options byte (root key 132, byte 6); IO-04's bits from fmstore.
pub mod import_opt {
    pub const SPLIT_REPETITIONS: u8 = 0x01;
    pub const AUTO_ENTER: u8 = fmstore::textio::AUTO_ENTER;
    pub const MATCH_NAMES: u8 = fmstore::textio::BY_NAME;
    pub const ADD_REMAINING: u8 = fmstore::textio::ADD_REMAINING;
    pub const KEEP_CONTAINERS: u8 = 0x10;
    pub const KEEP_ORIGINAL: u8 = 0x20;
}

/// Import Records' stored mapping.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportSpec {
    /// The occurrence the records go to.
    pub to: u32,
    /// 0 add, 1 update existing records (XML "Replace"), 2 update
    /// matching records (XML "Update").
    pub action: u8,
    /// [`import_opt`] bits.
    pub options: u8,
    /// 0 Windows ANSI, 1 DOS, 2 Mac Roman, 3 Unicode (UTF-16), 5 UTF-8.
    pub charset: u8,
    /// Per source column: the target field and 0 import, 1 skip, 2 match.
    pub map: Vec<(u32, u8)>,
    /// The source row (0-based) holding field names, root key 135 bytes
    /// 0–1 (clipboard `<Profile FieldNameRow>`, -1 or no key: none). It
    /// and the rows before it are not imported: row 0 is the old "Don't
    /// import first record (contains field names)".
    pub field_name_row: Option<u16>,
}

/// Export Records' stored order.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ExportSpec {
    /// (occurrence, field) in export order.
    pub fields: Vec<(u32, u32)>,
    /// Group-by fields (occurrence, field), with whether each is ticked.
    pub group_by: Vec<(u32, u32, bool)>,
    /// "Apply current layout's data formatting".
    pub formatted: bool,
    /// 0 Windows ANSI, 1 DOS, 2 Macintosh, 3 UTF-16, 4 UTF-8.
    pub charset: u8,
}

struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        let (&b, rest) = self.0.split_first()?;
        self.0 = rest;
        Some(b)
    }
    fn u16(&mut self) -> Option<u16> {
        Some(u16::from_be_bytes([self.u8()?, self.u8()?]))
    }
    /// `len bytes`.
    fn chunk(&mut self) -> Option<&[u8]> {
        let n = self.u8()? as usize;
        let b = self.0.get(..n)?;
        self.0 = &self.0[n..];
        Some(b)
    }
    /// `len 03 D0 hi lo`.
    fn to(&mut self) -> Option<u32> {
        fmp12::graph::to_ref(self.chunk()?)
    }
    /// `len 01 path-int` (0 for `02 01 00`).
    fn field(&mut self) -> Option<u32> {
        fmp12::chunk::path_int(self.chunk()?.get(1..)?)
    }
}

/// Where an XML source or its style sheet is (root key 134).
#[derive(Debug, Clone, PartialEq)]
pub enum Loc {
    /// FileMaker paths: the XML's at [128] key 130, the style sheet's in
    /// key 134 (a path list).
    File(Vec<String>),
    /// An HTTP request (clipboard `XMLHttp` / `XSLHttp`).
    Url(String),
    /// A calculation giving a path or URL: the XML's at parameter 0, the
    /// style sheet's at parameter 1 (clipboard `XMLCalc` / `XSLCalc`).
    Calc(u32),
}

/// A password kept out of `Debug` output.
#[derive(Clone, PartialEq, Default)]
pub struct Secret(pub String);

impl std::fmt::Debug for Secret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.0.is_empty() { "\"\"" } else { "\"***\"" })
    }
}

/// Import Records' stored XML or ODBC source, as stored.
#[derive(Debug, Clone, PartialEq)]
pub enum StoredSource {
    Xml {
        xml: Option<Loc>,
        xsl: Option<Loc>,
    },
    Odbc {
        dsn: String,
        user: String,
        password: Secret,
        /// The SQL text; `None`: a calculation at parameter 0.
        query: Option<String>,
    },
}

/// A stored XML or ODBC source ready to read: calculations evaluated,
/// variables read. Paths are FileMaker path lists (lines tried in order)
/// or HTTP URLs.
#[derive(Debug, Clone, PartialEq)]
pub enum ImportSource {
    Xml {
        xml: String,
        xsl: Option<String>,
    },
    Odbc {
        dsn: String,
        user: String,
        password: Secret,
        sql: String,
    },
}

/// The stored XML or ODBC source. Root key 134 starts with the 4-byte
/// data type and two bytes (`00 01`), then for `XML `: the XML's kind (0
/// none, 1 file: its display name, 2 HTTP: the URL, 3 calculation), the
/// style sheet's kind (0 none, 1 file: a path list, 2 HTTP: the URL, 3
/// calculation). Strings are XOR 0x5A after a length of one byte, or of
/// two bytes with the top bit set (`81 30` = 304). `ODBC`: IO-05 v1.2's
/// key `86`, [`fmstore::odbcimport::Profile`] (no text query: a
/// calculation at parameter 0).
pub fn import_source(p: &RawParams) -> Option<StoredSource> {
    let b = p.get(&[], 134)?;
    if let Some(o) = fmstore::odbcimport::Profile::read(&b) {
        return Some(StoredSource::Odbc {
            dsn: o.dsn,
            user: o.user,
            password: Secret(o.password),
            query: o.query,
        });
    }
    let mut r = Reader(b.get(6..)?);
    fn text(r: &mut Reader) -> Option<String> {
        let mut n = r.u8()? as usize;
        if n & 0x80 != 0 {
            n = (n & 0x7f) << 8 | r.u8()? as usize;
        }
        let s = r.0.get(..n)?;
        r.0 = &r.0[n..];
        let s: Vec<u8> = s.iter().map(|c| c ^ 0x5A).collect();
        Some(String::from_utf8_lossy(&s).into_owned())
    }
    match b.get(..4)? {
        b"XML " => {
            let xml = match r.u8()? {
                1 => {
                    text(&mut r)?;
                    let list = p.get(&[128], 130)?;
                    Some(Loc::File(crate::files::decode_path_list(&list)))
                }
                2 => Some(Loc::Url(text(&mut r)?)),
                3 => Some(Loc::Calc(0)),
                _ => None,
            };
            let xsl = match r.u8().unwrap_or(0) {
                1 => Some(Loc::File(crate::files::decode_path_list(r.0))),
                2 => Some(Loc::Url(text(&mut r)?)),
                3 => Some(Loc::Calc(1)),
                _ => None,
            };
            Some(StoredSource::Xml { xml, xsl })
        }
        _ => None,
    }
}

/// The bytes of a FileMaker path list's first readable file, or of an
/// HTTP URL (GET).
fn read_source(host: &mut dyn Host, src: &str, verify: bool) -> Result<Vec<u8>, u32> {
    let lower = src.trim().to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return fetch(src.trim(), verify);
    }
    let mut last = crate::files::FILE_MISSING;
    for p in crate::files::candidates(src) {
        match host.file_read(p) {
            Ok(b) => return Ok(b),
            Err(e) => last = e,
        }
    }
    Err(last)
}

#[cfg(not(target_arch = "wasm32"))]
fn fetch(url: &str, verify: bool) -> Result<Vec<u8>, u32> {
    let failed = crate::net::curl::CONNECTION_FAILED;
    let r = remote::http::send(&remote::http::Request {
        method: "GET".into(),
        url: url.into(),
        verify,
        follow: true,
        ..Default::default()
    })
    .map_err(|_| failed)?;
    if r.status >= 400 {
        return Err(failed);
    }
    Ok(r.body)
}

/// No sockets in the web build: the dialog.
#[cfg(target_arch = "wasm32")]
fn fetch(_url: &str, _verify: bool) -> Result<Vec<u8>, u32> {
    Err(error::UNAVAILABLE)
}

pub fn import_spec(p: &RawParams) -> Option<ImportSpec> {
    let b = p.get(&[], 132)?;
    let mut r = Reader(&b);
    let mut s = ImportSpec {
        to: r.to()?,
        action: r.u8()?,
        options: r.u8()?,
        charset: r.u8()?,
        map: Vec::new(),
        field_name_row: p
            .get(&[], 135)
            .and_then(|b| u16::try_from(i16::from_be_bytes([*b.first()?, *b.get(1)?])).ok()),
    };
    for _ in 0..r.u16()? {
        s.map.push((r.field()?, r.u8()?));
    }
    Some(s)
}

pub fn export_spec(p: &RawParams) -> Option<ExportSpec> {
    let b = p.get(&[], 133)?;
    let mut r = Reader(&b);
    let mut s = ExportSpec::default();
    for _ in 0..r.u16()? {
        let (to, f) = (r.to()?, r.field()?);
        r.u16()?;
        r.field()?;
        r.field()?;
        r.u16()?;
        s.fields.push((to, f));
    }
    for _ in 0..r.u16()? {
        let (to, f) = (r.to()?, r.field()?);
        r.u16()?;
        s.group_by.push((to, f, r.u8()? != 0));
    }
    s.formatted = r.u8()? != 0;
    s.charset = r.u8()?;
    Some(s)
}

/// The file type stored in root key 134 (key `86`, IO-01 v1.1 §2.6):
/// `TABS` tab, `COMS` CSV, `MRGE` merge; `None` for any other (the path's
/// extension decides then).
fn stored_format(p: &RawParams) -> Option<Format> {
    use fmstore::textio::Format as F;
    match fmstore::textio::format_of(&p.get(&[], 134)?)? {
        F::Tab => Some(Format::Tab),
        F::Csv => Some(Format::Csv),
        F::Merge => Some(Format::Merge),
        _ => None,
    }
}

/// The engine's character set for a step's stored number (0 Windows ANSI,
/// 1 DOS, 2 Macintosh, 3 Unicode, 4/5 UTF-8).
// ponytail: DOS maps to 7-bit ASCII (FileMaker's is likely code page 437).
pub fn step_charset(code: u8) -> engine::charset::Charset {
    use engine::charset::Charset as C;
    match code {
        0 => C::WindowsAnsi,
        1 => C::Ascii,
        2 => C::MacRoman,
        3 => C::Utf16,
        _ => C::Utf8,
    }
}

impl Engine {
    /// Import Records with no dialog and a stored file, XML source or
    /// ODBC query: the mapping as stored. `None`: FileMaker would ask (the
    /// host's dialog).
    pub(crate) fn import_stored(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
    ) -> Option<Result<Flow, u32>> {
        if s.options & NO_DIALOG == 0 {
            return None;
        }
        if matches!(s.arg, XML | ODBC) {
            return self.import_xml_odbc(host, frame, s);
        }
        if s.arg == FOLDER {
            return self.import_folder(host, frame, s);
        }
        if s.arg != 1 {
            return None;
        }
        let spec = import_spec(&s.raw_params)?;
        let path = self.paths(frame, s).into_iter().next()?;
        let bytes = match host.file_read(&path) {
            // No file system (the web build): the dialog.
            Err(error::UNAVAILABLE) => return None,
            r => r,
        };
        Some((|| {
            let format = Format::from_name(&path).unwrap_or(Format::Tab);
            let format = stored_format(&s.raw_params).unwrap_or(format);
            if format == Format::Xml {
                let rows = engine::import::xml_rows(&bytes?).map_err(|e| u32::from(e.code()))?;
                let src = (format, false);
                return self.import_rows(host, Some(&spec), rows, src, true, Default::default());
            }
            let o = engine::import::Options {
                format,
                charset: step_charset(spec.charset),
                ..Default::default()
            };
            let mut rows = engine::import::read_source(&o, &bytes?).map_err(|_| 100u32)?;
            // Rows before the field names row are excluded too.
            let before = spec.field_name_row.unwrap_or(0) as usize;
            rows.drain(..before.min(rows.len()));
            let names = spec.field_name_row.is_some();
            let src = (format, false);
            self.import_rows(host, Some(&spec), rows, src, names, Default::default())
        })())
    }

    /// Import Records with no dialog from a stored folder (IO-06, through
    /// `fmstore::folderimport`): the first line of the path list that
    /// exists; source field *n* goes to the *n*-th field marked Import.
    /// 700 after importing when files of the other kind were skipped.
    fn import_folder(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
    ) -> Option<Result<Flow, u32>> {
        let k86 = s.raw_params.get(&[], 134)?;
        let o = fmstore::textio::folder_options(&k86)?;
        let mut spec = import_spec(&s.raw_params)?;
        spec.map.retain(|m| m.1 != Map::Skip as u8);
        let mut src = Err(crate::files::FILE_MISSING);
        for p in self.paths(frame, s) {
            src = host.folder_source(&p, o);
            if src != Err(crate::files::FILE_MISSING) {
                break;
            }
        }
        if src == Err(error::UNAVAILABLE) {
            return None;
        }
        Some(src.and_then(|src| {
            let tab = (Format::Tab, false);
            let flow = self.import_rows(host, Some(&spec), src.rows, tab, true, src.pictures)?;
            match src.skipped {
                0 => Ok(flow),
                _ => Err(u32::from(fmstore::folderimport::SKIPPED)),
            }
        }))
    }

    /// The stored XML or ODBC source with its calculations evaluated and
    /// its variables read (`None`: the step stores none).
    pub(crate) fn import_source(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
    ) -> Result<Option<ImportSource>, u32> {
        let Some(src) = import_source(&s.raw_params) else {
            return Ok(None);
        };
        let mut loc = |e: &mut Self, l: Option<Loc>| -> Result<Option<String>, u32> {
            Ok(match l {
                None => None,
                Some(Loc::Url(u)) => Some(u),
                Some(Loc::File(paths)) => Some(
                    paths
                        .iter()
                        .map(|p| match p.starts_with('$') {
                            true => {
                                crate::datafiles::variable(&e.session.globals, frame, p).to_text()
                            }
                            false => p.clone(),
                        })
                        .collect::<Vec<_>>()
                        .join("\r"),
                ),
                Some(Loc::Calc(i)) => match s.raw_params.calc(i) {
                    Some(c) => Some(e.eval(host, frame, &c)?.to_text()),
                    None => None,
                },
            })
        };
        Ok(Some(match src {
            StoredSource::Xml { xml, xsl } => match loc(self, xml)? {
                Some(xml) => ImportSource::Xml {
                    xml,
                    xsl: loc(self, xsl)?,
                },
                None => return Ok(None),
            },
            StoredSource::Odbc {
                dsn,
                user,
                password,
                query,
                ..
            } => ImportSource::Odbc {
                dsn,
                // IO-05 §2.6: typed credentials are kept as literals.
                user: fmstore::odbcimport::unliteral(&user),
                password: Secret(fmstore::odbcimport::unliteral(&password.0)),
                sql: match query {
                    Some(q) => q,
                    None => loc(self, Some(Loc::Calc(0)))?.unwrap_or_default(),
                },
            },
        }))
    }

    /// Import Records with no dialog from a stored XML source (through its
    /// style sheet) or ODBC query. Without a stored mapping the columns go
    /// to the current table's fields of the same name.
    fn import_xml_odbc(
        &mut self,
        host: &mut dyn Host,
        frame: &mut Frame,
        s: &Step,
    ) -> Option<Result<Flow, u32>> {
        let src = match self.import_source(host, frame, s) {
            Ok(src) => src?,
            Err(e) => return Some(Err(e)),
        };
        let verify = s.options & VERIFY_SSL != 0;
        let odbc = matches!(src, ImportSource::Odbc { .. });
        let rows = match src {
            ImportSource::Xml { xml, xsl } => (|| {
                let text = |b: Vec<u8>| engine::charset::decode(&b, engine::charset::Charset::Utf8);
                let xml = read_source(host, &xml, verify)?;
                let xml = match xsl {
                    Some(x) => {
                        let xsl = text(read_source(host, &x, verify)?);
                        engine::import::xslt(&text(xml), &xsl)
                            .map_err(|_| XSL_ERROR)?
                            .into_bytes()
                    }
                    None => xml,
                };
                engine::import::xml_rows(&xml).map_err(|e| u32::from(e.code()))
            })(),
            ImportSource::Odbc { .. } if !engine::odbc::AVAILABLE => Err(ODBC_UNAVAILABLE),
            ImportSource::Odbc {
                dsn,
                user,
                password,
                sql,
            } => {
                // IO-05 §2.6: 802 for a data source that cannot be
                // opened, 1408 for a query the driver rejects.
                let loc = host.db().locale.clone();
                engine::odbc::query(&dsn, &user, &password.0, &sql, &loc)
                    .map_err(|(code, _)| u32::from(code))
            }
        };
        Some(match rows {
            // No file system or sockets (the web build): the dialog.
            Err(error::UNAVAILABLE) => return None,
            Err(e) => Err(e),
            Ok(rows) => {
                let spec = import_spec(&s.raw_params);
                self.import_rows(
                    host,
                    spec.as_ref(),
                    rows,
                    (Format::Xml, odbc),
                    true,
                    Default::default(),
                )
            }
        })
    }

    /// Imports `rows` with the stored mapping, or (none stored) into the
    /// current table by field names. IO-03: a stored "match field names"
    /// maps a source with a names row by name. `pictures`: a folder's.
    /// `source`: the rows' format, and whether they come from ODBC.
    fn import_rows(
        &mut self,
        host: &mut dyn Host,
        spec: Option<&ImportSpec>,
        rows: Vec<Vec<String>>,
        source: (Format, bool),
        first_row_names: bool,
        pictures: std::collections::BTreeMap<usize, (String, Vec<u8>)>,
    ) -> Result<Flow, u32> {
        let (format, odbc) = source;
        self.commit(host)?;
        let (table, layout_to, _) = Self::context(host);
        let auto_enter = self.auto_enter();
        let db = host.db();
        let t = db
            .table_of(spec.map_or(layout_to, |s| s.to))
            .ok_or(error::FIELD_MISSING)?;
        let tid = t.id;
        let opts = match spec {
            None => engine::import::Options {
                format,
                first_row_names,
                auto_enter,
                ..Default::default()
            },
            Some(spec) => {
                let name = |f: u32| t.field(f).map_or(String::new(), |x| x.name.clone());
                let names: Vec<String> = spec
                    .map
                    .iter()
                    .map(|&(f, k)| match k == Map::Skip as u8 {
                        true => String::new(),
                        false => name(f),
                    })
                    .collect();
                let matching: Vec<String> = spec
                    .map
                    .iter()
                    .filter(|m| m.1 == Map::Match as u8)
                    .map(|m| name(m.0))
                    .collect();
                let add_remaining = spec.options & import_opt::ADD_REMAINING != 0;
                let mode = match spec.action {
                    1 => engine::import::Mode::Replace { add_remaining },
                    2 => engine::import::Mode::Update {
                        match_fields: matching,
                        add_remaining,
                    },
                    _ => engine::import::Mode::Add,
                };
                let by_name = format == Format::Xml && spec.options & import_opt::MATCH_NAMES != 0;
                engine::import::Options {
                    format,
                    first_row_names,
                    mapping: match by_name {
                        true => engine::import::Mapping::ByName,
                        false => engine::import::Mapping::ByOrder(names),
                    },
                    mode,
                    auto_enter: spec.options & import_opt::AUTO_ENTER != 0 && auto_enter,
                    charset: step_charset(spec.charset),
                    split_repetitions: spec.options & import_opt::SPLIT_REPETITIONS != 0,
                    ..Default::default()
                }
            }
        };
        let opts = engine::import::Options {
            pictures,
            odbc,
            ..opts
        };
        let found = if tid == table {
            host.window().found.clone()
        } else {
            Vec::new()
        };
        if host.db().foreign(tid).is_some() {
            return Err(engine::RECORD_DENIED);
        }
        let rep = engine::import::import(host.db(), tid, &found, rows, &opts)
            .map_err(|_| error::UNAVAILABLE)?;
        if tid == table {
            let w = host.window();
            w.found = rep.found;
            w.current = 0;
            w.sorted = false;
            w.sort.clear();
        }
        Ok(Flow::Next)
    }

    /// Export Records with no dialog and a stored file, in the order
    /// stored; the format from the file's extension.
    pub(crate) fn export_stored(
        &mut self,
        host: &mut dyn Host,
        frame: &Frame,
        s: &Step,
    ) -> Option<Result<Flow, u32>> {
        if s.options & NO_DIALOG == 0 {
            return None;
        }
        let spec = export_spec(&s.raw_params)?;
        let path = self.paths(frame, s).into_iter().next()?;
        Some((|| {
            self.commit(host)?;
            if !host.db().can_export() {
                return Err(9);
            }
            let (_, to, _) = Self::context(host);
            let found = host.window().found.clone();
            let file = host.window().host.file_name.clone();
            let layout = Some(host.window().layout);
            let db = host.db();
            let mut columns = Vec::new();
            for &(fto, f) in &spec.fields {
                let Some(t) = db.table_of(fto) else { continue };
                let Some(fd) = t.field(f) else { continue };
                let name = match db.occurrences.iter().find(|o| o.id == fto) {
                    Some(o) if fto != to => format!("{}::{}", o.name, fd.name),
                    _ => fd.name.clone(),
                };
                columns.push(engine::export::Column {
                    to: fto,
                    table: t.id,
                    field: f,
                    name,
                    data_type: fd.data_type,
                });
            }
            let group: Vec<u32> = spec.group_by.iter().filter(|g| g.2).map(|g| g.1).collect();
            // IO-01 v1.1 §2.6: the stored type, else the extension's;
            // tab-separated text otherwise.
            let format = stored_format(&s.raw_params)
                .or_else(|| Format::from_name(&path))
                .unwrap_or(Format::Tab);
            let file_name = format!("{file}.fmp12");
            let out = engine::export::Export {
                db,
                to,
                found: &found,
                columns: &columns,
                formatted: spec.formatted,
                file_name: &file_name,
                group_by: &group,
                charset: step_charset(spec.charset),
                layout,
            }
            .write(format)
            .map_err(|_| error::UNAVAILABLE)?;
            let folders = s.options & CREATE_FOLDERS != 0;
            write_result(host.file_write(&path, &out, folders), &path)
        })())
    }

    /// Export Field Contents to its stored file (`0x200` create folders):
    /// a container's file as is (by reference, the file it points to), or
    /// the text as UTF-16LE with a byte order mark and `¶` as CR (SCR-24
    /// §2.5); a missing folder without « create folders » is 800. `None`:
    /// no stored file, or no file system (the host asks).
    pub(crate) fn export_field_stored(
        &mut self,
        host: &mut dyn Host,
        frame: &Frame,
        s: &Step,
    ) -> Option<Result<Flow, u32>> {
        let path = self.paths(frame, s).into_iter().next()?;
        let f = s.inline_field()?;
        let (table, to, rec) = Self::context(host);
        let db = host.db();
        let t = db.table_of(f.to)?.id;
        let rec = rec?;
        let r = if t == table {
            rec
        } else {
            *db.related(to, rec, f.to).first()?
        };
        let rep = f.repetition.max(1) as u32;
        let v = db.shown_value(t, r, f.field, rep, None);
        let data = match v.unwrap_or_else(Value::empty) {
            Value::Container(c) if c.data.is_empty() && !c.path.is_empty() => {
                // A reference: the first of its paths that reads.
                let file = c.path.lines().find_map(|l| {
                    let l = l.trim();
                    let l = match l.strip_prefix("image") {
                        Some(rest) => format!("file{rest}"),
                        None => l.to_string(),
                    };
                    if l.starts_with("file") {
                        host.file_read(&l).ok()
                    } else {
                        None
                    }
                });
                match file {
                    Some(d) => d,
                    None => return Some(Err(crate::files::FILE_MISSING)),
                }
            }
            Value::Container(c) => c.data,
            v => utf16_text(&v.to_text()),
        };
        let folders = s.options & CREATE_FOLDERS != 0;
        match host.file_write(&path, &data, folders) {
            Err(error::UNAVAILABLE) => None,
            Err(crate::files::FILE_MISSING) if !folders => Some(Err(crate::files::FILE_WRITE)),
            r => Some(write_result(r, &path)),
        }
    }

    /// Insert Picture / Insert File from the stored file (`image:` paths
    /// read as `file:`); `None` when the step stores none.
    pub(crate) fn insert_stored(
        &mut self,
        host: &mut dyn Host,
        frame: &Frame,
        s: &Step,
    ) -> Option<Result<calc::value::Container, u32>> {
        let path = self.paths(frame, s).into_iter().next()?;
        let reference = s.options & REFERENCE != 0;
        // REC-08 v1.3 R06: Insert Picture by reference refuses a file path;
        // SCR-24 §2.4 (I04): embedded too.
        let picture = s.id == crate::INSERT_PICTURE;
        if picture && path.starts_with("file") {
            return Some(Err(crate::files::FILE_MISSING));
        }
        let path = match path.strip_prefix("image") {
            Some(rest) => format!("file{rest}"),
            None => path,
        };
        let data = match host.file_read(&path) {
            Err(error::UNAVAILABLE) => return None,
            r => r,
        };
        let data = match data {
            Ok(d) => d,
            Err(e) => return Some(Err(e)),
        };
        let name = path_name(&path).to_string();
        let path = if reference {
            Self::reference(host, &path, picture.then(|| image_size(&data)))
        } else {
            String::new()
        };
        Some(Ok(calc::value::Container {
            name,
            data,
            path,
            remote: String::new(),
        }))
    }

    /// The record text of an insert by reference (REC-08 v1.3 R01–R05):
    /// the path relative to the database's folder, then the absolute one
    /// (`fmstore::containers::reference_text`); a picture starts with its
    /// size.
    fn reference(host: &mut dyn Host, path: &str, picture: Option<(u16, u16)>) -> String {
        let folder = host.database_folder();
        let fm = |p: &std::path::Path| {
            let s = p.to_string_lossy().replace('\\', "/");
            if s.starts_with('/') {
                s
            } else {
                format!("/{s}")
            }
        };
        let Some((abs, _)) = crate::files::resolve(path, folder.as_deref()) else {
            return path.to_string();
        };
        let abs = fm(&abs);
        let relative = match &folder {
            Some(f) => fmstore::containers::relative_path(&fm(f), &abs),
            None => abs.clone(),
        };
        let platform = if cfg!(windows) { "win" } else { "mac" };
        fmstore::containers::reference_text(picture, &relative, &abs, platform)
    }
}

/// Export Field Contents' text (SCR-24 §2.5, E01): UTF-16LE after a byte
/// order mark, `¶` (CR, or a CR LF pair) written as one CR.
fn utf16_text(t: &str) -> Vec<u8> {
    let t = t.replace("\r\n", "\r").replace('\n', "\r");
    let mut out = vec![0xFF, 0xFE];
    out.extend(t.encode_utf16().flat_map(u16::to_le_bytes));
    out
}

/// A picture's width and height (`fmstore::containers::image_info`); 0, 0
/// for a file it does not read.
fn image_size(data: &[u8]) -> (u16, u16) {
    fmstore::containers::image_info(data).map_or((0, 0), |i| i.size)
}

/// The file name at the end of a path.
fn path_name(path: &str) -> &str {
    path.rsplit(['/', ':']).next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(key: u32, hex: &str) -> RawParams {
        let mut p = RawParams::default();
        let b = (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
            .collect();
        p.kv.insert((vec![], key), b);
        p
    }

    /// Bytes FileMaker Pro 26 wrote for Import Records [file:in.csv; Add;
    /// UTF-8; auto-enter; Task ← 1, Due Date skipped, Description ← 3].
    #[test]
    fn import_mapping_as_filemaker_wrote_it() {
        let p = raw(132, "0403d000020002050003020101000201020102010300");
        let s = import_spec(&p).unwrap();
        assert_eq!(s.to, 130);
        assert_eq!(
            (s.action, s.options, s.charset),
            (0, import_opt::AUTO_ENTER, 5)
        );
        assert_eq!(s.map, vec![(1, 0), (2, 1), (3, 0)]);
        // Update matching, add remaining, Mac Roman, Task the match field.
        let s = import_spec(&raw(132, "0403d00002010802000102010102")).unwrap();
        assert_eq!(
            (s.action, s.options, s.charset),
            (1, import_opt::ADD_REMAINING, 2)
        );
        assert_eq!(s.map, vec![(1, 2)]);
        let s = import_spec(&raw(132, "0403d00002020403000102010100")).unwrap();
        assert_eq!((s.action, s.options), (2, import_opt::MATCH_NAMES));
        assert_eq!(s.field_name_row, None);
        // Key 135 as FileMaker 26 wrote it: no names row, row 0, row 1.
        let mut p = raw(132, "0403d0000100020500020201060002010700");
        for (k135, row) in [
            ("ffffffffffff0153", None),
            ("0000ffffffff0153", Some(0)),
            ("0001ffffffff0153", Some(1)),
        ] {
            p.kv.insert(
                (vec![], 135),
                raw(135, k135).kv.into_values().next().unwrap(),
            );
            assert_eq!(import_spec(&p).unwrap().field_name_row, row);
        }
    }

    /// Export Records [file:o.htm; DOS; Task; grouped by Status, Category]
    /// and [file:out.csv; UTF-8; formatted; Task, Description].
    #[test]
    fn export_order_as_filemaker_wrote_it() {
        let p = raw(
            133,
            "00010403d000020201010001020100020100000100020403d000020201040001010403d00002020105000101000101",
        );
        let s = export_spec(&p).unwrap();
        assert_eq!(s.fields, vec![(130, 1)]);
        assert_eq!(s.group_by, vec![(130, 4, true), (130, 5, true)]);
        assert_eq!((s.formatted, s.charset), (false, 1));
        let p = raw(
            133,
            "00020403d00002020101000102010002010000010403d00002020103000102010002010000010000010401",
        );
        let s = export_spec(&p).unwrap();
        assert_eq!(s.fields, vec![(130, 1), (130, 3)]);
        assert!(s.group_by.is_empty());
        assert_eq!((s.formatted, s.charset), (true, 4));
    }

    /// Root key 134 as FileMaker Pro 26 wrote it for XML and ODBC sources
    /// (steps made in the Script Workspace or pasted, read back from the
    /// file and the clipboard).
    #[test]
    fn xml_and_odbc_sources_as_filemaker_wrote_them() {
        use StoredSource::*;
        let src = |hex: &str| import_source(&raw(134, hex)).unwrap();
        // XML file "people.xml" ([128] key 130), XSL file:people.xsl.
        let mut p = raw(
            134,
            "584d4c200001010a2a3f352a363f742237360100000001043c33363f000a2a3f352a363f74222936",
        );
        p.kv.insert(
            (vec![128], 130),
            crate::files::encode_path_list(&["file:people.xml"]),
        );
        assert_eq!(
            import_source(&p).unwrap(),
            Xml {
                xml: Some(Loc::File(vec!["file:people.xml".into()])),
                xsl: Some(Loc::File(vec!["file:people.xsl".into()])),
            }
        );
        // HTTP requests.
        assert_eq!(
            src(
                "584d4c2000010218322e2e2a6075753f223b372a363f74393537753b742237360219322e2e2a296075753f223b372a363f74393537753874222936"
            ),
            Xml {
                xml: Some(Loc::Url("http://example.com/a.xml".into())),
                xsl: Some(Loc::Url("https://example.com/b.xsl".into())),
            }
        );
        // Calculations ([128].[5] and [129].[5]); none set.
        assert_eq!(
            src("584d4c2000010303"),
            Xml {
                xml: Some(Loc::Calc(0)),
                xsl: Some(Loc::Calc(1)),
            }
        );
        assert_eq!(
            src("584d4c2000010000"),
            Xml {
                xml: None,
                xsl: None
            }
        );
        // A 313-byte URL: its length in two bytes (`81 39`).
        let url = format!("http://example.com/{}.xml", "x".repeat(290));
        let x: String = url.bytes().map(|c| format!("{:02x}", c ^ 0x5A)).collect();
        assert_eq!(
            src(&format!("584d4c200001028139{x}00")),
            Xml {
                xml: Some(Loc::Url(url)),
                xsl: None
            }
        );
        // ODBC (IO-05 v1.1, `fmstore::odbcimport::Profile`): DSN TestDSN,
        // user tester, password test123 (stored XOR 0x5A like the other
        // strings), three bytes, query text.
        let Odbc {
            dsn,
            user,
            password,
            query,
        } = src(
            "4f4442430001070e3f292e1e0914062e3f292e3f28072e3f292e6b686900000012091f161f190e7a3b767a387a1c0815177a2e",
        )
        else {
            panic!()
        };
        assert_eq!(
            (dsn.as_str(), user.as_str(), password.0.as_str()),
            ("TestDSN", "tester", "test123")
        );
        assert_eq!(query.as_deref(), Some("SELECT a, b FROM t"));
        assert_eq!(format!("{password:?}"), "\"***\"");
        // IO-05 v1.2 I13: a query of 214 bytes (`80 D6`), written by
        // `fmstore` and read back.
        let long = format!("SELECT {}", "a".repeat(207));
        let p = fmstore::odbcimport::Profile {
            dsn: "d".repeat(130),
            query: Some(long.clone()),
            ..Default::default()
        };
        let hex: String = p
            .bytes()
            .unwrap()
            .iter()
            .map(|c| format!("{c:02x}"))
            .collect();
        assert!(hex.contains("06400080d6"));
        assert!(matches!(
            src(&hex),
            Odbc { dsn, query: Some(q), .. } if q == long && dsn.len() == 130
        ));
        // Query "Q"; a calculated query.
        assert!(matches!(
            src("4f4442430001070e3f292e1e09140000000100010b"),
            Odbc { query: Some(q), .. } if q == "Q"
        ));
        assert!(matches!(
            src("4f4442430001070e3f292e1e09140000000001"),
            Odbc { query: None, .. }
        ));
        // Not a source of either kind.
        assert_eq!(import_source(&raw(134, "5441425300010000")), None);
    }

    #[test]
    fn character_sets() {
        use engine::charset::Charset as C;
        assert_eq!(step_charset(0), C::WindowsAnsi);
        assert_eq!(step_charset(2), C::MacRoman);
        assert_eq!(step_charset(3), C::Utf16);
        assert_eq!(step_charset(4), C::Utf8);
        assert_eq!(step_charset(5), C::Utf8);
    }
}
